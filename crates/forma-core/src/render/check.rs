use super::*;
use crate::path::PathBounds;
use crate::schema::{SchemaNode, parse_space_schema};

// Inspect the already parsed, configured document. Never materialize view items,
// execute providers, or treat an empty projection as evidence of a bad filter.
pub(crate) fn check_view(
    workspace: &FormaWorkspace,
    path: &str,
    source: &str,
    document: &FormaMarkdownDocument,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let body = &document.body;
    let mounts = view_mounts(body, body, view_body_offset(source, body))
        .take(2)
        .collect::<Vec<_>>();
    check_view_mounts(document, path, &mounts, diagnostics);
    let Some(definition) = parse_view_definition(document, path, diagnostics) else {
        return;
    };
    if !has_renderer(&definition) {
        diagnostics.push(
            Diagnostic::error("view.modeInvalid", "View mode has no supported renderer.")
                .with_path(path)
                .with_location(frontmatter_field_location("mode"))
                .with_actual(&definition.mode),
        );
    }
    let before = diagnostics.len();
    let valid = view_definition_is_valid(
        &definition,
        &workspace.config,
        &workspace.model,
        path,
        diagnostics,
    );
    if (!valid && before == diagnostics.len())
        || (definition.mode == "kanban" && definition.kanban.is_none())
    {
        diagnostics
            .push(Diagnostic::error("view.invalid", "View definition is invalid.").with_path(path));
    }
    check_binding_targets(&definition, path, diagnostics);
    if check_source(
        &workspace.config,
        definition.source.as_ref(),
        path,
        diagnostics,
    ) && valid
    {
        check_bindings(workspace, &definition, path, diagnostics);
    }
    if let Some(metadata) = document.frontmatter.value.as_ref() {
        check_query_root(metadata.get("query"), "query", path, diagnostics);
        if let Some(columns) = metadata["kanban"]["columns"].as_sequence() {
            for (index, column) in columns.iter().enumerate() {
                check_query_root(
                    column.get("query"),
                    &format!("kanban.columns[{index}].query"),
                    path,
                    diagnostics,
                );
            }
        }
    }
    let queries = definition.query.iter().chain(
        definition
            .kanban
            .iter()
            .flat_map(|board| board.columns.iter().filter_map(|col| col.query.as_ref())),
    );
    for query in queries {
        for node in query.all.iter().chain(&query.any).chain(&query.not) {
            check_predicate(node, path, diagnostics);
        }
    }
}

// QueryDefinition accepts extension keys. A predicate at the root is
// silently dropped, however, and can cause every page to be selected.
fn check_query_root(
    value: Option<&Value>,
    field: &str,
    path: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(query) = value else { return };
    check_query_sources(query, field, path, diagnostics);
    if query.get("op").is_some() || query.get("field").is_some() {
        diagnostics.push(
            Diagnostic::error(
                "view.queryInvalid",
                "Put query predicates inside all, any or not.",
            )
            .with_path(path)
            .with_location(frontmatter_field_location(field)),
        );
    }
}

// QueryNode discards unknown keys. Walk only query branches in the original
// YAML so a predicate's value can still contain arbitrary data named source.
fn check_query_sources(node: &Value, field: &str, path: &str, diagnostics: &mut Vec<Diagnostic>) {
    if node.get("source").is_some() {
        diagnostics.push(
            Diagnostic::error(
                "view.queryInvalid",
                "Put source on the view, outside the query.",
            )
            .with_path(path)
            .with_location(frontmatter_field_location(&format!("{field}.source"))),
        );
    }
    for group in ["all", "any", "not"] {
        if let Some(children) = node.get(group).and_then(Value::as_sequence) {
            for (index, child) in children.iter().enumerate() {
                check_query_sources(
                    child,
                    &format!("{field}.{group}[{index}]"),
                    path,
                    diagnostics,
                );
            }
        }
    }
}

fn frontmatter_field_location(field: &str) -> DiagnosticLocation {
    DiagnosticLocation::Frontmatter {
        field: field.to_owned(),
        index: None,
    }
}

// These operands can never match in the renderer. Keep this diagnostic local
// to check so a typo in one predicate doesn't change the rest of a live view.
fn check_predicate(node: &QueryNode, path: &str, diagnostics: &mut Vec<Diagnostic>) {
    if !node.all.is_empty() || !node.any.is_empty() || !node.not.is_empty() {
        if node.op.is_some() || node.field.is_some() {
            diagnostics.push(
                Diagnostic::error(
                    "view.queryInvalid",
                    "Separate nested query groups and leaf predicates.",
                )
                .with_path(path),
            );
        }
        for child in node.all.iter().chain(&node.any).chain(&node.not) {
            check_predicate(child, path, diagnostics);
        }
        return;
    }
    let Some(field) = query_node_target(node) else {
        return;
    };
    let message = match node.op {
        _ if field.starts_with("fields.") && field.split('.').any(str::is_empty) => {
            "View query requires a nonempty field path."
        }
        Some(QueryOperator::In) if !node.value.as_ref().is_some_and(Value::is_sequence) => {
            "View query 'in' requires a list value."
        }
        Some(QueryOperator::Equals | QueryOperator::Contains) if node.value.is_none() => {
            "View query predicate requires a value."
        }
        _ => return,
    };
    diagnostics.push(
        Diagnostic::error("view.queryInvalid", message)
            .with_path(path)
            .with_actual(field),
    );
}

fn check_source(
    config: &WorkspaceConfig,
    source: Option<&ViewSource>,
    path: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    let before = diagnostics.len();
    let Some(source) = source else { return true };
    // view_source_is_valid already compiles each glob. Apply the persisted
    // path part of WorkspaceGlob validation here without changing live views.
    for (key, patterns) in [("include", &source.include), ("exclude", &source.exclude)] {
        for (i, pattern) in patterns.iter().enumerate() {
            if crate::path::WorkspacePath::parse_config(pattern).is_err() {
                diagnostics.push(
                    Diagnostic::error(
                        "view.sourceInvalid",
                        "View globs must be workspace-relative POSIX paths.",
                    )
                    .with_path(path)
                    .with_location(frontmatter_field_location(&format!("source.{key}[{i}]")))
                    .with_actual(pattern),
                );
            }
        }
    }
    for (taxonomy, terms) in &source.taxonomy {
        // Empty lists impose no restriction during rendering.
        if terms.is_empty() {
            continue;
        }
        let location = frontmatter_field_location(&format!("source.taxonomy.{taxonomy}"));
        if !config.taxonomies.contains_key(taxonomy) {
            diagnostics.push(
                Diagnostic::error(
                    "view.taxonomyMissing",
                    "View source taxonomy is not configured.",
                )
                .with_path(path)
                .with_location(location)
                .with_actual(taxonomy),
            );
            continue;
        }
        let configured = config.terms.get(taxonomy);
        for term in terms.iter().collect::<BTreeSet<_>>() {
            if !configured.is_some_and(|terms| terms.contains_key(term)) {
                diagnostics.push(
                    Diagnostic::error(
                        "view.termMissing",
                        format!("View source term is not configured in taxonomy '{taxonomy}'."),
                    )
                    .with_path(path)
                    .with_location(location.clone())
                    .with_actual(term),
                );
            }
        }
    }
    before == diagnostics.len()
}

fn check_binding_targets(
    definition: &ViewDefinition,
    path: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    // An unreadable column, ineffective sort or impossible edge rule still
    // leaves a usable projection. Keep these upgrade diagnostics advisory.
    let mut target = |field: &str, location: String| {
        if !is_supported_target(field) || field.split('.').any(str::is_empty) {
            diagnostics.push(
                Diagnostic::warning(
                    "view.bindingTargetInvalid",
                    "Use a supported entry property or fields.<path>.",
                )
                .with_path(path)
                .with_location(frontmatter_field_location(&location))
                .with_actual(field),
            );
        }
    };
    for (i, sort) in definition.sort.iter().enumerate() {
        target(&sort.field, format!("sort[{i}].field"));
    }
    if definition.mode == "table"
        && let Some(table) = &definition.table
    {
        for (i, column) in table.columns.iter().enumerate() {
            target(column.field(), format!("table.columns[{i}]"));
        }
    }
    if definition.mode == "kanban"
        && let Some(board) = &definition.kanban
    {
        for (i, column) in board.columns.iter().enumerate() {
            for (j, sort) in column.sort.iter().enumerate() {
                target(&sort.field, format!("kanban.columns[{i}].sort[{j}].field"));
            }
        }
    }
    if definition.mode == "graph"
        && let Some(graph) = &definition.graph
    {
        for (i, edge) in graph.edges.iter().enumerate() {
            if let Some(intent) = edge.intent
                && (edge.source == GraphEdgeSource::Fields)
                    != (intent == ReferenceIntent::Reference)
            {
                diagnostics.push(
                    Diagnostic::warning(
                        "view.bindingTargetInvalid",
                        "Field edges use reference intent. Body edges use link or embed.",
                    )
                    .with_path(path)
                    .with_location(frontmatter_field_location(&format!(
                        "graph.edges[{i}].intent"
                    ))),
                );
            }
        }
    }
}

fn source_can_select_group(source: &ViewSource, patterns: &[String]) -> bool {
    let excluded = |pattern: &str| {
        let bounds = PathBounds::glob(pattern);
        source
            .exclude
            .iter()
            .any(|excluded| pattern == excluded || bounds.covered_by(excluded))
    };
    patterns.iter().any(|pattern| {
        !excluded(pattern)
            && (source.include.is_empty()
                || source.include.iter().any(|include| {
                    !excluded(include)
                        && PathBounds::glob(pattern).may_overlap(&PathBounds::glob(include))
                }))
    })
}

// Evaluate only direct entry.space predicates. Other conditions may depend on
// individual pages and cannot rule out the group at configuration time.
fn query_can_select_group(query: &QueryDefinition, group: &str) -> bool {
    let matches = |node: &QueryNode| {
        if node.field.as_deref() != Some("entry.space")
            || !node.all.is_empty()
            || !node.any.is_empty()
            || !node.not.is_empty()
        {
            return None;
        }
        Some(query_value_matches(
            node,
            Some(Value::String(group.to_owned())),
        ))
    };
    query.all.iter().all(|node| matches(node) != Some(false))
        && (query.any.is_empty() || query.any.iter().any(|node| matches(node) != Some(false)))
        && query.not.iter().all(|node| matches(node) != Some(true))
}

fn check_bindings(
    workspace: &FormaWorkspace,
    definition: &ViewDefinition,
    path: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let graph = definition
        .graph
        .as_ref()
        .filter(|_| definition.mode == "graph");
    let edges = graph
        .into_iter()
        .flat_map(|graph| &graph.edges)
        .enumerate()
        .filter(|(_, edge)| edge.source == GraphEdgeSource::Fields)
        .collect::<Vec<_>>();
    let bindings = match definition.mode.as_str() {
        "calendar" => definition.calendar.as_ref(),
        "gantt" => definition.gantt.as_ref(),
        _ => None,
    };
    if edges.is_empty() && bindings.is_none() {
        return;
    }
    // Regular queries may use undeclared frontmatter. Temporal bindings and
    // graph reference fields require declarations, even in an empty workspace.
    let schemas = workspace
        .model
        .content_group_term_ids()
        .filter(|(term, id)| {
            let group = id.as_str();
            definition
                .query
                .as_ref()
                .is_none_or(|q| query_can_select_group(q, group))
                && definition.source.as_ref().is_none_or(|source| {
                    workspace
                        .model
                        .scan_plan()
                        .space_patterns()
                        .get(group)
                        .is_none_or(|patterns| source_can_select_group(source, patterns.patterns()))
                })
                && definition
                    .space
                    .as_deref()
                    .is_none_or(|space| space == id.as_str())
                && definition
                    .source
                    .as_ref()
                    .and_then(|s| s.taxonomy.get(term.taxonomy().as_str()))
                    .is_none_or(|terms| {
                        terms.is_empty() || terms.iter().any(|t| t == term.term().as_str())
                    })
        })
        .filter_map(|(_, id)| workspace.model.content_group(id.as_str()))
        .map(parse_space_schema)
        .collect::<Result<Vec<_>, _>>();
    let Ok(schemas) = schemas else { return };

    if !edges.is_empty() {
        let refs = schemas
            .iter()
            .flat_map(|schema| {
                crate::document::collect_semantic_reference_fields(
                    &workspace.config,
                    &workspace.model,
                    schema,
                )
            })
            .map(|reference| reference.field)
            .collect::<BTreeSet<_>>();
        for (i, edge) in edges {
            let location = frontmatter_field_location(&format!("graph.edges[{i}].field"));
            let Some(field) = edge.field.as_ref().filter(|name| !name.trim().is_empty()) else {
                diagnostics.push(
                    Diagnostic::error(
                        "view.graphEdgeInvalid",
                        "Graph edges from fields require a reference field.",
                    )
                    .with_path(path)
                    .with_location(location),
                );
                continue;
            };
            if !schemas.is_empty() && !refs.contains(field) {
                diagnostics.push(
                    Diagnostic::warning(
                        "view.bindingSchemaInvalid",
                        format!(
                            "No selected content group declares '{field}' as an entry reference."
                        ),
                    )
                    .with_path(path)
                    .with_location(location),
                );
            }
        }
    }
    let Some(bindings) = bindings else { return };
    if schemas.is_empty() {
        return;
    }
    check_temporal_bindings(
        &workspace.config,
        &definition.mode,
        bindings,
        &schemas,
        path,
        diagnostics,
    );
}

fn check_temporal_bindings(
    config: &WorkspaceConfig,
    mode: &str,
    bindings: &Value,
    schemas: &[SchemaNode],
    path: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    use gantt::AuxKind;
    let target = |name: &str| {
        bindings
            .get(name)
            .and_then(|b| b.get("field"))
            .and_then(Value::as_str)
            .and_then(normalized_field_path)
    };
    // An invalid start prevents only the pairwise type check. The end must
    // still be temporal, and the Gantt auxiliary bindings are independent.
    let mut compatible_start = None;
    for (name, auxiliary) in [
        ("start", None),
        ("end", None),
        ("progress", Some(AuxKind::Integer)),
        ("milestone", Some(AuxKind::Boolean)),
        ("dependencies", Some(AuxKind::Reference)),
    ] {
        let Some(field) = target(name) else { continue };
        // A mixed view can intentionally include groups without this field.
        // Only warn when no possible group supports the binding.
        let compatible = schemas.iter().any(|schema| {
            let Ok(Some(node)) = temporal::field_node(schema, field) else {
                return false;
            };
            if let Some(kind) = auxiliary {
                return gantt::auxiliary_kind(node, config, kind).is_some();
            }
            let Some(kind) = temporal::temporal_type(node) else {
                return false;
            };
            if name == "end"
                && let Some(start) = compatible_start
            {
                return temporal::field_node(schema, start)
                    .ok()
                    .flatten()
                    .and_then(temporal::temporal_type)
                    == Some(kind);
            }
            true
        });
        if !compatible {
            diagnostics.push(
                Diagnostic::warning(
                    "view.bindingSchemaInvalid",
                    format!("No selected content group has a compatible '{name}' binding for fields.{field}."),
                )
                .with_path(path)
                .with_location(frontmatter_field_location(&format!("{mode}.{name}.field"))),
            );
        } else if name == "start" {
            compatible_start = Some(field);
        }
    }
}
