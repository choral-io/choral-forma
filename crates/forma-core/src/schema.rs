mod template_check;

pub(crate) use template_check::check_create_templates;

use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

use chrono::{DateTime, Datelike, NaiveDate, SecondsFormat, Utc};
use chrono_tz::Tz;
use serde::de::{self, Deserializer};
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};
use serde_yml::{Number, Value};

use crate::config::{
    CreateInput, RuntimeValueProvider, SemanticType, SpaceDefinition, WorkspaceConfig,
};
use crate::diagnostics::{Diagnostic, DiagnosticLocation};
use crate::model::ResolvedWorkspaceModel;
use crate::path::{FORMA_CONFIG_PATH, slugify_path_segment};

#[derive(Debug, Clone, PartialEq)]
pub enum SchemaNode {
    Object {
        fields: BTreeMap<String, SchemaNode>,
        required: bool,
        readonly: bool,
        hidden: bool,
        label: Option<String>,
    },
    String {
        required: bool,
        readonly: bool,
        hidden: bool,
        label: Option<String>,
    },
    Number {
        required: bool,
        readonly: bool,
        hidden: bool,
        label: Option<String>,
    },
    Integer {
        required: bool,
        readonly: bool,
        hidden: bool,
        label: Option<String>,
    },
    Boolean {
        required: bool,
        readonly: bool,
        hidden: bool,
        label: Option<String>,
    },
    Date {
        required: bool,
        readonly: bool,
        hidden: bool,
        label: Option<String>,
    },
    DateTime {
        required: bool,
        readonly: bool,
        hidden: bool,
        label: Option<String>,
    },
    Const {
        value: Value,
        required: bool,
        readonly: bool,
        hidden: bool,
        label: Option<String>,
    },
    Enum {
        enum_type: String,
        required: bool,
        readonly: bool,
        hidden: bool,
        label: Option<String>,
    },
    Named {
        name: String,
        required: bool,
        readonly: bool,
        hidden: bool,
        label: Option<String>,
    },
    EntryRef {
        target: Option<String>,
        required: bool,
        readonly: bool,
        hidden: bool,
        label: Option<String>,
    },
    List {
        items: Box<SchemaNode>,
        required: bool,
        readonly: bool,
        hidden: bool,
        label: Option<String>,
    },
}

#[derive(Debug, Deserialize)]
struct RawSchemaNode {
    #[serde(rename = "type")]
    type_name: String,
    #[serde(default)]
    fields: BTreeMap<String, SchemaNode>,
    #[serde(default)]
    required: bool,
    #[serde(default)]
    readonly: bool,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    value: Option<Value>,
    #[serde(rename = "enum", default)]
    enum_type: Option<String>,
    #[serde(default)]
    target: Option<String>,
    #[serde(default)]
    items: Option<Box<SchemaNode>>,
}

impl<'de> Deserialize<'de> for SchemaNode {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = RawSchemaNode::deserialize(deserializer)?;
        let required = raw.required;
        let readonly = raw.readonly;
        let hidden = raw.hidden;
        let label = raw.label;

        match raw.type_name.as_str() {
            "object" => Ok(Self::Object {
                fields: raw.fields,
                required,
                readonly,
                hidden,
                label,
            }),
            "string" => Ok(Self::String {
                required,
                readonly,
                hidden,
                label,
            }),
            "number" => Ok(Self::Number {
                required,
                readonly,
                hidden,
                label,
            }),
            "integer" => Ok(Self::Integer {
                required,
                readonly,
                hidden,
                label,
            }),
            "boolean" => Ok(Self::Boolean {
                required,
                readonly,
                hidden,
                label,
            }),
            "date" => Ok(Self::Date {
                required,
                readonly,
                hidden,
                label,
            }),
            "datetime" => Ok(Self::DateTime {
                required,
                readonly,
                hidden,
                label,
            }),
            "const" => Ok(Self::Const {
                value: raw.value.ok_or_else(|| de::Error::missing_field("value"))?,
                required,
                readonly,
                hidden,
                label,
            }),
            "enum" => Ok(Self::Enum {
                enum_type: raw
                    .enum_type
                    .ok_or_else(|| de::Error::missing_field("enum"))?,
                required,
                readonly,
                hidden,
                label,
            }),
            "entryRef" => Ok(Self::EntryRef {
                target: raw.target,
                required,
                readonly,
                hidden,
                label,
            }),
            "list" => Ok(Self::List {
                items: raw.items.ok_or_else(|| de::Error::missing_field("items"))?,
                required,
                readonly,
                hidden,
                label,
            }),
            named_type => {
                if raw.value.is_some()
                    || raw.enum_type.is_some()
                    || raw.target.is_some()
                    || raw.items.is_some()
                    || !raw.fields.is_empty()
                {
                    return Err(de::Error::custom(format!(
                        "named schema type `{named_type}` only accepts metadata fields"
                    )));
                }

                Ok(Self::Named {
                    name: named_type.to_string(),
                    required,
                    readonly,
                    hidden,
                    label,
                })
            }
        }
    }
}

impl SchemaNode {
    pub fn is_required(&self) -> bool {
        match self {
            Self::Object { required, .. }
            | Self::String { required, .. }
            | Self::Number { required, .. }
            | Self::Integer { required, .. }
            | Self::Boolean { required, .. }
            | Self::Date { required, .. }
            | Self::DateTime { required, .. }
            | Self::Const { required, .. }
            | Self::Enum { required, .. }
            | Self::Named { required, .. }
            | Self::EntryRef { required, .. }
            | Self::List { required, .. } => *required,
        }
    }
}

impl Serialize for SchemaNode {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut map = serializer.serialize_map(None)?;
        match self {
            Self::Object {
                fields,
                required,
                readonly,
                hidden,
                label,
            } => {
                map.serialize_entry("type", "object")?;
                if !fields.is_empty() {
                    map.serialize_entry("fields", fields)?;
                }
                serialize_schema_metadata(&mut map, *required, *readonly, *hidden, label)?;
            }
            Self::String {
                required,
                readonly,
                hidden,
                label,
            } => {
                map.serialize_entry("type", "string")?;
                serialize_schema_metadata(&mut map, *required, *readonly, *hidden, label)?;
            }
            Self::Number {
                required,
                readonly,
                hidden,
                label,
            } => {
                map.serialize_entry("type", "number")?;
                serialize_schema_metadata(&mut map, *required, *readonly, *hidden, label)?;
            }
            Self::Integer {
                required,
                readonly,
                hidden,
                label,
            } => {
                map.serialize_entry("type", "integer")?;
                serialize_schema_metadata(&mut map, *required, *readonly, *hidden, label)?;
            }
            Self::Boolean {
                required,
                readonly,
                hidden,
                label,
            } => {
                map.serialize_entry("type", "boolean")?;
                serialize_schema_metadata(&mut map, *required, *readonly, *hidden, label)?;
            }
            Self::Date {
                required,
                readonly,
                hidden,
                label,
            } => {
                map.serialize_entry("type", "date")?;
                serialize_schema_metadata(&mut map, *required, *readonly, *hidden, label)?;
            }
            Self::DateTime {
                required,
                readonly,
                hidden,
                label,
            } => {
                map.serialize_entry("type", "datetime")?;
                serialize_schema_metadata(&mut map, *required, *readonly, *hidden, label)?;
            }
            Self::Const {
                value,
                required,
                readonly,
                hidden,
                label,
            } => {
                map.serialize_entry("type", "const")?;
                map.serialize_entry("value", value)?;
                serialize_schema_metadata(&mut map, *required, *readonly, *hidden, label)?;
            }
            Self::Enum {
                enum_type,
                required,
                readonly,
                hidden,
                label,
            } => {
                map.serialize_entry("type", "enum")?;
                map.serialize_entry("enum", enum_type)?;
                serialize_schema_metadata(&mut map, *required, *readonly, *hidden, label)?;
            }
            Self::Named {
                name,
                required,
                readonly,
                hidden,
                label,
            } => {
                map.serialize_entry("type", name)?;
                serialize_schema_metadata(&mut map, *required, *readonly, *hidden, label)?;
            }
            Self::EntryRef {
                target,
                required,
                readonly,
                hidden,
                label,
            } => {
                map.serialize_entry("type", "entryRef")?;
                if let Some(target) = target {
                    map.serialize_entry("target", target)?;
                }
                serialize_schema_metadata(&mut map, *required, *readonly, *hidden, label)?;
            }
            Self::List {
                items,
                required,
                readonly,
                hidden,
                label,
            } => {
                map.serialize_entry("type", "list")?;
                map.serialize_entry("items", items)?;
                serialize_schema_metadata(&mut map, *required, *readonly, *hidden, label)?;
            }
        }
        map.end()
    }
}

fn serialize_schema_metadata<M>(
    map: &mut M,
    required: bool,
    readonly: bool,
    hidden: bool,
    label: &Option<String>,
) -> Result<(), M::Error>
where
    M: SerializeMap,
{
    if required {
        map.serialize_entry("required", &required)?;
    }
    if readonly {
        map.serialize_entry("readonly", &readonly)?;
    }
    if hidden {
        map.serialize_entry("hidden", &hidden)?;
    }
    if let Some(label) = label {
        map.serialize_entry("label", label)?;
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transform {
    Slugify,
}

impl Transform {
    pub(crate) fn parse(value: &str) -> Result<Self, String> {
        match value {
            "slugify" => Ok(Self::Slugify),
            other => Err(other.to_string()),
        }
    }

    fn apply(self, value: String) -> Result<String, String> {
        match self {
            Self::Slugify => slugify_path_segment(&value).map_err(|error| error.to_string()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RuntimeValues {
    values: BTreeMap<String, Value>,
    pub diagnostics: Vec<Diagnostic>,
}

impl RuntimeValues {
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.values.get(name)
    }

    pub fn get_string(&self, name: &str) -> Option<String> {
        self.get(name).and_then(value_to_string)
    }

    pub fn as_map(&self) -> &BTreeMap<String, Value> {
        &self.values
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedCreateInputs {
    pub values: BTreeMap<String, Value>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlaceholderContext {
    pub input: BTreeMap<String, Value>,
    pub runtime_values: BTreeMap<String, Value>,
}

pub fn render_placeholder_template(
    template: &str,
    context: &PlaceholderContext,
) -> RenderedTemplate {
    let mut renderer = PlaceholderRenderer {
        context,
        diagnostics: Vec::new(),
    };
    let rendered = renderer.render_template(template);
    RenderedTemplate {
        value: rendered,
        diagnostics: renderer.diagnostics,
    }
}

// Without a closing delimiter, only a mapping opener in leading plain text is
// ambiguous. Use the Markdown parser to exclude blocks and inline markup.
fn starts_template_mapping(source: &str) -> bool {
    use markdown::{ParseOptions, mdast::Node, to_mdast};

    let Some(start) = crate::frontmatter::frontmatter_opening_end(source) else {
        return false;
    };
    let mut body = &source[start..];
    for line in body.split_inclusive('\n') {
        let text = line.trim_start();
        if !text.is_empty() && !text.starts_with('#') {
            break;
        }
        body = &body[line.len()..];
    }
    // A reference definition can continue on the next line. Only inspect the
    // first line for YAML, keeping the source spelling of escapes and entities.
    let mut line = body.lines().next().unwrap_or_default();
    if let Ok(Node::Root(root)) = to_mdast(body, &ParseOptions::gfm()) {
        let Some(Node::Paragraph(paragraph)) = root.children.first() else {
            return false;
        };
        let Some(Node::Text(plain)) = paragraph.children.first() else {
            return false;
        };
        if let Some(position) = &plain.position {
            line = &line[..line.len().min(position.end.offset)];
        }
    }
    let text = line.trim();
    let separated = |rest: &str| rest.is_empty() || rest.starts_with(char::is_whitespace);
    text.strip_prefix('?').is_some_and(separated)
        || (text.starts_with('{') && !text.starts_with("{{"))
        || text
            .match_indices(':')
            .any(|(index, _)| index > 0 && separated(&text[index + 1..]))
}

const TAGGED_TEMPLATE_ERROR: &str = "Template frontmatter cannot contain tagged YAML values.";

fn contains_tag(value: &Value) -> bool {
    match value {
        Value::Tagged(_) => true,
        Value::Sequence(items) => items.iter().any(contains_tag),
        Value::Mapping(fields) => fields
            .iter()
            .any(|(key, value)| contains_tag(key) || contains_tag(value)),
        _ => false,
    }
}

fn parse_template_header(template: &str, raw: Option<&str>) -> Result<Option<Value>, String> {
    let Some(raw) = raw else {
        if starts_template_mapping(template) {
            return Err("Template frontmatter is missing a closing delimiter.".into());
        }
        return Ok(None);
    };
    let value: Value = serde_yml::from_str(raw).map_err(|error| {
        let at = error
            .location()
            .map(|position| {
                format!(
                    " at line {}, column {}",
                    position.line() + 1,
                    position.column()
                )
            })
            .unwrap_or_default();
        format!("Invalid template YAML{at}. Check the syntax and quote YAML placeholders.")
    })?;
    if !value.is_mapping() {
        return Err("Template frontmatter must be a YAML mapping.".into());
    }
    Ok(Some(value))
}

fn template_mapping_key(key: &Value) -> Result<&str, &'static str> {
    if contains_tag(key) {
        return Err(TAGGED_TEMPLATE_ERROR);
    }
    match key.as_str() {
        Some(text) if text.contains("{{") => {
            Err("Template mapping keys cannot contain placeholders.")
        }
        Some(text) => Ok(text),
        None => {
            Err("Template mapping keys must be literal strings. Quote placeholders in YAML values.")
        }
    }
}

fn whole_placeholder(text: &str) -> Option<&str> {
    let expression = text.strip_prefix("{{")?.strip_suffix("}}")?;
    (!expression.contains("{{") && !expression.contains("}}")).then(|| expression.trim())
}

// Only the authored template can introduce a metadata section.
fn body_frontmatter_error(body: &str) -> Option<&'static str> {
    crate::frontmatter::split_frontmatter_slices(body).frontmatter.map(|_| {
        "Body substitution would introduce frontmatter. Declare the fields in the template or use a different thematic break."
    })
}

/// Template frontmatter is rendered as YAML values. The body is always plain text.
/// Missing optional inputs may omit a mapping value, never a list item or text fragment.
pub(crate) fn render_markdown_template(
    template: &str,
    context: &PlaceholderContext,
    inputs: &BTreeMap<String, CreateInput>,
) -> RenderedTemplate {
    fn render_value(
        value: &Value,
        context: &PlaceholderContext,
        inputs: &BTreeMap<String, CreateInput>,
        may_omit: bool,
    ) -> Result<Option<Value>, String> {
        match value {
            Value::String(text) => {
                if let Some(expression) = whole_placeholder(text) {
                    if let Some(name) = expression.strip_prefix("input.") {
                        if !inputs.contains_key(name) {
                            return Err(format!("Undeclared input `{name}`."));
                        }
                        if let Some(value) = context.input.get(name) {
                            return Ok(Some(value.clone()));
                        }
                        if may_omit && inputs.get(name).is_some_and(|input| !input.required) {
                            return Ok(None);
                        }
                        return Err(format!("Unresolved input `{name}`."));
                    }
                    if let Some(name) = expression.strip_prefix("runtime.values.") {
                        return context
                            .runtime_values
                            .get(name)
                            .cloned()
                            .map(Some)
                            .ok_or_else(|| format!("Unresolved runtime value `{name}`."));
                    }
                }
                render_placeholder_template(text, context)
                    .value
                    .map(|v| Some(Value::String(v)))
                    .ok_or_else(|| "Unresolved string placeholder.".into())
            }
            Value::Mapping(mapping) => {
                let mut rendered = serde_yml::Mapping::new();
                for (key, value) in mapping {
                    template_mapping_key(key)?;
                    if let Some(value) = render_value(value, context, inputs, true)? {
                        rendered.insert(key.clone(), value);
                    }
                }
                Ok(Some(Value::Mapping(rendered)))
            }
            Value::Sequence(sequence) => sequence
                .iter()
                .map(|v| {
                    render_value(v, context, inputs, false)?
                        .ok_or_else(|| "Cannot omit a list item.".into())
                })
                .collect::<Result<Vec<_>, String>>()
                .map(|v| Some(Value::Sequence(v))),
            value => Ok(Some(value.clone())),
        }
    }

    let split = crate::frontmatter::split_frontmatter_slices(template);
    let render_header = |value: Value| -> Result<String, String> {
        let value = render_value(&value, context, inputs, false)?.ok_or("Missing frontmatter.")?;
        // Whole-value substitutions can supply tagged nodes even in an untagged template.
        if contains_tag(&value) {
            return Err(TAGGED_TEMPLATE_ERROR.into());
        }
        serde_yml::to_string(&value).map_err(|e| e.to_string())
    };

    let header = match parse_template_header(template, split.frontmatter) {
        Ok(Some(value)) => render_header(value),
        Err(error) => Err(error),
        Ok(None) => {
            let body = render_placeholder_template(split.body, context);
            if let Some(message) = body.value.as_deref().and_then(body_frontmatter_error) {
                Err(message.into())
            } else {
                return body;
            }
        }
    };
    match header {
        Ok(yaml) => {
            let mut body = render_placeholder_template(split.body, context);
            body.value = body.value.map(|text| {
                // Match the opening delimiter without rewriting literal body substitutions.
                if template.starts_with("---\r\n") {
                    format!("---\r\n{}---\r\n{text}", yaml.replace('\n', "\r\n"))
                } else {
                    format!("---\n{yaml}---\n{text}")
                }
            });
            body
        }
        Err(message) => RenderedTemplate {
            value: None,
            diagnostics: vec![Diagnostic::error("template.structuredInvalid", message)],
        },
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RenderedTemplate {
    pub value: Option<String>,
    pub diagnostics: Vec<Diagnostic>,
}

pub fn validate_space_schemas(config: &WorkspaceConfig) -> Vec<Diagnostic> {
    validate_schema_definitions(
        config,
        config
            .spaces
            .iter()
            .map(|(space_id, space)| (space_id.as_str(), space)),
    )
}

pub fn validate_content_group_schemas(
    config: &WorkspaceConfig,
    model: &ResolvedWorkspaceModel,
) -> Vec<Diagnostic> {
    validate_schema_definitions(
        config,
        model
            .content_groups()
            .iter()
            .map(|(content_group_id, definition)| (content_group_id.as_str(), definition)),
    )
}

fn validate_schema_definitions<'a>(
    config: &WorkspaceConfig,
    definitions: impl IntoIterator<Item = (&'a str, &'a SpaceDefinition)>,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();

    for (space_id, space) in definitions {
        let field_path = format!("spaces.{space_id}.schema");
        match parse_space_schema(space) {
            Ok(schema) => validate_schema_node(
                config,
                &schema,
                FORMA_CONFIG_PATH,
                &field_path,
                &mut diagnostics,
            ),
            Err(error) => {
                let diagnostic = if error
                    .contains("named schema type `ref` only accepts metadata fields")
                {
                    Diagnostic::error(
                        "schema.legacyRefType",
                        "Schema field type `ref` has been renamed to `entryRef`.",
                    )
                    .with_actual("replace `type: ref` with `type: entryRef`, or use a configured named entryRef type".to_string())
                } else {
                    Diagnostic::error("schema.invalid", "Space schema is invalid.")
                        .with_actual(error)
                };

                diagnostics.push(
                    diagnostic
                        .with_path(FORMA_CONFIG_PATH)
                        .with_location(DiagnosticLocation::Config { field: field_path }),
                );
            }
        }
    }

    diagnostics
}

pub fn parse_space_schema(space: &SpaceDefinition) -> Result<SchemaNode, String> {
    serde_yml::from_value(space.schema.clone()).map_err(|error| error.to_string())
}

pub fn validate_schema_value(
    config: &WorkspaceConfig,
    schema: &SchemaNode,
    value: &Value,
    path: impl Into<String>,
) -> Vec<Diagnostic> {
    validate_entry_value(config, schema, value, path.into(), false)
}

pub(crate) fn validate_entry_value(
    config: &WorkspaceConfig,
    schema: &SchemaNode,
    value: &Value,
    path: String,
    check_dates: bool,
) -> Vec<Diagnostic> {
    let mut diagnostics = ValueDiagnostics {
        items: Vec::new(),
        check_dates,
        template: None,
    };
    validate_value_node(config, schema, value, path, "$", &mut diagnostics);
    diagnostics.items
}

pub fn resolve_runtime_values(config: &WorkspaceConfig, workspace_root: &str) -> RuntimeValues {
    let mut values = BTreeMap::new();
    let mut diagnostics = Vec::new();

    for (name, provider) in &config.runtime.values {
        match resolve_runtime_provider(provider, workspace_root, &config.workspace.timezone) {
            Some(Ok(value)) => {
                values.insert(name.clone(), value);
            }
            Some(Err(message)) => diagnostics.push(
                Diagnostic::warning(
                    "runtime.value.unresolved",
                    format!("Runtime value `{name}` could not be resolved."),
                )
                .with_path(FORMA_CONFIG_PATH)
                .with_location(DiagnosticLocation::Config {
                    field: format!("runtime.values.{name}"),
                })
                .with_actual(message),
            ),
            None => {
                if runtime_provider_required(provider) {
                    diagnostics.push(
                        Diagnostic::warning(
                            "runtime.value.unresolved",
                            format!("Required runtime value `{name}` could not be resolved."),
                        )
                        .with_path(FORMA_CONFIG_PATH)
                        .with_location(DiagnosticLocation::Config {
                            field: format!("runtime.values.{name}"),
                        }),
                    );
                }
            }
        }
    }

    RuntimeValues {
        values,
        diagnostics,
    }
}

pub fn resolve_create_inputs(
    create_inputs: &BTreeMap<String, CreateInput>,
    provided: &BTreeMap<String, Value>,
    runtime_values: &RuntimeValues,
) -> ResolvedCreateInputs {
    let mut resolver = TemplateValueResolver {
        create_inputs,
        provided,
        runtime_values,
        values: BTreeMap::new(),
        resolving: BTreeSet::new(),
        diagnostics: Vec::new(),
    };

    for name in create_inputs.keys() {
        resolver.resolve_input(name);
    }

    ResolvedCreateInputs {
        values: resolver.values,
        diagnostics: resolver.diagnostics,
    }
}

#[derive(Debug)]
pub struct TemplateValueResolver<'a> {
    create_inputs: &'a BTreeMap<String, CreateInput>,
    provided: &'a BTreeMap<String, Value>,
    runtime_values: &'a RuntimeValues,
    values: BTreeMap<String, Value>,
    resolving: BTreeSet<String>,
    diagnostics: Vec<Diagnostic>,
}

impl TemplateValueResolver<'_> {
    fn resolve_input(&mut self, name: &str) -> Option<Value> {
        if let Some(value) = self.values.get(name) {
            return Some(value.clone());
        }
        if let Some(value) = self.provided.get(name) {
            let value = self.apply_input_transform(name, value.clone())?;
            self.values.insert(name.to_string(), value.clone());
            return Some(value);
        }
        if !self.resolving.insert(name.to_string()) {
            self.diagnostics.push(Diagnostic::error(
                "placeholder.cycle",
                format!("Input `{name}` has a cyclic default dependency."),
            ));
            return None;
        }

        let Some(input) = self.create_inputs.get(name) else {
            self.resolving.remove(name);
            return None;
        };

        let resolved = input.default.clone().and_then(|default| {
            let value = match default {
                Value::String(default) => self.render_template(&default).map(Value::String)?,
                value => value,
            };
            self.apply_input_transform(name, value)
        });

        self.resolving.remove(name);

        if let Some(value) = resolved.clone() {
            self.values.insert(name.to_string(), value);
        } else if input.required {
            self.diagnostics.push(Diagnostic::error(
                "input.required",
                format!("Required input `{name}` has no provided value or resolvable default."),
            ));
        }

        resolved
    }

    fn apply_input_transform(&mut self, name: &str, value: Value) -> Option<Value> {
        let Some(transform) = self
            .create_inputs
            .get(name)
            .and_then(|input| input.transform.as_deref())
        else {
            return Some(value);
        };

        let Some(value) = value_to_string(&value) else {
            self.diagnostics.push(Diagnostic::error(
                "transform.invalidInput",
                format!("Input `{name}` transform `{transform}` requires a scalar value."),
            ));
            return None;
        };

        match Transform::parse(transform).and_then(|transform| transform.apply(value)) {
            Ok(value) => Some(Value::String(value)),
            Err(message) => {
                self.diagnostics.push(Diagnostic::error(
                    "transform.failed",
                    format!("Input `{name}` transform `{transform}` failed: {message}."),
                ));
                None
            }
        }
    }

    fn render_template(&mut self, template: &str) -> Option<String> {
        let mut output = String::new();
        let mut cursor = 0;

        for placeholder in placeholders(template) {
            output.push_str(&template[cursor..placeholder.start]);
            let Some(expression) = placeholder.expression else {
                self.diagnostics.push(Diagnostic::error(
                    "placeholder.unclosed",
                    "Placeholder is missing a closing `}}`.",
                ));
                return None;
            };
            let Some(value) = self.resolve_placeholder(expression) else {
                self.diagnostics.push(Diagnostic::error(
                    "placeholder.unresolved",
                    format!("Placeholder `{{{{ {expression} }}}}` could not be resolved."),
                ));
                return None;
            };
            output.push_str(&value);
            cursor = placeholder.end;
        }

        output.push_str(&template[cursor..]);
        Some(output)
    }

    fn resolve_placeholder(&mut self, expression: &str) -> Option<String> {
        if let Some(name) = expression.strip_prefix("input.") {
            return self
                .resolve_input(name)
                .and_then(|value| value_to_string(&value));
        }
        if let Some(name) = expression.strip_prefix("runtime.values.") {
            return self.runtime_values.get(name).and_then(value_to_string);
        }
        None
    }
}

struct Placeholder<'a> {
    start: usize,
    end: usize,
    expression: Option<&'a str>,
}

fn placeholders(text: &str) -> impl Iterator<Item = Placeholder<'_>> {
    let mut cursor = 0;
    std::iter::from_fn(move || {
        let start = cursor + text[cursor..].find("{{")?;
        let rest = &text[start + 2..];
        let expression = rest.split_once("}}").map(|(expression, tail)| {
            cursor = text.len() - tail.len();
            expression.trim()
        });
        if expression.is_none() {
            cursor = text.len();
        }
        Some(Placeholder {
            start,
            end: cursor,
            expression,
        })
    })
}

struct PlaceholderRenderer<'a> {
    context: &'a PlaceholderContext,
    diagnostics: Vec<Diagnostic>,
}

impl PlaceholderRenderer<'_> {
    fn render_template(&mut self, template: &str) -> Option<String> {
        render_template_with(
            template,
            &mut self.diagnostics,
            |expression, diagnostics| {
                let value = if let Some(name) = expression.strip_prefix("input.") {
                    self.context.input.get(name)
                } else if let Some(name) = expression.strip_prefix("runtime.values.") {
                    self.context.runtime_values.get(name)
                } else {
                    None
                };

                value.and_then(value_to_string).or_else(|| {
                    diagnostics.push(Diagnostic::error(
                        "placeholder.unresolved",
                        format!("Placeholder `{{{{ {expression} }}}}` could not be resolved."),
                    ));
                    None
                })
            },
        )
    }
}

fn render_template_with(
    template: &str,
    diagnostics: &mut Vec<Diagnostic>,
    mut resolve: impl FnMut(&str, &mut Vec<Diagnostic>) -> Option<String>,
) -> Option<String> {
    let mut output = String::new();
    let mut cursor = 0;

    for placeholder in placeholders(template) {
        output.push_str(&template[cursor..placeholder.start]);
        let Some(expression) = placeholder.expression else {
            diagnostics.push(Diagnostic::error(
                "placeholder.unclosed",
                "Placeholder is missing a closing `}}`.",
            ));
            return None;
        };
        let value = resolve(expression, diagnostics)?;
        output.push_str(&value);
        cursor = placeholder.end;
    }

    output.push_str(&template[cursor..]);
    Some(output)
}

fn validate_schema_node(
    config: &WorkspaceConfig,
    schema: &SchemaNode,
    path: &str,
    field: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match schema {
        SchemaNode::Object { fields, .. } => {
            for (field_name, field_schema) in fields {
                validate_schema_node(
                    config,
                    field_schema,
                    path,
                    &format!("{field}.fields.{field_name}"),
                    diagnostics,
                );
            }
        }
        SchemaNode::Enum { enum_type, .. } => {
            if !matches!(config.types.get(enum_type), Some(SemanticType::Enum { .. })) {
                diagnostics.push(
                    Diagnostic::error(
                        "schema.enum.invalid",
                        format!("Enum type `{enum_type}` is not defined."),
                    )
                    .with_path(path)
                    .with_location(DiagnosticLocation::Config {
                        field: field.to_string(),
                    }),
                );
            }
        }
        SchemaNode::Named { name, .. } => {
            validate_named_schema_type(config, name, path, field, diagnostics);
        }
        SchemaNode::EntryRef { target, .. } => {
            if let Some(target) = target
                && !matches!(
                    config.types.get(target),
                    Some(SemanticType::EntryRef { .. })
                )
            {
                diagnostics.push(
                    Diagnostic::error(
                        "schema.entryRef.invalid",
                        format!(
                            "Entry reference target `{target}` is not an entryRef semantic type."
                        ),
                    )
                    .with_path(path)
                    .with_location(DiagnosticLocation::Config {
                        field: field.to_string(),
                    }),
                );
            }
        }
        SchemaNode::List { items, .. } => {
            validate_schema_node(config, items, path, field, diagnostics);
        }
        SchemaNode::String { .. }
        | SchemaNode::Number { .. }
        | SchemaNode::Integer { .. }
        | SchemaNode::Boolean { .. }
        | SchemaNode::Date { .. }
        | SchemaNode::DateTime { .. }
        | SchemaNode::Const { .. } => {}
    }
}

fn child_field(field: &str, name: &str) -> String {
    if field == "$" {
        name.to_string()
    } else {
        format!("{field}.{name}")
    }
}

// Template checks can see private defaults and large derived values. Only
// format actual values for document validation, where callers consume them.
struct ValueDiagnostics<'a> {
    items: Vec<Diagnostic>,
    check_dates: bool,
    template: Option<(
        &'a ResolvedWorkspaceModel,
        &'a crate::index::DiscoveryRuntime,
    )>,
}

impl ValueDiagnostics<'_> {
    fn push(&mut self, diagnostic: Diagnostic) {
        self.items.push(diagnostic);
    }

    fn push_actual(&mut self, mut diagnostic: Diagnostic, actual: impl FnOnce() -> String) {
        if self.template.is_none() {
            diagnostic.actual = Some(actual());
        }
        self.push(diagnostic);
    }

    fn type_error(&mut self, path: String, field: &str, expected: &str, actual: &Value) {
        self.push_actual(
            Diagnostic::error(
                "schema.type.invalid",
                format!("Field `{field}` must be {expected}."),
            )
            .with_path(path)
            .with_location(frontmatter_field_location(field))
            .with_expected(expected),
            || format!("{actual:?}"),
        );
    }
}

fn const_error(path: String, field: &str, expected: &Value) -> Diagnostic {
    Diagnostic::error(
        "schema.const.invalid",
        format!("Field `{field}` does not match required const value."),
    )
    .with_path(path)
    .with_location(frontmatter_field_location(field))
    .with_expected(format!("{expected:?}"))
}

fn validate_value_node(
    config: &WorkspaceConfig,
    schema: &SchemaNode,
    value: &Value,
    path: String,
    field: &str,
    diagnostics: &mut ValueDiagnostics,
) {
    if matches!(value, Value::Null) {
        if schema.is_required() {
            diagnostics.push(
                Diagnostic::error(
                    "schema.required",
                    format!("Required field `{field}` is missing."),
                )
                .with_path(path)
                .with_location(frontmatter_field_location(field))
                .with_expected("required field"),
            );
        }
        return;
    }

    if let Some((model, runtime)) = diagnostics.template
        && matches!(
            schema,
            SchemaNode::Named { .. } | SchemaNode::EntryRef { .. }
        )
        && let Some(raw) = value.as_str()
        && let Some(reference) =
            crate::document::collect_semantic_reference_fields(config, model, schema).first()
        && !matches!(
            runtime.resolve_template_reference(raw, reference),
            Ok(crate::index::ResolveResult::Resolved(_))
        )
    {
        // No actual target or transform error text: these may contain private defaults.
        diagnostics.push(
            Diagnostic::warning(
                "template.entryRefUnresolved",
                format!("Field '{field}' does not resolve to a unique existing entry."),
            )
            .with_path(&path)
            .with_location(frontmatter_field_location(field)),
        );
    }
    match schema {
        SchemaNode::Object { fields, .. } => {
            let Some(mapping) = value.as_mapping() else {
                diagnostics.type_error(path, field, "object", value);
                return;
            };
            for (field_name, field_schema) in fields {
                let field_value = mapping
                    .get(Value::String(field_name.clone()))
                    .unwrap_or(&Value::Null);
                validate_value_node(
                    config,
                    field_schema,
                    field_value,
                    path.clone(),
                    &child_field(field, field_name),
                    diagnostics,
                );
            }
        }
        SchemaNode::String { .. } => {
            if !value.is_string() {
                diagnostics.type_error(path, field, "string", value);
            }
        }
        SchemaNode::Number { .. } => {
            if !matches!(value, Value::Number(_)) {
                diagnostics.type_error(path, field, "number", value);
            }
        }
        SchemaNode::Integer { .. } => {
            if !matches!(value, Value::Number(number) if number.as_i64().is_some()) {
                diagnostics.type_error(path, field, "integer", value);
            }
        }
        SchemaNode::Boolean { .. } => {
            if !value.is_bool() {
                diagnostics.type_error(path, field, "boolean", value);
            }
        }
        SchemaNode::Date { .. } => validate_date_like(value, path, field, "date", diagnostics),
        SchemaNode::DateTime { .. } => {
            validate_date_like(value, path, field, "datetime", diagnostics);
        }
        SchemaNode::Const {
            value: expected, ..
        } => {
            if value != expected {
                diagnostics
                    .push_actual(const_error(path, field, expected), || format!("{value:?}"));
            }
        }
        SchemaNode::Enum { enum_type, .. } => {
            let Some(SemanticType::Enum { values }) = config.types.get(enum_type) else {
                diagnostics.push(
                    Diagnostic::error(
                        "schema.enum.invalid",
                        format!("Enum type `{enum_type}` is not defined."),
                    )
                    .with_path(path)
                    .with_location(frontmatter_field_location(field))
                    .with_expected(format!("defined enum type `{enum_type}`")),
                );
                return;
            };

            validate_enum_value(values, value, path, field, diagnostics);
        }
        SchemaNode::Named { name, .. } => {
            validate_named_value(config, name, value, path, field, diagnostics);
        }
        SchemaNode::EntryRef { target, .. } => {
            validate_reference_value(value, path.clone(), field, diagnostics);
            if let Some(target) = target
                && !matches!(
                    config.types.get(target),
                    Some(SemanticType::EntryRef { .. })
                )
            {
                diagnostics.push(
                    Diagnostic::error(
                        "schema.entryRef.invalid",
                        format!(
                            "Entry reference target `{target}` is not an entryRef semantic type."
                        ),
                    )
                    .with_path(path)
                    .with_location(frontmatter_field_location(field))
                    .with_expected(format!("entryRef semantic type `{target}`")),
                );
            }
        }
        SchemaNode::List { items, .. } => {
            let Some(sequence) = value.as_sequence() else {
                diagnostics.type_error(path, field, "list", value);
                return;
            };
            for (index, item) in sequence.iter().enumerate() {
                validate_value_node(
                    config,
                    items,
                    item,
                    path.clone(),
                    &format!("{field}[{index}]"),
                    diagnostics,
                );
            }
        }
    }
}

fn validate_date_like(
    value: &Value,
    path: String,
    field: &str,
    expected: &str,
    diagnostics: &mut ValueDiagnostics,
) {
    let Some(value) = value.as_str() else {
        diagnostics.type_error(path, field, expected, value);
        return;
    };
    let valid = match expected {
        "date" => is_iso_date(value),
        "datetime" => is_iso_datetime(value),
        _ => false,
    };
    if !valid {
        diagnostics.push_actual(
            Diagnostic::error(
                "schema.format.invalid",
                format!("Field `{field}` is not a valid {expected}."),
            )
            .with_path(path)
            .with_location(frontmatter_field_location(field))
            .with_expected(expected.to_string()),
            || value.to_string(),
        );
    } else if diagnostics.check_dates && expected == "date" && civil_date(value).is_none() {
        diagnostics.push(
            Diagnostic::warning(
                "schema.dateImpossible",
                format!("Field '{field}' is not a calendar date in years 0001 through 9999."),
            )
            .with_path(path)
            .with_location(frontmatter_field_location(field)),
        );
    }
}

fn validate_named_schema_type(
    config: &WorkspaceConfig,
    name: &str,
    path: &str,
    field: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if is_primitive_schema_type(name) || !config.types.contains_key(name) {
        diagnostics.push(
            Diagnostic::error(
                "schema.type.invalid",
                format!("Schema type `{name}` is not a defined named type."),
            )
            .with_path(path)
            .with_location(DiagnosticLocation::Config {
                field: field.to_string(),
            }),
        );
    }
}

fn validate_named_value(
    config: &WorkspaceConfig,
    name: &str,
    value: &Value,
    path: String,
    field: &str,
    diagnostics: &mut ValueDiagnostics,
) {
    match config.types.get(name) {
        Some(SemanticType::Enum { values }) => {
            validate_enum_value(values, value, path, field, diagnostics);
        }
        Some(SemanticType::EntryRef { .. }) => {
            validate_reference_value(value, path, field, diagnostics);
        }
        None => diagnostics.push(
            Diagnostic::error(
                "schema.type.invalid",
                format!("Schema type `{name}` is not a defined named type."),
            )
            .with_path(path)
            .with_location(frontmatter_field_location(field))
            .with_expected(format!("defined named type `{name}`")),
        ),
    }
}

fn validate_enum_value(
    values: &[String],
    value: &Value,
    path: String,
    field: &str,
    diagnostics: &mut ValueDiagnostics,
) {
    let Some(actual) = value.as_str() else {
        diagnostics.type_error(path, field, "enum string", value);
        return;
    };

    if !values.iter().any(|value| value == actual) {
        diagnostics.push_actual(
            Diagnostic::error(
                "schema.enum.valueInvalid",
                format!("Field `{field}` has an invalid enum value."),
            )
            .with_path(path)
            .with_location(frontmatter_field_location(field))
            .with_expected(values.join(", ")),
            || actual.to_string(),
        );
    }
}

fn validate_reference_value(
    value: &Value,
    path: String,
    field: &str,
    diagnostics: &mut ValueDiagnostics,
) {
    if !value.is_string() {
        diagnostics.type_error(path, field, "reference string", value);
    }
}

fn is_primitive_schema_type(name: &str) -> bool {
    matches!(
        name,
        "object"
            | "string"
            | "number"
            | "integer"
            | "boolean"
            | "date"
            | "datetime"
            | "const"
            | "enum"
            | "entryRef"
            | "list"
    )
}

fn frontmatter_field_location(field: &str) -> DiagnosticLocation {
    DiagnosticLocation::Frontmatter {
        field: field.to_string(),
        index: None,
    }
}

fn resolve_runtime_provider(
    provider: &RuntimeValueProvider,
    workspace_root: &str,
    timezone: &str,
) -> Option<Result<Value, String>> {
    let resolved = match provider {
        RuntimeValueProvider::Const { value, .. } => Some(Ok(value.clone())),
        RuntimeValueProvider::GitConfig { key, .. } => {
            git_config_value(key).map(|value| Ok(Value::String(value)))
        }
        RuntimeValueProvider::CurrentDate => Some(current_date(timezone).map(Value::String)),
        RuntimeValueProvider::CurrentDateTime => {
            Some(current_datetime(timezone).map(Value::String))
        }
        RuntimeValueProvider::WorkspaceRoot => Some(Ok(Value::String(workspace_root.to_string()))),
    }?;

    Some(resolved.and_then(|value| apply_runtime_transform(provider, value)))
}

fn runtime_provider_required(provider: &RuntimeValueProvider) -> bool {
    match provider {
        RuntimeValueProvider::Const { required, .. }
        | RuntimeValueProvider::GitConfig { required, .. } => *required,
        RuntimeValueProvider::CurrentDate
        | RuntimeValueProvider::CurrentDateTime
        | RuntimeValueProvider::WorkspaceRoot => false,
    }
}

pub(crate) fn runtime_provider_transform(provider: &RuntimeValueProvider) -> Option<&str> {
    match provider {
        RuntimeValueProvider::Const { transform, .. }
        | RuntimeValueProvider::GitConfig { transform, .. } => transform.as_deref(),
        RuntimeValueProvider::CurrentDate
        | RuntimeValueProvider::CurrentDateTime
        | RuntimeValueProvider::WorkspaceRoot => None,
    }
}

fn apply_runtime_transform(provider: &RuntimeValueProvider, value: Value) -> Result<Value, String> {
    let Some(transform) = runtime_provider_transform(provider) else {
        return Ok(value);
    };
    let value =
        value_to_string(&value).ok_or_else(|| "transform requires a scalar value".to_string())?;
    Transform::parse(transform)
        .and_then(|transform| transform.apply(value))
        .map(Value::String)
}

fn git_config_value(key: &str) -> Option<String> {
    let output = Command::new("git").args(["config", key]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let value = String::from_utf8(output.stdout).ok()?.trim().to_string();
    if value.is_empty() { None } else { Some(value) }
}

fn current_date(timezone: &str) -> Result<String, String> {
    let timezone = parse_timezone(timezone)?;
    Ok(Utc::now()
        .with_timezone(&timezone)
        .format("%Y-%m-%d")
        .to_string())
}

fn current_datetime(timezone: &str) -> Result<String, String> {
    let timezone = parse_timezone(timezone)?;
    Ok(Utc::now()
        .with_timezone(&timezone)
        .to_rfc3339_opts(SecondsFormat::Secs, true))
}

pub(crate) fn parse_timezone(timezone: &str) -> Result<Tz, String> {
    timezone
        .parse::<Tz>()
        .map_err(|_| format!("invalid IANA timezone `{timezone}`"))
}

fn value_to_string(value: &Value) -> Option<String> {
    match value {
        Value::String(value) => Some(value.clone()),
        Value::Number(value) => Some(number_to_string(value)),
        Value::Bool(value) => Some(value.to_string()),
        Value::Null | Value::Sequence(_) | Value::Mapping(_) | Value::Tagged(_) => None,
    }
}

fn number_to_string(value: &Number) -> String {
    if let Some(value) = value.as_i64() {
        value.to_string()
    } else if let Some(value) = value.as_u64() {
        value.to_string()
    } else if let Some(value) = value.as_f64() {
        value.to_string()
    } else {
        format!("{value:?}")
    }
}

pub(crate) fn civil_date(value: &str) -> Option<NaiveDate> {
    if value.len() != 10 || value.as_bytes()[4] != b'-' || value.as_bytes()[7] != b'-' {
        return None;
    }
    let date = NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()?;
    ((1..=9999).contains(&date.year()) && date.to_string() == value).then_some(date)
}

fn is_iso_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[..4].iter().all(u8::is_ascii_digit)
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[8..10].iter().all(u8::is_ascii_digit)
}

fn is_iso_datetime(value: &str) -> bool {
    DateTime::parse_from_rfc3339(value).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{RuntimeConfig, SpaceConventions, TypeInput, WorkspaceSettings};

    const FIXTURE_TEMPLATES_DIR: &str = ".forma/spaces/templates";

    fn config_with_task_schema(schema: &str) -> WorkspaceConfig {
        let schema: Value = serde_yml::from_str(schema).unwrap();
        WorkspaceConfig {
            schema_version: 1,
            workspace: WorkspaceSettings {
                name: "Acme".to_string(),
                logo: None,
                canonical_language: "en".to_string(),
                supported_languages: vec!["en".to_string()],
                timezone: "UTC".to_string(),
            },
            runtime: RuntimeConfig::default(),
            guidelines: Vec::new(),
            dashboard: None,
            taxonomies: BTreeMap::new(),
            terms: BTreeMap::new(),
            types: BTreeMap::from([
                (
                    "taskStatus".to_string(),
                    SemanticType::Enum {
                        values: vec![
                            "backlog".to_string(),
                            "doing".to_string(),
                            "done".to_string(),
                        ],
                    },
                ),
                (
                    "member".to_string(),
                    SemanticType::EntryRef {
                        source: ".forma/spaces/members".to_string(),
                        input: TypeInput {
                            transform: Some("slugify".to_string()),
                        },
                    },
                ),
            ]),
            spaces: BTreeMap::from([(
                "tasks".to_string(),
                SpaceDefinition {
                    title: "Tasks".to_string(),
                    display: crate::config::DisplayOptions::default(),
                    description: None,
                    include: "tasks/**/*.md".to_string(),
                    include_patterns: vec!["tasks/**/*.md".to_string()],
                    template: format!("{FIXTURE_TEMPLATES_DIR}/task.md"),
                    create: None,
                    conventions: SpaceConventions::default(),
                    guidelines: Vec::new(),
                    schema,
                },
            )]),
        }
    }

    #[test]
    fn parses_and_validates_valid_starter_schema() {
        let config = config_with_task_schema(
            r#"
type: object
fields:
  kind:
    type: const
    value: task
    required: true
  title:
    type: string
    required: true
  status:
    type: enum
    enum: taskStatus
    required: true
  assignees:
    type: list
    items:
      type: entryRef
      target: member
"#,
        );

        assert!(validate_space_schemas(&config).is_empty());
    }

    #[test]
    fn validates_schema_named_entry_ref_and_enum_types() {
        let config = config_with_task_schema(
            r#"
type: object
fields:
  status:
    type: taskStatus
    required: true
    readonly: true
    label: Status
  owner:
    type: member
    hidden: true
    label: Owner
  assignees:
    type: list
    items:
      type: member
"#,
        );

        assert!(validate_space_schemas(&config).is_empty());
    }

    #[test]
    fn validates_named_entry_ref_and_enum_values() {
        let config = config_with_task_schema(
            r#"
type: object
fields:
  status:
    type: taskStatus
    required: true
  owner:
    type: member
    required: true
"#,
        );
        let schema = parse_space_schema(&config.spaces["tasks"]).unwrap();
        let value = serde_yml::from_str(
            r#"
status: doing
owner: alex-chen
"#,
        )
        .unwrap();

        assert!(validate_schema_value(&config, &schema, &value, "tasks/foo.md").is_empty());
    }

    #[test]
    fn reports_unknown_schema_named_type() {
        let config = config_with_task_schema(
            r#"
type: object
fields:
  owner:
    type: missingPerson
"#,
        );

        let diagnostics = validate_space_schemas(&config);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].code, "schema.type.invalid");
    }

    #[test]
    fn rejects_legacy_ref_schema_primitive() {
        let config = config_with_task_schema(
            r#"
type: object
fields:
  assignee:
    type: ref
    target: member
"#,
        );

        let diagnostics = validate_space_schemas(&config);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].code, "schema.legacyRefType");
    }

    #[test]
    fn reports_invalid_enum_and_ref_targets() {
        let config = config_with_task_schema(
            r#"
type: object
fields:
  status:
    type: enum
    enum: missingStatus
  assignee:
    type: entryRef
    target: missingUser
"#,
        );

        let diagnostics = validate_space_schemas(&config);
        assert_eq!(diagnostics.len(), 2);
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "schema.enum.invalid")
        );
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "schema.entryRef.invalid")
        );
    }

    #[test]
    fn validates_required_type_const_enum_and_list_values() {
        let config = config_with_task_schema(
            r#"
type: object
fields:
  kind:
    type: const
    value: task
    required: true
  title:
    type: string
    required: true
  status:
    type: enum
    enum: taskStatus
    required: true
  assignees:
    type: list
    items:
      type: entryRef
      target: member
"#,
        );
        let schema = parse_space_schema(&config.spaces["tasks"]).unwrap();
        let value = serde_yml::from_str(
            r#"
kind: note
status: later
assignees: alex-chen
"#,
        )
        .unwrap();

        let diagnostics = validate_schema_value(&config, &schema, &value, "tasks/foo.md");

        let required = diagnostics
            .iter()
            .find(|diagnostic| diagnostic.code == "schema.required")
            .expect("missing required diagnostic");
        assert_eq!(
            required.location,
            Some(DiagnosticLocation::Frontmatter {
                field: "title".to_string(),
                index: None,
            })
        );
        assert_eq!(required.expected.as_deref(), Some("required field"));
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "schema.const.invalid")
        );
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "schema.enum.valueInvalid")
        );
        let type_error = diagnostics
            .iter()
            .find(|diagnostic| diagnostic.code == "schema.type.invalid")
            .expect("missing type diagnostic");
        assert_eq!(
            type_error.location,
            Some(DiagnosticLocation::Frontmatter {
                field: "assignees".to_string(),
                index: None,
            })
        );
        assert_eq!(type_error.expected.as_deref(), Some("list"));
    }

    #[test]
    fn reports_invalid_schema_node_shape() {
        let config = config_with_task_schema(
            r#"
type: object
fields:
  title:
    type: list
"#,
        );

        let diagnostics = validate_space_schemas(&config);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].code, "schema.invalid");
    }

    #[test]
    fn validates_scalar_date_and_datetime_values() {
        let config = config_with_task_schema(
            r#"
type: object
fields:
  estimate:
    type: number
  count:
    type: integer
  active:
    type: boolean
  dueDate:
    type: date
  createdAt:
    type: datetime
  scheduledAt:
    type: datetime
"#,
        );
        let schema = parse_space_schema(&config.spaces["tasks"]).unwrap();
        let valid = serde_yml::from_str(
            r#"
estimate: 1.5
count: 3
active: true
dueDate: "2026-05-19"
createdAt: "2026-05-19T10:30:00+08:00"
scheduledAt: "2026-05-19T02:30:00Z"
"#,
        )
        .unwrap();
        let invalid = serde_yml::from_str(
            r#"
estimate: high
count: 1.5
active: yes
dueDate: "2026/05/19"
createdAt: "2026-05-19 10:30"
scheduledAt: "2026-05-19T10:30:00"
"#,
        )
        .unwrap();

        assert!(validate_schema_value(&config, &schema, &valid, "tasks/valid.md").is_empty());

        let diagnostics = validate_schema_value(&config, &schema, &invalid, "tasks/invalid.md");

        assert_eq!(diagnostics.len(), 6);
        assert!(
            diagnostics
                .iter()
                .all(|diagnostic| diagnostic.actual.is_some())
        );
        assert_eq!(
            diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.code == "schema.type.invalid")
                .count(),
            3
        );
        assert_eq!(
            diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.code == "schema.format.invalid")
                .count(),
            3
        );
    }

    #[test]
    fn validates_yaml_numeric_types_without_string_coercion() {
        let config = config_with_task_schema(
            r#"
type: object
fields:
  ratio:
    type: number
    required: true
  count:
    type: integer
    required: true
  ordinal:
    type: string
    required: true
"#,
        );
        let schema = parse_space_schema(&config.spaces["tasks"]).unwrap();

        let valid = serde_yml::from_str(
            r#"
ratio: 1.5
count: -2
ordinal: 01
"#,
        )
        .unwrap();
        assert!(validate_schema_value(&config, &schema, &valid, "tasks/valid.md").is_empty());

        let quoted_number = serde_yml::from_str(
            r#"
ratio: "1.5"
count: 2
ordinal: 01
"#,
        )
        .unwrap();
        let diagnostics =
            validate_schema_value(&config, &schema, &quoted_number, "tasks/quoted-number.md");
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].code, "schema.type.invalid");
        assert_eq!(diagnostics[0].expected.as_deref(), Some("number"));
        assert_eq!(
            diagnostics[0].location,
            Some(DiagnosticLocation::Frontmatter {
                field: "ratio".to_string(),
                index: None,
            })
        );

        let fractional_integer = serde_yml::from_str(
            r#"
ratio: 1.5
count: 2.0
ordinal: 01
"#,
        )
        .unwrap();
        let diagnostics = validate_schema_value(
            &config,
            &schema,
            &fractional_integer,
            "tasks/fractional-integer.md",
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].code, "schema.type.invalid");
        assert_eq!(diagnostics[0].expected.as_deref(), Some("integer"));
        assert_eq!(
            diagnostics[0].location,
            Some(DiagnosticLocation::Frontmatter {
                field: "count".to_string(),
                index: None,
            })
        );

        let quoted_integer = serde_yml::from_str(
            r#"
ratio: 1.5
count: "2"
ordinal: 01
"#,
        )
        .unwrap();
        let diagnostics =
            validate_schema_value(&config, &schema, &quoted_integer, "tasks/quoted-integer.md");
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].code, "schema.type.invalid");
        assert_eq!(diagnostics[0].expected.as_deref(), Some("integer"));
        assert_eq!(
            diagnostics[0].location,
            Some(DiagnosticLocation::Frontmatter {
                field: "count".to_string(),
                index: None,
            })
        );
    }

    #[test]
    fn resolves_runtime_values_from_const_and_workspace_root() {
        let mut config = config_with_task_schema("type: object\nfields: {}\n");
        config.runtime.values.insert(
            "currentUserId".to_string(),
            RuntimeValueProvider::Const {
                value: Value::String("Alex Chen".to_string()),
                required: true,
                transform: Some("slugify".to_string()),
            },
        );
        config.runtime.values.insert(
            "workspaceRoot".to_string(),
            RuntimeValueProvider::WorkspaceRoot,
        );

        let runtime = resolve_runtime_values(&config, ".");

        assert!(runtime.diagnostics.is_empty());
        assert_eq!(
            runtime.get_string("currentUserId").as_deref(),
            Some("alex-chen")
        );
        assert_eq!(runtime.get_string("workspaceRoot").as_deref(), Some("."));
    }

    #[test]
    fn warns_for_unresolved_required_runtime_values() {
        let mut config = config_with_task_schema("type: object\nfields: {}\n");
        config.runtime.values.insert(
            "currentUserId".to_string(),
            RuntimeValueProvider::GitConfig {
                key: "forma.missing-key-for-test".to_string(),
                required: true,
                transform: Some("slugify".to_string()),
            },
        );

        let runtime = resolve_runtime_values(&config, ".");

        assert_eq!(runtime.diagnostics.len(), 1);
        assert_eq!(runtime.diagnostics[0].code, "runtime.value.unresolved");
    }

    #[test]
    fn resolves_current_date_and_datetime_with_workspace_timezone() {
        let mut config = config_with_task_schema("type: object\nfields: {}\n");
        config.workspace.timezone = "Asia/Shanghai".to_string();
        config
            .runtime
            .values
            .insert("currentDate".to_string(), RuntimeValueProvider::CurrentDate);
        config.runtime.values.insert(
            "currentDateTime".to_string(),
            RuntimeValueProvider::CurrentDateTime,
        );

        let runtime = resolve_runtime_values(&config, ".");
        let date = runtime.get_string("currentDate").unwrap();
        let datetime = runtime.get_string("currentDateTime").unwrap();

        assert!(runtime.diagnostics.is_empty());
        assert_eq!(date.len(), 10);
        assert!(datetime.ends_with("+08:00"));
    }

    #[test]
    fn reports_invalid_workspace_timezone_for_time_runtime_values() {
        let mut config = config_with_task_schema("type: object\nfields: {}\n");
        config.workspace.timezone = "Not/AZone".to_string();
        config
            .runtime
            .values
            .insert("currentDate".to_string(), RuntimeValueProvider::CurrentDate);

        let runtime = resolve_runtime_values(&config, ".");

        assert_eq!(runtime.diagnostics.len(), 1);
        assert_eq!(runtime.diagnostics[0].code, "runtime.value.unresolved");
    }

    #[test]
    fn resolves_create_input_defaults_dependency_graph_and_transform() {
        let inputs = BTreeMap::from([
            (
                "title".to_string(),
                CreateInput {
                    required: true,
                    ..CreateInput::default()
                },
            ),
            (
                "slug".to_string(),
                CreateInput {
                    default: Some(Value::String("{{ input.title }}".to_string())),
                    transform: Some("slugify".to_string()),
                    ..CreateInput::default()
                },
            ),
            (
                "filename".to_string(),
                CreateInput {
                    default: Some(Value::String("{{ input.slug }}.md".to_string())),
                    ..CreateInput::default()
                },
            ),
            (
                "createdAt".to_string(),
                CreateInput {
                    default: Some(Value::String(
                        "{{ runtime.values.currentDateTime }}".to_string(),
                    )),
                    ..CreateInput::default()
                },
            ),
        ]);
        let provided = BTreeMap::from([(
            "title".to_string(),
            Value::String("User Registration".to_string()),
        )]);
        let runtime = RuntimeValues {
            values: BTreeMap::from([(
                "currentDateTime".to_string(),
                Value::String("2026-05-19T00:00:00Z".to_string()),
            )]),
            diagnostics: Vec::new(),
        };

        let resolved = resolve_create_inputs(&inputs, &provided, &runtime);

        assert!(resolved.diagnostics.is_empty());
        assert_eq!(
            resolved.values["slug"],
            Value::String("user-registration".to_string())
        );
        assert_eq!(
            resolved.values["filename"],
            Value::String("user-registration.md".to_string())
        );
        assert_eq!(
            resolved.values["createdAt"],
            Value::String("2026-05-19T00:00:00Z".to_string())
        );
    }

    #[test]
    fn detects_placeholder_cycles() {
        let inputs = BTreeMap::from([
            (
                "a".to_string(),
                CreateInput {
                    default: Some(Value::String("{{ input.b }}".to_string())),
                    required: true,
                    ..CreateInput::default()
                },
            ),
            (
                "b".to_string(),
                CreateInput {
                    default: Some(Value::String("{{ input.a }}".to_string())),
                    required: true,
                    ..CreateInput::default()
                },
            ),
        ]);
        let runtime = RuntimeValues {
            values: BTreeMap::new(),
            diagnostics: Vec::new(),
        };

        let resolved = resolve_create_inputs(&inputs, &BTreeMap::new(), &runtime);

        assert!(
            resolved
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "placeholder.cycle")
        );
    }

    #[test]
    fn reports_missing_required_create_input() {
        let inputs = BTreeMap::from([(
            "title".to_string(),
            CreateInput {
                required: true,
                ..CreateInput::default()
            },
        )]);
        let runtime = RuntimeValues {
            values: BTreeMap::new(),
            diagnostics: Vec::new(),
        };

        let resolved = resolve_create_inputs(&inputs, &BTreeMap::new(), &runtime);

        assert!(resolved.values.is_empty());
        assert_eq!(resolved.diagnostics.len(), 1);
        assert_eq!(resolved.diagnostics[0].code, "input.required");
    }

    #[test]
    fn reports_unknown_transform() {
        let inputs = BTreeMap::from([(
            "slug".to_string(),
            CreateInput {
                default: Some(Value::String("User Registration".to_string())),
                transform: Some("unknownTransform".to_string()),
                ..CreateInput::default()
            },
        )]);
        let runtime = RuntimeValues {
            values: BTreeMap::new(),
            diagnostics: Vec::new(),
        };

        let resolved = resolve_create_inputs(&inputs, &BTreeMap::new(), &runtime);

        assert!(resolved.values.is_empty());
        assert_eq!(resolved.diagnostics.len(), 1);
        assert_eq!(resolved.diagnostics[0].code, "transform.failed");
    }

    #[test]
    fn reports_unclosed_and_unresolved_placeholders() {
        let unclosed_inputs = BTreeMap::from([(
            "title".to_string(),
            CreateInput {
                default: Some(Value::String("{{ input.slug".to_string())),
                ..CreateInput::default()
            },
        )]);
        let unresolved_inputs = BTreeMap::from([
            (
                "title".to_string(),
                CreateInput {
                    default: Some(Value::String("{{ config.title }}".to_string())),
                    ..CreateInput::default()
                },
            ),
            (
                "summary".to_string(),
                CreateInput {
                    default: Some(Value::String("{{ runtime.values.missing }}".to_string())),
                    ..CreateInput::default()
                },
            ),
        ]);
        let runtime = RuntimeValues {
            values: BTreeMap::new(),
            diagnostics: Vec::new(),
        };

        let unclosed = resolve_create_inputs(&unclosed_inputs, &BTreeMap::new(), &runtime);
        let unresolved = resolve_create_inputs(&unresolved_inputs, &BTreeMap::new(), &runtime);

        assert!(
            unclosed
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "placeholder.unclosed")
        );
        assert_eq!(
            unresolved
                .diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.code == "placeholder.unresolved")
                .count(),
            2
        );
    }

    #[test]
    fn does_not_render_null_input_as_string_null() {
        let inputs = BTreeMap::from([(
            "summaryLine".to_string(),
            CreateInput {
                default: Some(Value::String("Summary: {{ input.summary }}".to_string())),
                ..CreateInput::default()
            },
        )]);
        let provided = BTreeMap::from([("summary".to_string(), Value::Null)]);
        let runtime = RuntimeValues {
            values: BTreeMap::new(),
            diagnostics: Vec::new(),
        };

        let resolved = resolve_create_inputs(&inputs, &provided, &runtime);

        assert!(!resolved.values.values().any(|value| {
            value
                .as_str()
                .is_some_and(|value| value.contains("null") || value.contains("Null"))
        }));
        assert!(
            resolved
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "placeholder.unresolved")
        );
    }

    #[test]
    fn does_not_render_null_runtime_value_as_string_null() {
        let inputs = BTreeMap::from([(
            "ownerLine".to_string(),
            CreateInput {
                default: Some(Value::String(
                    "Owner: {{ runtime.values.owner }}".to_string(),
                )),
                ..CreateInput::default()
            },
        )]);
        let runtime = RuntimeValues {
            values: BTreeMap::from([("owner".to_string(), Value::Null)]),
            diagnostics: Vec::new(),
        };

        let resolved = resolve_create_inputs(&inputs, &BTreeMap::new(), &runtime);

        assert!(!resolved.values.values().any(|value| {
            value
                .as_str()
                .is_some_and(|value| value.contains("null") || value.contains("Null"))
        }));
        assert!(
            resolved
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "placeholder.unresolved")
        );
    }
}

#[cfg(test)]
mod markdown_template_tests {
    use super::*;
    #[test]
    fn optional_absence_is_not_null_or_a_missing_text_fragment() {
        let inputs = BTreeMap::from([("value".into(), CreateInput::default())]);
        let mut context = PlaceholderContext {
            input: BTreeMap::new(),
            runtime_values: BTreeMap::new(),
        };
        let source = "---\nvalue: '{{ input.value }}'\n---\nBody";
        let rendered = render_markdown_template(source, &context, &inputs)
            .value
            .unwrap();
        assert!(
            !crate::FormaMarkdownDocument::parse(&rendered)
                .frontmatter
                .value
                .unwrap()
                .as_mapping()
                .unwrap()
                .contains_key(Value::String("value".into()))
        );
        context.input.insert("value".into(), Value::Null);
        let rendered = render_markdown_template(source, &context, &inputs)
            .value
            .unwrap();
        let document = crate::FormaMarkdownDocument::parse(&rendered);
        assert!(
            document
                .frontmatter
                .value
                .unwrap()
                .as_mapping()
                .unwrap()
                .contains_key(Value::String("value".into()))
        );
        context.input.clear();
        for invalid in [
            "---\nvalue: 'prefix {{ input.value }}'\n---\n",
            "---\nvalue: ['{{ input.value }}']\n---\n",
            "---\nvalue: '{{ input.unknown }}'\n---\n",
            "---\nvalue: '{{ input.value }}'\n---\n{{ input.value }}",
        ] {
            assert!(
                render_markdown_template(invalid, &context, &inputs)
                    .value
                    .is_none()
            );
        }
    }
    #[test]
    fn markdown_templates_accept_resolved_yaml_scalars_and_literal_exclamation_marks() {
        let inputs = BTreeMap::from([("value".into(), CreateInput::default())]);
        let context = PlaceholderContext {
            input: [("value".into(), Value::from(42))].into(),
            runtime_values: BTreeMap::new(),
        };
        let template = "---\ntitle: !!str 123\ncount: !!int '4'\nvalue: !!str '{{ input.value }}'\nlabel: '!private text'\n---\nBody";
        let source = render_markdown_template(template, &context, &inputs)
            .value
            .unwrap();
        let fields = crate::FormaMarkdownDocument::parse(&source)
            .frontmatter
            .value
            .unwrap();
        assert_eq!(fields["title"], "123");
        assert_eq!(fields["count"], 4);
        assert_eq!(fields["value"], 42);
        assert_eq!(fields["label"], "!private text");
    }

    #[test]
    fn whole_yaml_values_keep_types_while_embedded_values_are_text() {
        let inputs = BTreeMap::from([("value".into(), CreateInput::default())]);
        for value in [Value::Bool(false), Value::from(42), Value::from("true")] {
            let context = PlaceholderContext {
                input: [("value".into(), value.clone())].into(),
                runtime_values: [("flag".into(), Value::Bool(true))].into(),
            };
            let template = "---\r\nitems: ['{{ input.value }}']\r\nflag: '{{ runtime.values.flag }}'\r\nlabel: 'item {{ input.value }}'\r\n---\r\n{{ input.value }}";
            let source = render_markdown_template(template, &context, &inputs)
                .value
                .unwrap();
            let doc = crate::FormaMarkdownDocument::parse(&source);
            let fields = doc.frontmatter.value.unwrap();
            assert_eq!(fields["items"][0], value);
            assert_eq!(fields["flag"], true);
            assert_eq!(fields["label"], format!("item {}", doc.body));
            assert_eq!(doc.body, value_to_string(&value).unwrap());
        }
    }

    #[test]
    fn markdown_body_substitution_is_literal_and_single_pass() {
        let context = PlaceholderContext {
            input: [(
                "value".into(),
                Value::String("a\"b\n{{ input.other }}".into()),
            )]
            .into(),
            runtime_values: BTreeMap::new(),
        };
        assert_eq!(
            render_markdown_template("\"{{ input.value }}\"", &context, &BTreeMap::new())
                .value
                .as_deref(),
            Some("\"a\"b\n{{ input.other }}\"")
        );
    }
}
