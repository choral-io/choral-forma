use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use serde_yml::Value;

use super::{
    SchemaNode, TAGGED_TEMPLATE_ERROR, child_field, contains_tag, frontmatter_field_location,
    parse_space_schema, parse_template_header, placeholders, template_mapping_key,
    validate_value_node, whole_placeholder,
};
use crate::config::{
    CreateInput, FormaWorkspace, RuntimeValueProvider, is_markdown_path, resolve_configured_file,
};
use crate::config_summary::content_group_source_path;
use crate::diagnostics::{Diagnostic, DiagnosticLocation};
use crate::frontmatter::split_frontmatter_slices;
use crate::index::DiscoveryRuntime;
use crate::path::{FORMA_CONFIG_PATH, PathBounds, WorkspacePath};

// Keep template errors out of workspace loading: an invalid template must not
// block browsing the workspace or creating an entry in another content group.
pub(crate) fn check_create_templates(
    workspace: &FormaWorkspace,
    runtime: &DiscoveryRuntime,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let mut templates = BTreeMap::<Option<WorkspacePath>, Vec<_>>::new();
    for (id, group) in workspace.model.content_groups() {
        let Some(create) = &group.create else {
            continue;
        };
        // Config declarations still need checking when the file is invalid.
        let path = WorkspacePath::parse_config(&group.template)
            .ok()
            .filter(|path| is_markdown_path(path.as_str()));
        templates.entry(path).or_default().push((id, group, create));
    }

    for (path, groups) in templates {
        let template = path
            .as_ref()
            .and_then(|path| read_template(workspace, path, &mut diagnostics));
        // Share the parse, but release expanded defaults after each group.
        for (id, group, create) in groups {
            let mut check = TemplateCheck {
                workspace,
                runtime,
                inputs: &create.inputs,
                derived: BTreeMap::new(),
                group: id.as_str(),
                path: content_group_source_path(&workspace.model, id.as_str())
                    .unwrap_or(FORMA_CONFIG_PATH),
                diagnostics: &mut diagnostics,
            };
            check.check_defaults();
            check.target(&create.directory, &create.filename);
            let Some(template) = &template else {
                continue;
            };
            check.path = template.path;
            if let Ok(value) = &template.header {
                let schema = parse_space_schema(group).ok();
                check.metadata(value.as_ref().unwrap_or(&Value::Null), "$", schema.as_ref());
            }
            let before_body = check.diagnostics.len();
            let body = &template.source[template.body_start..];
            check.text(body, |offset| {
                let (line, column) =
                    crate::document::line_column(&template.source, template.body_start + offset);
                DiagnosticLocation::Body {
                    line: Some(line),
                    column: Some(column),
                }
            });
            if matches!(template.header, Ok(None)) && check.diagnostics.len() == before_body {
                check.body_delimiters(body);
            }
        }
    }
    diagnostics
}

struct TemplateSource<'a> {
    path: &'a str,
    source: String,
    body_start: usize,
    header: Result<Option<Value>, String>,
}

fn read_template<'a>(
    workspace: &FormaWorkspace,
    path: &'a WorkspacePath,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<TemplateSource<'a>> {
    // Path, extension and workspace boundary errors already have config diagnostics.
    let file = resolve_configured_file(&workspace.root, path).ok()?;
    let Ok(source) = fs::read_to_string(file) else {
        diagnostics.push(
            Diagnostic::error(
                "template.unreadable",
                "Cannot read the Markdown template as UTF-8.",
            )
            .with_path(path.as_str())
            .with_location(DiagnosticLocation::File),
        );
        return None;
    };
    let split = split_frontmatter_slices(&source);
    let header = parse_template_header(&source, split.frontmatter);
    if let Err(message) = &header {
        diagnostics.push(
            Diagnostic::error("template.structuredInvalid", message)
                .with_path(path.as_str())
                .with_location(frontmatter_field_location("$")),
        );
        if split.frontmatter.is_none() {
            // The unclosed header cannot also be checked as body text.
            return None;
        }
    }
    Some(TemplateSource {
        path: path.as_str(),
        body_start: source.len() - split.body.len(),
        source,
        header,
    })
}

struct TemplateCheck<'a, 'd> {
    workspace: &'a FormaWorkspace,
    runtime: &'a DiscoveryRuntime,
    inputs: &'a BTreeMap<String, CreateInput>,
    derived: BTreeMap<&'a str, DerivedText>,
    group: &'a str,
    path: &'d str,
    diagnostics: &'d mut Vec<Diagnostic>,
}

enum DerivedText {
    Known(Value),
    // Keep known path and body fragments. Never compare this text to a schema.
    Partial(String),
}

const DYNAMIC_FRAGMENT: &str = "{{}}";
// Slugs are nonempty and cannot contain a separator. Preserve that guarantee
// through aliases without computing transformed values or invoking providers.
const SLUG_FRAGMENT: &str = "{{#}}";
const MAX_EXPANSION_BYTES: usize = 8 * 1024 * 1024;

impl<'a> TemplateCheck<'a, '_> {
    // Visit string defaults in dependency order. Structured defaults are data.
    // Use an explicit stack so a long chain cannot exhaust the call stack.
    fn default_order(&mut self) -> Vec<&'a str> {
        let inputs = self.inputs;
        let dependencies = |name: &str| {
            let text = match &inputs[name].default {
                Some(Value::String(text)) => text.as_str(),
                _ => "",
            };
            placeholders(text).filter_map(|token| {
                let dependency = token.expression?.strip_prefix("input.")?;
                inputs.contains_key(dependency).then_some(dependency)
            })
        };
        let mut visited = BTreeSet::new();
        let mut active = BTreeSet::new();
        let mut order = Vec::new();
        for name in inputs.keys().map(String::as_str) {
            if !visited.insert(name) {
                continue;
            }
            active.insert(name);
            let mut stack = vec![(name, dependencies(name))];
            while let Some((current, edges)) = stack.last_mut() {
                let name = *current;
                let Some(next) = edges.next() else {
                    stack.pop();
                    active.remove(name);
                    order.push(name);
                    continue;
                };
                if active.contains(next) {
                    self.error(
                        "placeholder.cycle",
                        DiagnosticLocation::Config {
                            field: format!("create.inputs.{name}.default"),
                        },
                        &format!("The reference to `input.{next}` creates a default cycle."),
                    );
                } else if visited.insert(next) {
                    active.insert(next);
                    stack.push((next, dependencies(next)));
                }
            }
        }
        order
    }

    fn config_text(&mut self, field: &str, text: &str) {
        self.text(text, |_| DiagnosticLocation::Config {
            field: field.into(),
        });
    }

    fn target(&mut self, directory: &str, filename: &str) {
        let before = self.diagnostics.len();
        self.config_text("create.directory", directory);
        self.config_text("create.filename", filename);
        // The literal directory is already checked by config validation.
        if self.diagnostics.len() != before || WorkspacePath::parse_config(directory).is_err() {
            return;
        }
        let mut remaining = MAX_EXPANSION_BYTES;
        let mut dynamic = false;
        let mut expand = |text: &str| {
            self.expand_text(text, &mut remaining, |expr| {
                dynamic = true;
                Some(self.partial_text(expr))
            })
        };
        let (Some(dir), Some(file)) = (expand(directory), expand(filename)) else {
            return;
        };
        // Opaque placeholders cannot prove traversal, but literal ../ segments can.
        let Ok(target) = WorkspacePath::parse_config(format!("{dir}/{file}")) else {
            let field = if WorkspacePath::parse_config(format!("{dir}/file")).is_err() {
                "create.directory"
            } else {
                "create.filename"
            };
            self.error(
                "path.invalid",
                DiagnosticLocation::Config {
                    field: field.into(),
                },
                "The create target must be a workspace-relative POSIX path.",
            );
            return;
        };
        let plan = self.workspace.model.scan_plan();
        let Some(patterns) = plan.space_patterns().get(self.group) else {
            return;
        };
        if patterns.patterns().is_empty() {
            return;
        }
        let path = target.as_str();
        let outside = if dynamic {
            // After the last unconstrained input, even a dynamic slug proves a
            // nonempty filename stem. For glob comparison both fragments vary.
            let constrained_tail = path.rsplit(DYNAMIC_FRAGMENT).next().unwrap_or_default();
            let shape = path.replace(SLUG_FRAGMENT, DYNAMIC_FRAGMENT);
            let bounds =
                PathBounds::template(&shape, DYNAMIC_FRAGMENT, !path.contains(DYNAMIC_FRAGMENT));
            let suffix = shape.rsplit(DYNAMIC_FRAGMENT).next().unwrap_or_default();
            let extension = std::path::Path::new(path)
                .extension()
                .and_then(|s| s.to_str());
            crate::routes::is_reserved_document_source(path)
                || crate::index::is_language_variant_path(&self.workspace.config, constrained_tail)
                || extension.is_some_and(|ext| {
                    suffix.ends_with(&format!(".{ext}")) && !is_markdown_path(path)
                })
                || !patterns
                    .patterns()
                    .iter()
                    .any(|pattern| bounds.may_overlap(&PathBounds::glob(pattern)))
                || plan
                    .config_patterns()
                    .patterns()
                    .iter()
                    .any(|pattern| bounds.covered_by(pattern))
                || plan.space_patterns().iter().any(|(id, other)| {
                    id != self.group
                        && other
                            .patterns()
                            .iter()
                            .any(|pattern| bounds.covered_by(pattern))
                })
        } else {
            !is_markdown_path(path)
                || crate::index::is_language_variant_path(&self.workspace.config, path)
                || crate::routes::is_reserved_document_source(path)
                || plan.config_patterns().is_match(path)
                || !patterns.is_match(path)
                || plan
                    .space_patterns()
                    .iter()
                    .any(|(id, other)| id != self.group && other.is_match(path))
        };
        if outside {
            self.diagnostics.push(
                Diagnostic::warning(
                    "create.targetOutsideGroup",
                    format!(
                        "The create target cannot be indexed as a unique entry of content group '{}'. Check the directory, filename and include patterns.",
                        self.group
                    ),
                )
                .with_path(self.path)
                .with_location(DiagnosticLocation::Config { field: "create".into() }),
            );
        }
    }

    fn declared(&self, expression: &str) -> bool {
        expression
            .strip_prefix("input.")
            .is_some_and(|name| self.inputs.contains_key(name))
            || expression
                .strip_prefix("runtime.values.")
                .is_some_and(|name| self.workspace.config.runtime.values.contains_key(name))
    }

    fn check_defaults(&mut self) {
        // Bound speculative expansion when each default repeats the preceding
        // one. If exhausted, leave further substitutions to preview.
        let mut remaining = MAX_EXPANSION_BYTES;
        for name in self.default_order() {
            let input = &self.inputs[name];
            if let Some(transform) = &input.transform
                && let Some((code, message)) = transform_error(transform, input.default.as_ref())
            {
                self.error(
                    code,
                    DiagnosticLocation::Config {
                        field: format!("create.inputs.{name}.transform"),
                    },
                    &message,
                );
            }
            let Some(Value::String(text)) = &input.default else {
                continue;
            };
            if !text.contains("{{") {
                continue;
            }
            self.config_text(&format!("create.inputs.{name}.default"), text);
            // Even a single placeholder in an input default renders as text.
            if input.transform.is_some() {
                continue;
            }
            let mut complete = true;
            if let Some(result) = self.expand_text(text, &mut remaining, |expr| {
                complete = false;
                Some(self.partial_text(expr))
            }) {
                let derived = if complete {
                    DerivedText::Known(Value::String(result))
                } else {
                    DerivedText::Partial(result)
                };
                self.derived.insert(name, derived);
            }
        }
    }

    fn known_value(&self, expression: &str) -> Option<&Value> {
        if let Some(name) = expression.strip_prefix("input.") {
            let input = self.inputs.get(name)?;
            if input.transform.is_some() {
                return None;
            }
            return match input.default.as_ref()? {
                Value::String(text) if text.contains("{{") => match self.derived.get(name)? {
                    DerivedText::Known(value) => Some(value),
                    DerivedText::Partial(_) => None,
                },
                literal => Some(literal),
            };
        }
        let name = expression.strip_prefix("runtime.values.")?;
        match self.workspace.config.runtime.values.get(name)? {
            RuntimeValueProvider::Const {
                value,
                transform: None,
                ..
            } => Some(value),
            _ => None,
        }
    }

    // A dynamic fragment cannot prove a delimiter on its own line. Preserve
    // all known line breaks through aliases, keeping the fragment opaque.
    fn partial_text(&self, expression: &str) -> &str {
        let transform = if let Some(name) = expression.strip_prefix("input.") {
            if let Some(DerivedText::Partial(text)) = self.derived.get(name) {
                return text;
            }
            self.inputs
                .get(name)
                .and_then(|input| input.transform.as_deref())
        } else {
            expression
                .strip_prefix("runtime.values.")
                .and_then(|name| self.workspace.config.runtime.values.get(name))
                .and_then(super::runtime_provider_transform)
        };
        if transform.and_then(|name| super::Transform::parse(name).ok())
            == Some(super::Transform::Slugify)
        {
            return SLUG_FRAGMENT;
        }
        DYNAMIC_FRAGMENT
    }

    fn expand_text<'s>(
        &self,
        text: &str,
        remaining: &mut usize,
        mut unknown: impl FnMut(&str) -> Option<&'s str>,
    ) -> Option<String> {
        super::render_template_with(text, &mut Vec::new(), |expr, _| {
            let replacement = match self.known_value(expr) {
                Some(Value::String(text)) => text.as_str(),
                Some(value) => {
                    let text = super::value_to_string(value)?;
                    *remaining = remaining.checked_sub(text.len())?;
                    return Some(text);
                }
                None => unknown(expr)?,
            };
            *remaining = remaining.checked_sub(replacement.len())?;
            Some(replacement.to_owned())
        })
    }

    fn body_delimiters(&mut self, body: &str) {
        if !body.contains("{{") {
            return;
        }
        let mut remaining = MAX_EXPANSION_BYTES;
        if let Some(text) =
            self.expand_text(body, &mut remaining, |expr| Some(self.partial_text(expr)))
            && let Some(message) = super::body_frontmatter_error(&text)
        {
            self.error(
                "template.structuredInvalid",
                DiagnosticLocation::Body {
                    line: Some(1),
                    column: Some(1),
                },
                message,
            );
        }
    }

    // Compare in place. A mismatch is only conclusive if all substitutions
    // are known, so keep visiting siblings after a mismatch.
    fn matches_const(
        &self,
        value: &Value,
        expected: Option<&Value>,
        remaining: &mut usize,
    ) -> Option<bool> {
        match value {
            Value::String(text) if text.contains("{{") => {
                if let Some(expr) = whole_placeholder(text) {
                    let known = self.known_value(expr)?;
                    charge_replacement(known, remaining)?;
                    return Some(expected == Some(known));
                }
                let rendered = self.expand_text(text, remaining, |_| None)?;
                Some(expected == Some(&Value::String(rendered)))
            }
            Value::Sequence(items) => {
                // The as_* accessors unwrap YAML tags, unlike Value equality.
                let target = match expected {
                    Some(Value::Sequence(items)) => Some(items),
                    _ => None,
                };
                let mut equal = target.is_some_and(|t| items.len() == t.len());
                for (i, item) in items.iter().enumerate() {
                    equal &= self.matches_const(item, target.and_then(|t| t.get(i)), remaining)?;
                }
                Some(equal)
            }
            Value::Mapping(fields) => {
                let target = match expected {
                    Some(Value::Mapping(fields)) => Some(fields),
                    _ => None,
                };
                let mut equal = target.is_some_and(|t| fields.len() == t.len());
                for (key, item) in fields {
                    equal &=
                        self.matches_const(item, target.and_then(|t| t.get(key)), remaining)?;
                }
                Some(equal)
            }
            _ => Some(expected == Some(value)),
        }
    }

    fn text(&mut self, text: &str, location: impl Fn(usize) -> DiagnosticLocation) {
        for placeholder in placeholders(text) {
            let (code, message) = match placeholder.expression {
                Some(expr) if self.declared(expr) => {
                    if let Some(provider) = expr
                        .strip_prefix("runtime.values.")
                        .and_then(|name| self.workspace.config.runtime.values.get(name))
                        && let Some((code, message)) = runtime_transform_error(provider)
                    {
                        self.error(
                            code,
                            location(placeholder.start),
                            &format!("{message} Check `{expr}.transform`."),
                        );
                        continue;
                    }
                    let Some(default) = self.known_value(expr) else {
                        continue;
                    };
                    if is_scalar(default) {
                        continue;
                    }
                    (
                        "placeholder.unresolved",
                        format!(
                            "Text requires a scalar value. Check `{}`.",
                            value_source(expr)
                        ),
                    )
                }
                Some(expr) => (
                    "placeholder.unresolved",
                    format!(
                        "Unknown placeholder `{{{{ {expr} }}}}`. Use a declared input or runtime value."
                    ),
                ),
                None => (
                    "placeholder.unclosed",
                    "Placeholder is missing a closing `}}`.".to_owned(),
                ),
            };
            self.error(code, location(placeholder.start), &message);
        }
    }

    fn error(&mut self, code: &str, location: DiagnosticLocation, message: &str) {
        let at = match &location {
            DiagnosticLocation::Frontmatter { field, .. }
            | DiagnosticLocation::Config { field } => format!("`{field}`"),
            DiagnosticLocation::Body {
                line: Some(line),
                column: Some(column),
            } => format!("line {line}, column {column}"),
            _ => self.path.to_string(),
        };
        self.diagnostics.push(
            Diagnostic::error(
                code,
                format!("Content group `{}`, {at}: {message}", self.group),
            )
            .with_path(self.path)
            .with_location(location),
        );
    }

    // Traverse every authored value, including fields outside the schema.
    fn metadata(&mut self, value: &Value, field: &str, schema: Option<&SchemaNode>) {
        let start = self.diagnostics.len();
        match value {
            Value::String(text) if text.contains("{{") => {
                let whole = whole_placeholder(text);
                if let Some(expr) = whole
                    && let Some(default) = self.known_value(expr)
                {
                    if contains_tag(default) {
                        self.error(
                            "template.structuredInvalid",
                            frontmatter_field_location(field),
                            &format!("{TAGGED_TEMPLATE_ERROR} Check `{}`.", value_source(expr)),
                        );
                    } else if let Some(schema) = schema {
                        let errors = self.field_diagnostics(default, field, schema, Some(expr));
                        self.diagnostics.extend(errors);
                    }
                    return;
                }
                self.text(text, |_| frontmatter_field_location(field));
                if whole.is_some() {
                    // A whole placeholder can become any type, or be omitted.
                    return;
                }
            }
            Value::Tagged(_) => {
                self.error(
                    "template.structuredInvalid",
                    frontmatter_field_location(field),
                    TAGGED_TEMPLATE_ERROR,
                );
                return;
            }
            Value::Mapping(mapping) => {
                let fields = match schema {
                    Some(SchemaNode::Object { fields, .. }) => Some(fields),
                    _ => None,
                };
                for (key, value) in mapping {
                    let name = match template_mapping_key(key) {
                        Ok(name) => name,
                        Err(message) => {
                            self.error(
                                "template.structuredInvalid",
                                frontmatter_field_location(field),
                                message,
                            );
                            return;
                        }
                    };
                    let child = child_field(field, name);
                    self.metadata(value, &child, fields.and_then(|fields| fields.get(name)));
                }
                if let Some(fields) = fields {
                    for (name, node) in fields {
                        if node.is_required() && !mapping.contains_key(name.as_str()) {
                            self.metadata(&Value::Null, &child_field(field, name), Some(node));
                        }
                    }
                    return;
                }
            }
            Value::Sequence(items) => {
                let item_schema = match schema {
                    Some(SchemaNode::List { items, .. }) => Some(items.as_ref()),
                    _ => None,
                };
                for (index, item) in items.iter().enumerate() {
                    self.metadata(item, &format!("{field}[{index}]"), item_schema);
                }
                if item_schema.is_some() {
                    return;
                }
            }
            _ => {}
        }
        let Some(schema) = schema else {
            return;
        };
        let mut remaining = MAX_EXPANSION_BYTES;
        if let SchemaNode::Const {
            value: expected, ..
        } = schema
            && (value.is_mapping() || value.is_sequence())
        {
            if self.diagnostics.len() == start
                && self.matches_const(value, Some(expected), &mut remaining) == Some(false)
            {
                let mut error = super::const_error(self.path.to_owned(), field, expected);
                error.message = format!("Content group `{}`: {}", self.group, error.message);
                self.diagnostics.push(error);
            }
            return;
        }
        let resolved;
        let known = if let Value::String(text) = value
            && text.contains("{{")
        {
            if self.diagnostics.len() != start {
                return;
            }
            if let Some(text) = self.expand_text(text, &mut remaining, |_| None) {
                resolved = Value::String(text);
                &resolved
            } else if rejects_text(schema) {
                // Interpolation always produces a string, even if its text is unknown.
                value
            } else {
                return;
            }
        } else {
            value
        };
        let errors = self.field_diagnostics(known, field, schema, None);
        self.diagnostics.extend(errors);
    }

    fn field_diagnostics(
        &self,
        known: &Value,
        field: &str,
        schema: &SchemaNode,
        expression: Option<&str>,
    ) -> Vec<Diagnostic> {
        let mut diagnostics = super::ValueDiagnostics {
            items: Vec::new(),
            check_dates: true,
            template: Some((&self.workspace.model, self.runtime)),
        };
        validate_value_node(
            &self.workspace.config,
            schema,
            known,
            self.path.to_string(),
            field,
            &mut diagnostics,
        );
        for diagnostic in &mut diagnostics.items {
            diagnostic.message = format!("Content group `{}`: {}", self.group, diagnostic.message);
            if let Some(expr) = expression {
                diagnostic
                    .message
                    .push_str(&format!(" Check `{}`.", value_source(expr)));
            }
        }
        diagnostics.items
    }
}

// Whole YAML replacements are data, including placeholder-like strings
// inside them. Charge nested values without cloning or rendering them.
fn charge_replacement(value: &Value, remaining: &mut usize) -> Option<()> {
    let cost = match value {
        Value::String(text) => text.len(),
        _ => size_of::<Value>(),
    };
    *remaining = remaining.checked_sub(cost)?;
    match value {
        Value::Sequence(items) => {
            for item in items {
                charge_replacement(item, remaining)?;
            }
        }
        Value::Mapping(fields) => {
            for (key, item) in fields {
                charge_replacement(key, remaining)?;
                charge_replacement(item, remaining)?;
            }
        }
        _ => {}
    }
    Some(())
}

fn is_scalar(value: &Value) -> bool {
    matches!(value, Value::String(_) | Value::Number(_) | Value::Bool(_))
}

fn transform_error(transform: &str, value: Option<&Value>) -> Option<(&'static str, String)> {
    if super::Transform::parse(transform).is_err() {
        return Some((
            "transform.failed",
            format!("Unsupported transform `{transform}`."),
        ));
    }
    if value.is_some_and(|value| !is_scalar(value)) {
        return Some((
            "transform.invalidInput",
            format!("Transform `{transform}` requires a scalar value."),
        ));
    }
    None
}

// Provider transform names are checked once at their configuration source.
// Only a referenced constant needs to be checked as template input here.
fn runtime_transform_error(provider: &RuntimeValueProvider) -> Option<(&'static str, String)> {
    match provider {
        RuntimeValueProvider::Const {
            value,
            transform: Some(transform),
            ..
        } if super::Transform::parse(transform).is_ok() => transform_error(transform, Some(value)),
        _ => None,
    }
}

fn value_source(expression: &str) -> String {
    match expression.strip_prefix("input.") {
        Some(name) => format!("create.inputs.{name}.default"),
        None => expression.to_string(),
    }
}

fn rejects_text(schema: &SchemaNode) -> bool {
    match schema {
        SchemaNode::Object { .. }
        | SchemaNode::List { .. }
        | SchemaNode::Number { .. }
        | SchemaNode::Integer { .. }
        | SchemaNode::Boolean { .. } => true,
        SchemaNode::Const { value, .. } => !value.is_string(),
        _ => false,
    }
}
