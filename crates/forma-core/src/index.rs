use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_yml::Value;

use crate::config::{ConfigError, DisplayOptions, FormaWorkspace, WorkspaceConfig, load_workspace};
use crate::diagnostics::{Diagnostic, DiagnosticLocation, DiagnosticSummary, OperationStatus};
use crate::document::{
    DocumentReference, DocumentReferenceSyntax, ReferenceOccurrence, ReferenceOccurrenceResolution,
    SemanticReferenceField, apply_reference_transform, collect_semantic_reference_fields,
    is_explicit_path_reference, parsed_frontmatter_references, source_span,
};
use crate::markdown::{
    FormaMarkdownDocument, FormaReferenceIntent, FormaReferenceSyntax, MarkdownFragmentProjection,
    SourceSpan, resolve_markdown_title,
};
use crate::model::ResolvedWorkspaceModel;
use crate::operations::workspace_skill_diagnostics;
use crate::path::WorkspacePath;
use crate::routes::{
    DIRECTORY_INDEX_NAME, DirectoryIntroduction, RouteDirectory, directory_content_mounts,
    is_reserved_document_source, route_directories,
};
use crate::schema::parse_space_schema;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SummaryIndex {
    pub schema_version: u16,
    pub workspace: IndexWorkspace,
    pub spaces: Vec<IndexSpace>,
    pub views: Vec<IndexView>,
    pub entries: Vec<IndexEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexWorkspace {
    pub name: String,
    pub canonical_language: String,
    pub supported_languages: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexSpace {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "DisplayOptions::is_empty")]
    pub display: DisplayOptions,
    pub include: String,
    pub include_patterns: Vec<String>,
    pub entry_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexView {
    pub id: String,
    pub path: String,
    pub surface: String,
    pub mode: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<IndexViewSource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "DisplayOptions::is_empty")]
    pub display: DisplayOptions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexViewSource {
    #[serde(rename = "type")]
    pub source_type: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub include: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub taxonomy: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexEntry {
    pub path: String,
    pub space: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub taxonomies: BTreeMap<String, Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub omit_leading_title: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<IndexEntryVariant>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<IndexReference>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexEntryVariant {
    pub language: String,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub omit_leading_title: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexReference {
    pub source: ReferenceSource,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_target: Option<String>,
    pub target_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fragment: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fragment_kind: Option<ReferenceFragmentKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub semantic_type: Option<String>,
    pub intent: ReferenceIntent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReferenceSource {
    Frontmatter,
    Body,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReferenceIntent {
    Reference,
    Link,
    Embed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReferenceFragmentKind {
    Heading,
    Block,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    pub schema_version: u16,
    pub operation: String,
    pub status: OperationStatus,
    pub summary: DiagnosticSummary,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone)]
pub struct Discovery {
    pub index: SummaryIndex,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone)]
pub(crate) struct DiscoveryRuntime {
    pub(crate) references_by_target: BTreeMap<String, Vec<ReferenceOccurrence>>,
    pub(crate) fragment_projections: BTreeMap<String, MarkdownFragmentProjection>,
    pub(crate) entry_sources: std::sync::Arc<BTreeMap<String, String>>,
    pub(crate) directory_sources: BTreeMap<String, DirectorySource>,
    pub(crate) directories: Vec<RouteDirectory>,
    pub(crate) content_candidates: std::sync::Arc<Vec<PathBuf>>,
    pub(crate) variant_references: BTreeMap<String, Vec<IndexReference>>,
    path_index: PathIndex,
}

impl DiscoveryRuntime {
    pub(crate) fn resolve_template_reference(
        &self,
        raw: &str,
        field: &SemanticReferenceField,
    ) -> Result<ResolveResult, String> {
        self.path_index.resolve_field(raw, field)
    }

    pub(crate) fn resolve_author_document(&self, target: &str, source_path: &str) -> ResolveResult {
        self.path_index.resolve_author_document(target, source_path)
    }

    pub(crate) fn contains_directory(&self, path: &str) -> bool {
        self.path_index.directory_paths.contains(path)
    }

    pub(crate) fn resolve_wikilink_mdx(&self, source_path: &str, target: &str) -> Option<String> {
        let target = split_reference_target(target, false)?;
        match self
            .path_index
            .resolve_from(&target.path, source_path, None)
        {
            ResolveResult::Resolved(path) if path.ends_with(".mdx") => Some(path),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct DirectorySource {
    pub(crate) source: String,
    pub(crate) document: FormaMarkdownDocument,
}

#[derive(Debug, Clone)]
struct CandidateEntry {
    path: String,
    space: String,
    taxonomies: BTreeMap<String, Vec<String>>,
    source: String,
    document: FormaMarkdownDocument,
    variants: Vec<CandidateVariant>,
}

#[derive(Debug, Clone)]
struct CandidateVariant {
    language: String,
    path: String,
    source: String,
    document: FormaMarkdownDocument,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LanguageSuffix {
    suffix: String,
    language: String,
}

#[derive(Debug, Clone)]
struct PathIndex {
    all_paths: BTreeSet<String>,
    author_paths: BTreeSet<String>,
    directory_paths: BTreeSet<String>,
    by_suffix: BTreeMap<String, Vec<String>>,
    by_basename: BTreeMap<String, Vec<String>>,
    by_space: BTreeMap<String, BTreeSet<String>>,
}

pub fn discover_workspace(root: impl AsRef<Path>) -> Result<Discovery, ConfigError> {
    let workspace = load_workspace(root.as_ref())?;
    Ok(discover_loaded_workspace(&workspace))
}

pub fn discover_loaded_workspace(workspace: &FormaWorkspace) -> Discovery {
    discover_loaded_workspace_with_runtime(workspace).0
}

pub(crate) fn discover_loaded_workspace_with_runtime(
    workspace: &FormaWorkspace,
) -> (Discovery, DiscoveryRuntime) {
    discover_impl(workspace, false)
}

fn discover_impl(workspace: &FormaWorkspace, checking: bool) -> (Discovery, DiscoveryRuntime) {
    let config = &workspace.config;
    let mut diagnostics = workspace.diagnostics.clone();

    let invalid_route_globs = diagnostics
        .iter()
        .filter_map(|diagnostic| {
            if diagnostic.code == "config.globInvalid"
                && let Some(DiagnosticLocation::Config { field }) = diagnostic.location.as_ref()
                && (field.starts_with("imports[")
                    || field.starts_with("include[")
                    || field.contains(".include["))
            {
                return diagnostic.actual.as_deref();
            }
            None
        })
        .collect::<BTreeSet<_>>();
    if !invalid_route_globs.is_empty() {
        diagnostics.push(crate::routes::route_preflight_incomplete(format!(
            "could not scan configured patterns: {}",
            invalid_route_globs
                .into_iter()
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }

    let content_candidates = workspace
        .model
        .scan_plan()
        .content_patterns()
        .route_files(&mut diagnostics);
    let directory_sources =
        discover_directory_sources(workspace, &content_candidates, &mut diagnostics);
    let mut entries = discover_entries(workspace, &content_candidates, &mut diagnostics);
    let mut fragment_projections = BTreeMap::new();
    for entry in &entries {
        fragment_projections.insert(
            entry.path.clone(),
            MarkdownFragmentProjection::from_document(&entry.document),
        );
        for variant in &entry.variants {
            fragment_projections.insert(
                variant.path.clone(),
                MarkdownFragmentProjection::from_document(&variant.document),
            );
        }
    }
    let path_index = PathIndex::from_entries(&entries, &directory_sources);
    let introductions = directory_introductions(&directory_sources, &path_index, &mut diagnostics);
    let mut index_entries = Vec::new();
    let mut variant_references = BTreeMap::new();
    let mut occurrences_by_source = BTreeMap::<String, Vec<ReferenceOccurrence>>::new();

    for entry in &mut entries {
        let mut refs = Vec::new();
        let mut occurrences = Vec::new();
        let space = workspace
            .model
            .content_group(&entry.space)
            .expect("indexed entries have a resolved content group");
        if let Ok(schema) = parse_space_schema(space) {
            let frontmatter_value = entry
                .document
                .frontmatter
                .value
                .as_ref()
                .unwrap_or(&Value::Null);
            diagnostics.extend(crate::schema::validate_entry_value(
                config,
                &schema,
                frontmatter_value,
                entry.path.clone(),
                checking,
            ));
            let ref_fields = collect_semantic_reference_fields(config, &workspace.model, &schema);
            let document_references =
                parsed_frontmatter_references(&entry.source, &entry.document, &ref_fields);
            refs.extend(resolve_frontmatter_refs(
                &entry.path,
                frontmatter_value,
                &ref_fields,
                &document_references,
                &path_index,
                &mut diagnostics,
                &mut occurrences,
            ));
        }
        refs.extend(resolve_body_refs(
            &entry.path,
            &entry.source,
            &entry.document,
            &path_index,
            &mut diagnostics,
            &mut occurrences,
        ));
        occurrences_by_source.insert(entry.path.clone(), occurrences);

        let frontmatter_value = entry.document.frontmatter.value.as_ref();
        let variants = entry
            .variants
            .iter()
            .map(|variant| {
                let mut variant_occurrences = Vec::new();
                let mut ignored_diagnostics = Vec::new();
                let frontmatter_value = variant.document.frontmatter.value.as_ref();
                let mut references = Vec::new();
                if let Ok(schema) = parse_space_schema(space) {
                    let ref_fields =
                        collect_semantic_reference_fields(config, &workspace.model, &schema);
                    let document_references = parsed_frontmatter_references(
                        &variant.source,
                        &variant.document,
                        &ref_fields,
                    );
                    references.extend(resolve_frontmatter_refs(
                        &variant.path,
                        frontmatter_value.unwrap_or(&Value::Null),
                        &ref_fields,
                        &document_references,
                        &path_index,
                        &mut ignored_diagnostics,
                        &mut variant_occurrences,
                    ));
                }
                references.extend(resolve_body_refs(
                    &variant.path,
                    &variant.source,
                    &variant.document,
                    &path_index,
                    &mut ignored_diagnostics,
                    &mut variant_occurrences,
                ));
                variant_references.insert(variant.path.clone(), references);
                occurrences_by_source.insert(variant.path.clone(), variant_occurrences);
                let (title, omit_leading_title) =
                    resolved_entry_title(frontmatter_value, space, &variant.document);
                IndexEntryVariant {
                    language: variant.language.clone(),
                    path: variant.path.clone(),
                    kind: scalar_field(frontmatter_value, "kind"),
                    title,
                    omit_leading_title,
                    summary: summary_for_entry(frontmatter_value, space),
                }
            })
            .collect();
        let (title, omit_leading_title) =
            resolved_entry_title(frontmatter_value, space, &entry.document);
        index_entries.push(IndexEntry {
            path: entry.path.clone(),
            space: entry.space.clone(),
            taxonomies: entry.taxonomies.clone(),
            kind: scalar_field(frontmatter_value, "kind"),
            title,
            omit_leading_title,
            summary: summary_for_entry(frontmatter_value, space),
            variants,
            refs,
        });
    }

    let mut spaces = workspace
        .model
        .content_groups()
        .iter()
        .map(|(id, space)| IndexSpace {
            id: id.as_str().to_string(),
            title: space.title.clone(),
            display: space.display.clone(),
            include: space.include.clone(),
            include_patterns: space.include_patterns.clone(),
            entry_count: path_index
                .by_space
                .get(id.as_str())
                .map(BTreeSet::len)
                .unwrap_or(0),
        })
        .collect::<Vec<_>>();
    spaces.sort_by(|left, right| space_sort_key(left).cmp(&space_sort_key(right)));

    let mut views = discover_views(
        workspace,
        checking,
        &path_index,
        &mut occurrences_by_source,
        &mut fragment_projections,
        &mut diagnostics,
    );
    views.sort_by(|left, right| view_sort_key(left).cmp(&view_sort_key(right)));
    diagnostics.extend(resource_description_diagnostics(workspace));
    let resolved_titles = index_entries
        .iter()
        .filter_map(|entry| entry.title.clone().map(|title| (entry.path.clone(), title)))
        .collect::<BTreeMap<_, _>>();
    for entry in &mut index_entries {
        for reference in &mut entry.refs {
            reference.resolved_title = resolved_titles.get(&reference.target_path).cloned();
        }
    }
    index_entries.sort_by(|left, right| left.path.cmp(&right.path));
    let unreadable_sources = diagnostics
        .iter()
        .filter(|diagnostic| {
            matches!(
                diagnostic.code.as_str(),
                "file.readFailed" | "view.readFailed"
            )
        })
        .filter_map(|diagnostic| diagnostic.path.as_deref())
        .collect::<BTreeSet<_>>();
    if !unreadable_sources.is_empty() {
        diagnostics.push(crate::routes::route_preflight_incomplete(format!(
            "could not read: {}",
            unreadable_sources
                .into_iter()
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    let directories = route_directories(&index_entries, introductions);
    diagnostics.extend(crate::routes::route_diagnostics(
        &index_entries,
        &views,
        &directories,
        &config.taxonomies,
        &config.terms,
    ));
    let references_by_target = reference_occurrence_index(occurrences_by_source);

    (
        Discovery {
            index: SummaryIndex {
                schema_version: 1,
                workspace: IndexWorkspace {
                    name: config.workspace.name.clone(),
                    canonical_language: config.workspace.canonical_language.clone(),
                    supported_languages: config.workspace.supported_languages.clone(),
                },
                spaces,
                views,
                entries: index_entries,
            },
            diagnostics,
        },
        DiscoveryRuntime {
            references_by_target,
            fragment_projections,
            entry_sources: std::sync::Arc::new(
                entries
                    .into_iter()
                    .flat_map(|entry| {
                        std::iter::once((entry.path, entry.source)).chain(
                            entry
                                .variants
                                .into_iter()
                                .map(|variant| (variant.path, variant.source)),
                        )
                    })
                    .collect(),
            ),
            directory_sources,
            directories,
            content_candidates: std::sync::Arc::new(content_candidates),
            variant_references,
            path_index,
        },
    )
}

fn reference_occurrence_index(
    occurrences_by_source: BTreeMap<String, Vec<ReferenceOccurrence>>,
) -> BTreeMap<String, Vec<ReferenceOccurrence>> {
    let mut result = BTreeMap::<String, Vec<ReferenceOccurrence>>::new();
    for occurrences in occurrences_by_source.into_values() {
        for occurrence in occurrences {
            result
                .entry(occurrence.target_path.clone())
                .or_default()
                .push(occurrence);
        }
    }
    for occurrences in result.values_mut() {
        occurrences.sort_by(|left, right| {
            (
                left.source_path.as_str(),
                left.span.start_byte,
                left.span.end_byte,
                left.fragment.as_deref(),
            )
                .cmp(&(
                    right.source_path.as_str(),
                    right.span.start_byte,
                    right.span.end_byte,
                    right.fragment.as_deref(),
                ))
        });
        occurrences.dedup();
    }
    result
}

pub fn check_workspace(root: impl AsRef<Path>) -> CheckResult {
    let root = root.as_ref();
    let mut diagnostics = match crate::config::load_workspace_for_check(root) {
        Ok(workspace) => {
            let (discovery, runtime) = discover_impl(&workspace, true);
            let mut diagnostics = discovery.diagnostics;
            diagnostics.extend(crate::schema::check_create_templates(&workspace, &runtime));
            diagnostics.extend(workspace_skill_diagnostics(
                &workspace.root,
                &workspace.config,
            ));
            diagnostics
        }
        Err(error) => vec![
            config_error_diagnostic(error),
            crate::routes::route_preflight_incomplete(
                "could not load effective workspace configuration",
            ),
        ],
    };
    diagnostics.sort_by_key(diagnostic_sort_key);
    check_result("check", diagnostics)
}

#[cfg(test)]
fn read_model_json(index: &SummaryIndex) -> String {
    let mut output = serde_json::to_string_pretty(index).expect("read model should serialize");
    output.push('\n');
    output
}

fn check_result(operation: &str, diagnostics: Vec<Diagnostic>) -> CheckResult {
    let summary = DiagnosticSummary::from_diagnostics(&diagnostics);
    CheckResult {
        schema_version: 1,
        operation: operation.to_string(),
        status: summary.status(),
        summary,
        diagnostics,
    }
}

fn discover_directory_sources(
    workspace: &FormaWorkspace,
    content_candidates: &[PathBuf],
    diagnostics: &mut Vec<Diagnostic>,
) -> BTreeMap<String, DirectorySource> {
    let mut sources = BTreeMap::new();
    for file in content_candidates.iter().filter(|file| {
        file.file_name()
            .is_some_and(|name| name == DIRECTORY_INDEX_NAME)
    }) {
        let Some(path) =
            workspace_relative_path(&workspace.root, file).filter(|path| path.contains('/'))
        else {
            continue;
        };
        if let Some(diagnostic) = crate::routes::reserved_content_diagnostic(&path) {
            diagnostics.push(diagnostic);
            continue;
        }
        let source = match fs::read_to_string(file) {
            Ok(source) => source,
            Err(error) => {
                diagnostics.push(
                    Diagnostic::error(
                        "file.readFailed",
                        "Directory introduction could not be read.",
                    )
                    .with_path(path)
                    .with_actual(error.to_string()),
                );
                continue;
            }
        };
        let document = FormaMarkdownDocument::parse(&source);
        diagnostics.extend(
            document
                .diagnostics
                .iter()
                .cloned()
                .map(|diagnostic| diagnostic.with_path(&path)),
        );
        sources.insert(path, DirectorySource { source, document });
    }
    sources
}

fn directory_introductions(
    sources: &BTreeMap<String, DirectorySource>,
    path_index: &PathIndex,
    diagnostics: &mut Vec<Diagnostic>,
) -> BTreeMap<String, DirectoryIntroduction> {
    let mut introductions = BTreeMap::new();
    for (path, DirectorySource { source, document }) in sources {
        if let Some(mount) = directory_content_mounts(&document.body).nth(1) {
            let body_offset = source.len().saturating_sub(document.body.len());
            diagnostics.push(
                Diagnostic::error(
                    "directory.mountMultiple",
                    "Directory introductions allow only one content placeholder.",
                )
                .with_path(path)
                .with_location(body_diagnostic_location(source_span(
                    source,
                    body_offset + mount.start,
                    body_offset + mount.end,
                )))
                .with_expected("one standalone <!-- forma:content --> comment"),
            );
        }
        // Check authored links without making the introduction a graph node or backlink source.
        let _ = resolve_body_refs(
            path,
            source,
            document,
            path_index,
            diagnostics,
            &mut Vec::new(),
        );
        let value = document.frontmatter.value.as_ref();
        let (title, omit_leading_title) =
            resolve_markdown_title(scalar_field(value, "title"), document);
        let mut introduction = DirectoryIntroduction {
            source_path: path.clone(),
            title,
            summary: scalar_field(value, "summary"),
            omit_leading_title,
            headings: crate::render::render_all_headings(document, omit_leading_title),
            markdown_before: String::new(),
            markdown_after: None,
        };
        introduction.set_markdown(&document.body);
        introductions.insert(path.clone(), introduction);
    }
    introductions
}

fn discover_entries(
    workspace: &FormaWorkspace,
    content_candidates: &[PathBuf],
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<CandidateEntry> {
    let root = &workspace.root;
    let config = &workspace.config;
    let mut unrepresentable = BTreeSet::new();
    let markdown_files = content_candidates
        .iter()
        .filter(|path| crate::scan::is_markdown_file(path))
        .filter_map(|path| {
            let relative = path.strip_prefix(root).unwrap_or(path);
            if relative.to_str().is_some()
                && let Some(canonical) = workspace_relative_path(root, path)
            {
                return Some((path, canonical));
            } else if let Some(relative) = relative.to_str()
                && let Some(diagnostic) = crate::routes::reserved_content_diagnostic(
                    &relative.replace(std::path::MAIN_SEPARATOR, "/"),
                )
            {
                // A literal top-level "~" is excluded by the persisted path parser.
                // It can still appear when a valid broad content pattern matches it.
                diagnostics.push(diagnostic);
            } else {
                unrepresentable.insert(relative.to_string_lossy().into_owned());
            }
            None
        })
        .collect::<Vec<_>>();
    if !unrepresentable.is_empty() {
        diagnostics.push(crate::routes::route_preflight_incomplete(format!(
            "could not establish precise source paths for {}",
            unrepresentable.into_iter().collect::<Vec<_>>().join(", ")
        )));
    }
    let markdown_paths = markdown_files
        .iter()
        .filter(|(_, path)| !is_reserved_document_source(path))
        .map(|(_, path)| path.clone())
        .collect::<BTreeSet<_>>();
    let config_source_paths = workspace
        .config_sources
        .iter()
        .map(|source| source.path.clone())
        .collect::<BTreeSet<_>>();
    let supported_language_suffixes = supported_language_suffixes(config);
    let matchers = build_space_matchers(workspace.model.scan_plan());
    let taxonomy_matchers = build_taxonomy_matchers(workspace.model.scan_plan());
    let mut entries = Vec::new();
    let mut variants_by_canonical = BTreeMap::<String, Vec<CandidateVariant>>::new();

    for (path, relative) in markdown_files {
        if is_reserved_document_source(&relative) || config_source_paths.contains(&relative) {
            continue;
        }
        let matched = matchers
            .iter()
            .filter(|(_, matcher)| matcher.is_match(relative.as_str()))
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        let taxonomies = taxonomy_memberships(&relative, config, &taxonomy_matchers, diagnostics);
        if matched.is_empty() {
            continue;
        }
        if matched.len() > 1 {
            if !diagnostics.iter().any(|diagnostic| {
                diagnostic.code == "taxonomy.membership.ambiguous"
                    && diagnostic.path.as_deref() == Some(relative.as_str())
            }) {
                diagnostics.push(
                    Diagnostic::error(
                        "page.schemaMembership.ambiguous",
                        "Page matches multiple schema-bearing terms and cannot be indexed.",
                    )
                    .with_path(relative.clone())
                    .with_actual(matched.join(", "))
                    .with_expected("one schema-bearing term".to_string()),
                );
            }
            continue;
        }
        if let Some((language, canonical_path)) =
            language_variant_canonical_path(&relative, &supported_language_suffixes)
        {
            if !markdown_paths.contains(&canonical_path) {
                diagnostics.push(
                    Diagnostic::warning(
                        "languageVariant.canonicalMissing",
                        "Language variant does not have a canonical page.",
                    )
                    .with_path(relative)
                    .with_actual(language)
                    .with_expected(canonical_path),
                );
                continue;
            }
            match fs::read_to_string(path) {
                Ok(source) => {
                    let document = FormaMarkdownDocument::parse(&source);
                    diagnostics.extend(
                        document
                            .diagnostics
                            .iter()
                            .cloned()
                            .map(|diagnostic| diagnostic.with_path(relative.clone())),
                    );
                    variants_by_canonical
                        .entry(canonical_path)
                        .or_default()
                        .push(CandidateVariant {
                            language,
                            path: relative,
                            source,
                            document,
                        });
                }
                Err(error) => diagnostics.push(
                    Diagnostic::error("file.readFailed", "Workspace file could not be read.")
                        .with_path(relative)
                        .with_actual(error.to_string()),
                ),
            }
            continue;
        }

        match fs::read_to_string(path) {
            Ok(source) => {
                let document = FormaMarkdownDocument::parse(&source);
                diagnostics.extend(
                    document
                        .diagnostics
                        .iter()
                        .cloned()
                        .map(|diagnostic| diagnostic.with_path(relative.clone())),
                );
                entries.push(CandidateEntry {
                    path: relative,
                    space: matched[0].clone(),
                    taxonomies,
                    source,
                    document,
                    variants: Vec::new(),
                });
            }
            Err(error) => diagnostics.push(
                Diagnostic::error("file.readFailed", "Workspace file could not be read.")
                    .with_path(relative)
                    .with_actual(error.to_string()),
            ),
        }
    }

    for entry in &mut entries {
        if let Some(mut variants) = variants_by_canonical.remove(&entry.path) {
            variants.sort_by(|left, right| {
                (left.language.as_str(), left.path.as_str())
                    .cmp(&(right.language.as_str(), right.path.as_str()))
            });
            entry.variants = variants;
        }
    }
    entries.sort_by(|left, right| left.path.cmp(&right.path));
    entries
}

fn build_taxonomy_matchers(
    scan_plan: &crate::scan::WorkspaceScanPlan,
) -> BTreeMap<String, Vec<(String, &crate::scan::WorkspacePatternSet)>> {
    scan_plan
        .taxonomy_term_patterns()
        .iter()
        .map(|(taxonomy_id, terms)| {
            let matchers = terms
                .iter()
                .filter(|(_, patterns)| !patterns.patterns().is_empty())
                .map(|(term_id, patterns)| (term_id.clone(), patterns))
                .collect();
            (taxonomy_id.clone(), matchers)
        })
        .collect()
}

fn taxonomy_memberships(
    path: &str,
    config: &WorkspaceConfig,
    matchers: &BTreeMap<String, Vec<(String, &crate::scan::WorkspacePatternSet)>>,
    diagnostics: &mut Vec<Diagnostic>,
) -> BTreeMap<String, Vec<String>> {
    let mut memberships = BTreeMap::new();
    for (taxonomy_id, term_matchers) in matchers {
        let matched = term_matchers
            .iter()
            .filter(|(_, matcher)| matcher.is_match(path))
            .map(|(term_id, _)| term_id.clone())
            .collect::<Vec<_>>();
        if matched.is_empty() {
            continue;
        }
        if taxonomy_mode(config, taxonomy_id) == "primary" && matched.len() > 1 {
            diagnostics.push(
                Diagnostic::error(
                    "taxonomy.membership.ambiguous",
                    "Page matches multiple terms in a primary taxonomy.",
                )
                .with_path(path)
                .with_actual(matched.join(", "))
                .with_expected(format!("one term in taxonomy `{taxonomy_id}`")),
            );
        }
        memberships.insert(taxonomy_id.clone(), matched);
    }
    memberships
}

fn taxonomy_mode<'a>(config: &'a WorkspaceConfig, taxonomy_id: &str) -> &'a str {
    config
        .taxonomies
        .get(taxonomy_id)
        .and_then(|value| value.get("mode"))
        .and_then(Value::as_str)
        .unwrap_or("multiple")
}

pub(crate) fn resolve_space_entry_path(
    entries: &[IndexEntry],
    space: &str,
    entry: &str,
) -> Result<String, crate::operations::OperationError> {
    let entry = entry.strip_suffix(".md").unwrap_or(entry);
    let matches = entries
        .iter()
        .filter(|candidate| {
            candidate.space == space
                && candidate
                    .path
                    .rsplit('/')
                    .next()
                    .and_then(|name| name.strip_suffix(".md"))
                    == Some(entry)
        })
        .map(|entry| entry.path.clone())
        .collect::<Vec<_>>();
    match matches.len() {
        0 => Err(crate::operations::OperationError::EntryNotFound),
        1 => Ok(matches[0].clone()),
        _ => Err(crate::operations::OperationError::EntryAmbiguous),
    }
}

fn supported_language_suffixes(config: &WorkspaceConfig) -> Vec<LanguageSuffix> {
    let mut suffixes = config
        .workspace
        .supported_languages
        .iter()
        .chain(std::iter::once(&config.workspace.canonical_language))
        .filter_map(|language| {
            let suffix = language.to_ascii_lowercase();
            (!suffix.trim().is_empty()).then(|| (suffix, language.clone()))
        })
        .collect::<BTreeMap<_, _>>()
        .into_iter()
        .map(|(suffix, language)| LanguageSuffix { suffix, language })
        .collect::<Vec<_>>();
    suffixes.sort_by_key(|language| std::cmp::Reverse(language.suffix.len()));
    suffixes
}

pub(crate) fn is_language_variant_path(config: &WorkspaceConfig, path: &str) -> bool {
    language_variant_canonical_path(path, &supported_language_suffixes(config)).is_some()
}

fn language_variant_canonical_path(
    path: &str,
    language_suffixes: &[LanguageSuffix],
) -> Option<(String, String)> {
    let stem = path.strip_suffix(".md")?;
    let (directory, filename_stem) = stem.rsplit_once('/').unwrap_or(("", stem));
    for language in language_suffixes {
        let suffix = format!(".{}", language.suffix);
        let Some(canonical_stem) = filename_stem.strip_suffix(&suffix) else {
            continue;
        };
        if canonical_stem.is_empty() {
            continue;
        }
        let canonical_path = if directory.is_empty() {
            format!("{canonical_stem}.md")
        } else {
            format!("{directory}/{canonical_stem}.md")
        };
        return Some((language.language.clone(), canonical_path));
    }
    None
}

fn build_space_matchers(
    scan_plan: &crate::scan::WorkspaceScanPlan,
) -> Vec<(String, &crate::scan::WorkspacePatternSet)> {
    scan_plan
        .space_patterns()
        .iter()
        .filter(|(_, patterns)| !patterns.patterns().is_empty())
        .map(|(space_id, patterns)| (space_id.clone(), patterns))
        .collect()
}

fn discover_views(
    workspace: &FormaWorkspace,
    checking: bool,
    path_index: &PathIndex,
    occurrences_by_source: &mut BTreeMap<String, Vec<ReferenceOccurrence>>,
    fragment_projections: &mut BTreeMap<String, MarkdownFragmentProjection>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<IndexView> {
    let mut views = Vec::new();

    let model = &workspace.model;
    for relative in workspace
        .config_sources
        .iter()
        .filter(|source| source.path.ends_with(".md") || source.path.ends_with(".mdx"))
        .map(|source| source.path.clone())
    {
        let Some(source_text) = workspace.config_text.get(&relative) else {
            diagnostics.push(
                Diagnostic::error("view.readFailed", "View file could not be read.")
                    .with_path(relative),
            );
            continue;
        };
        let document = FormaMarkdownDocument::parse(&source_text);
        fragment_projections.insert(
            relative.clone(),
            MarkdownFragmentProjection::from_document(&document),
        );
        diagnostics.extend(
            document
                .diagnostics
                .iter()
                .cloned()
                .map(|diagnostic| diagnostic.with_path(relative.clone())),
        );
        let Some(value) = document.frontmatter.value.as_ref() else {
            continue;
        };
        if required_string(value, "kind").as_deref() != Some("view") {
            continue;
        }
        crate::render::validate_table_column_presentation_value(value, &relative, diagnostics);
        let surface = required_string(value, "surface").unwrap_or_else(|| "page".to_string());
        let mode = required_string(value, "view.mode").or_else(|| required_string(value, "mode"));
        let mut space =
            required_string(value, "view.space").or_else(|| required_string(value, "space"));
        let view_source = parse_view_source(value);
        if space.is_none() {
            space = view_source
                .as_ref()
                .and_then(|source| source_taxonomy_space(source, model));
        }
        let title =
            optional_string(value, "view.title").or_else(|| optional_string(value, "title"));
        let display = DisplayOptions {
            order: optional_i64(value, "view.display.order")
                .or_else(|| optional_i64(value, "display.order")),
            ..DisplayOptions::default()
        };
        let valid_space = space
            .as_ref()
            .is_none_or(|space| model.content_group(space).is_some());
        let valid_source = view_source
            .as_ref()
            .is_none_or(|source| source.source_type == "pages");
        if mode.is_none() || !valid_space || !valid_source {
            diagnostics.push(
                Diagnostic::error("view.invalid", "View definition is invalid.")
                    .with_path(relative.clone()),
            );
            continue;
        }
        if checking {
            crate::render::check_view(workspace, &relative, source_text, &document, diagnostics);
        }
        let mut ignored_diagnostics = Vec::new();
        let mut occurrences = Vec::new();
        let _ = resolve_body_refs(
            &relative,
            &source_text,
            &document,
            path_index,
            &mut ignored_diagnostics,
            &mut occurrences,
        );
        occurrences_by_source.insert(relative.clone(), occurrences);
        views.push(IndexView {
            id: view_id(&relative),
            path: relative,
            surface,
            mode: mode.unwrap(),
            space,
            source: view_source,
            title,
            display,
        });
    }

    views
}

fn space_sort_key(space: &IndexSpace) -> (bool, i64, &str, &str) {
    (
        space.display.order.is_none(),
        space.display.order.unwrap_or(0),
        space.title.as_str(),
        space.id.as_str(),
    )
}

fn view_sort_key(view: &IndexView) -> (bool, i64, &str, &str, &str) {
    (
        view.display.order.is_none(),
        view.display.order.unwrap_or(0),
        view.title.as_deref().unwrap_or(view.id.as_str()),
        view.id.as_str(),
        view.path.as_str(),
    )
}

fn resource_description_diagnostics(workspace: &FormaWorkspace) -> Vec<Diagnostic> {
    let root = &workspace.root;
    let mut diagnostics = Vec::new();
    for path in workspace
        .model
        .scan_plan()
        .content_patterns()
        .matching_files_with_extensions(&["md", "mdx"])
        .unwrap_or_default()
    {
        let Some(description_path) = workspace_relative_path(root, &path) else {
            continue;
        };
        let Some(target_path) = resource_description_target(&description_path) else {
            continue;
        };
        if !root.join(&target_path).is_file() {
            diagnostics.push(
                Diagnostic::error(
                    "resource.description.missingTarget",
                    "Resource description target is missing.",
                )
                .with_path(description_path)
                .with_location(DiagnosticLocation::File)
                .with_expected(target_path),
            );
        }
    }
    diagnostics
}

fn resource_description_target(path: &str) -> Option<String> {
    let target = path.strip_suffix(".md")?;
    media_type_for_resource_target(target)?;
    Some(target.to_string())
}

fn media_type_for_resource_target(path: &str) -> Option<&'static str> {
    let media_type = crate::operations::media_type_for_workspace_path(path)?;
    (media_type != "text/markdown").then_some(media_type)
}

fn resolve_frontmatter_refs(
    source_path: &str,
    frontmatter: &Value,
    fields: &[SemanticReferenceField],
    document_references: &[DocumentReference],
    path_index: &PathIndex,
    diagnostics: &mut Vec<Diagnostic>,
    occurrences: &mut Vec<ReferenceOccurrence>,
) -> Vec<IndexReference> {
    let mut refs = Vec::new();
    for field in fields {
        let Some(value) = value_at_path(frontmatter, &field.field) else {
            continue;
        };
        if field.many {
            if let Some(sequence) = value.as_sequence() {
                for (index, item) in sequence.iter().enumerate() {
                    resolve_frontmatter_ref_value(
                        source_path,
                        item,
                        field,
                        Some(index),
                        document_references,
                        path_index,
                        diagnostics,
                        &mut refs,
                        occurrences,
                    );
                }
            }
        } else {
            resolve_frontmatter_ref_value(
                source_path,
                value,
                field,
                None,
                document_references,
                path_index,
                diagnostics,
                &mut refs,
                occurrences,
            );
        }
    }
    refs
}

fn resolve_frontmatter_ref_value(
    source_path: &str,
    value: &Value,
    field: &SemanticReferenceField,
    index: Option<usize>,
    document_references: &[DocumentReference],
    path_index: &PathIndex,
    diagnostics: &mut Vec<Diagnostic>,
    refs: &mut Vec<IndexReference>,
    occurrences: &mut Vec<ReferenceOccurrence>,
) {
    let Some(raw_target) = value.as_str() else {
        return;
    };
    let resolution = match path_index.resolve_field(raw_target, field) {
        Ok(result) => result,
        Err(message) => {
            diagnostics.push(
                Diagnostic::error(
                    "entryRef.transformFailed",
                    "Reference input transform failed.",
                )
                .with_path(source_path)
                .with_location(DiagnosticLocation::Frontmatter {
                    field: field.field.clone(),
                    index,
                })
                .with_actual(message),
            );
            return;
        }
    };
    match resolution {
        ResolveResult::Resolved(target_path) => {
            let span = document_references
                .iter()
                .find(|reference| {
                    reference.field.as_deref() == Some(field.field.as_str())
                        && reference.index == index
                        && reference.raw_target == raw_target
                })
                .and_then(|reference| reference.target_span.or(Some(reference.syntax_span)));
            refs.push(IndexReference {
                source: ReferenceSource::Frontmatter,
                field: Some(field.field.clone()),
                raw_target: Some(raw_target.to_string()),
                target_path: target_path.clone(),
                fragment: None,
                fragment_kind: None,
                target_title: None,
                resolved_title: None,
                semantic_type: field.semantic_type.clone(),
                intent: ReferenceIntent::Reference,
            });
            if let Some(span) = span {
                occurrences.push(ReferenceOccurrence {
                    source_path: source_path.to_string(),
                    target_path,
                    fragment: None,
                    syntax: DocumentReferenceSyntax::Frontmatter,
                    intent: ReferenceIntent::Reference,
                    field: Some(field.field.clone()),
                    span,
                    resolution: ReferenceOccurrenceResolution::Resolved,
                });
            }
        }
        ResolveResult::Unresolved => diagnostics.push(
            Diagnostic::error("entryRef.unresolved", "Reference cannot be resolved.")
                .with_path(source_path)
                .with_location(DiagnosticLocation::Frontmatter {
                    field: field.field.clone(),
                    index,
                })
                .with_actual(raw_target.to_string())
                .with_expected(
                    field
                        .semantic_type
                        .as_ref()
                        .map_or_else(|| "entry".to_string(), |target| format!("{target} entry")),
                ),
        ),
        ResolveResult::Ambiguous => diagnostics.push(
            Diagnostic::error(
                "entryRef.ambiguous",
                "Reference resolves to multiple entries.",
            )
            .with_path(source_path)
            .with_location(DiagnosticLocation::Frontmatter {
                field: field.field.clone(),
                index,
            })
            .with_actual(raw_target.to_string()),
        ),
    }
}

fn resolve_body_refs(
    source_path: &str,
    source: &str,
    document: &FormaMarkdownDocument,
    path_index: &PathIndex,
    diagnostics: &mut Vec<Diagnostic>,
    occurrences: &mut Vec<ReferenceOccurrence>,
) -> Vec<IndexReference> {
    let mut refs = Vec::new();
    let body_offset = source.len().saturating_sub(document.body.len());
    let is_directory_intro = source_path.rsplit('/').next() == Some(DIRECTORY_INDEX_NAME);
    for reference in &document.references {
        if matches!(reference.intent, FormaReferenceIntent::View) {
            continue;
        }
        let intent = match reference.intent {
            FormaReferenceIntent::Link => ReferenceIntent::Link,
            FormaReferenceIntent::Embed => ReferenceIntent::Embed,
            FormaReferenceIntent::View => continue,
        };
        if is_external_target(&reference.target) {
            refs.push(IndexReference {
                source: ReferenceSource::Body,
                field: None,
                raw_target: Some(reference.target.clone()),
                target_path: reference.target.clone(),
                fragment: None,
                fragment_kind: None,
                target_title: non_empty_string(reference.label.clone()),
                resolved_title: None,
                semantic_type: None,
                intent,
            });
            continue;
        }
        let reference_location = || {
            body_diagnostic_location(reference.span.and_then(|span| {
                source_span(
                    source,
                    body_offset + span.start_byte,
                    body_offset + span.end_byte,
                )
            }))
        };
        let unresolved = || {
            Diagnostic::error("entryRef.unresolved", "Reference cannot be resolved.")
                .with_path(source_path)
                .with_location(reference_location())
                .with_actual(reference.target.clone())
        };
        let markdown_uri = matches!(
            reference.syntax,
            FormaReferenceSyntax::MarkdownLink | FormaReferenceSyntax::MarkdownImage
        );
        let Some(target) = split_reference_target(&reference.target, markdown_uri) else {
            diagnostics.push(unresolved());
            continue;
        };
        if is_directory_intro && target.path.is_empty() {
            continue;
        }
        let is_directory_link = reference.syntax == FormaReferenceSyntax::MarkdownLink
            && !target.path.is_empty()
            && crate::operations::normalized_relative_target(source_path, &target.path)
                .is_some_and(|path| path_index.directory_paths.contains(&path));
        if is_directory_link && target.path.ends_with('/') {
            continue;
        }
        let resolved = if is_non_markdown_resource_target(&target.path) {
            if !matches!(
                reference.syntax,
                FormaReferenceSyntax::Wikilink | FormaReferenceSyntax::ObsidianEmbed
            ) {
                continue;
            }
            // A dotted wiki name may still refer to a configured MDX entry.
            match path_index.resolve_from(&target.path, source_path, None) {
                ResolveResult::Resolved(path) if path.ends_with(".mdx") => {
                    ResolveResult::Resolved(path)
                }
                _ => continue,
            }
        } else if reference.syntax == FormaReferenceSyntax::MarkdownLink {
            path_index.resolve_author_document(&target.path, source_path)
        } else if markdown_uri
            && !target.path.is_empty()
            && let Some(relative) =
                crate::operations::normalized_relative_target(source_path, &target.path)
            && let Some(candidate) = candidate_paths(&relative)
                .into_iter()
                .find(|candidate| path_index.path_allowed(candidate, None))
        {
            ResolveResult::Resolved(candidate)
        } else {
            path_index.resolve_from(&target.path, source_path, None)
        };
        match resolved {
            ResolveResult::Resolved(target_path) => {
                refs.push(IndexReference {
                    source: ReferenceSource::Body,
                    field: None,
                    raw_target: Some(reference.target.clone()),
                    target_path: target_path.clone(),
                    fragment: target.fragment.clone(),
                    fragment_kind: target.fragment_kind,
                    target_title: non_empty_string(reference.label.clone()),
                    resolved_title: None,
                    semantic_type: None,
                    intent,
                });
                if let (Some(syntax), Some(span)) = (
                    document_reference_syntax(reference.syntax),
                    body_reference_span(source, document, reference),
                ) && matches!(
                    syntax,
                    DocumentReferenceSyntax::Wikilink | DocumentReferenceSyntax::ObsidianEmbed
                ) {
                    occurrences.push(ReferenceOccurrence {
                        source_path: source_path.to_string(),
                        target_path,
                        fragment: target.fragment,
                        syntax,
                        intent,
                        field: None,
                        span,
                        resolution: ReferenceOccurrenceResolution::Resolved,
                    });
                }
            }
            ResolveResult::Unresolved if is_directory_link => (),
            ResolveResult::Unresolved => diagnostics.push(unresolved()),
            ResolveResult::Ambiguous => diagnostics.push(
                Diagnostic::error(
                    "entryRef.ambiguous",
                    "Reference resolves to multiple entries.",
                )
                .with_path(source_path)
                .with_location(reference_location())
                .with_actual(reference.target.clone()),
            ),
        }
    }
    refs
}

fn body_diagnostic_location(span: Option<SourceSpan>) -> DiagnosticLocation {
    DiagnosticLocation::Body {
        line: span.map(|span| span.start_line),
        column: span.map(|span| span.start_column),
    }
}

fn document_reference_syntax(syntax: FormaReferenceSyntax) -> Option<DocumentReferenceSyntax> {
    Some(match syntax {
        FormaReferenceSyntax::MarkdownLink => DocumentReferenceSyntax::MarkdownLink,
        FormaReferenceSyntax::MarkdownImage => DocumentReferenceSyntax::MarkdownImage,
        FormaReferenceSyntax::Wikilink => DocumentReferenceSyntax::Wikilink,
        FormaReferenceSyntax::ObsidianEmbed => DocumentReferenceSyntax::ObsidianEmbed,
        FormaReferenceSyntax::FormaCommentDirective => return None,
    })
}

fn body_reference_span(
    source: &str,
    document: &FormaMarkdownDocument,
    reference: &crate::markdown::FormaReference,
) -> Option<SourceSpan> {
    let span = reference.target_span.or(reference.syntax_span)?;
    let body_offset = source.len().saturating_sub(document.body.len());
    source_span(
        source,
        body_offset + span.start_byte,
        body_offset + span.end_byte,
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SplitReferenceTarget {
    path: String,
    fragment: Option<String>,
    fragment_kind: Option<ReferenceFragmentKind>,
}

fn split_reference_target(raw_target: &str, markdown_uri: bool) -> Option<SplitReferenceTarget> {
    let trimmed = raw_target.trim();
    let (raw_path, raw_fragment) = trimmed.split_once('#').unwrap_or((trimmed, ""));
    let raw_path = if markdown_uri {
        raw_path.split_once('?').map_or(raw_path, |(path, _)| path)
    } else {
        raw_path
    };
    let path = if markdown_uri {
        crate::routes::decode_markdown_uri_path(raw_path)?
    } else {
        raw_path.to_string()
    };
    let (fragment, fragment_kind) = reference_fragment(raw_fragment);

    Some(SplitReferenceTarget {
        path,
        fragment,
        fragment_kind,
    })
}

fn reference_fragment(raw_fragment: &str) -> (Option<String>, Option<ReferenceFragmentKind>) {
    let fragment = raw_fragment.trim();
    if fragment.is_empty() {
        return (None, None);
    }
    if let Some(block) = fragment.strip_prefix('^') {
        let block = block.trim();
        if block.is_empty() {
            (None, None)
        } else {
            (Some(block.to_string()), Some(ReferenceFragmentKind::Block))
        }
    } else {
        (
            Some(fragment.to_string()),
            Some(ReferenceFragmentKind::Heading),
        )
    }
}

pub(crate) enum ResolveResult {
    Resolved(String),
    Unresolved,
    Ambiguous,
}

impl PathIndex {
    fn from_entries(
        entries: &[CandidateEntry],
        directory_sources: &BTreeMap<String, DirectorySource>,
    ) -> Self {
        let mut all_paths = BTreeSet::new();
        let mut author_paths = BTreeSet::new();
        let mut by_suffix: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut by_basename: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut by_space: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

        for entry in entries {
            all_paths.insert(entry.path.clone());
            for path in std::iter::once(&entry.path)
                .chain(entry.variants.iter().map(|variant| &variant.path))
            {
                author_paths.insert(path.clone());
                if let Some((_, suffix)) = path.split_once('/') {
                    by_suffix
                        .entry(suffix.to_string())
                        .or_default()
                        .push(path.clone());
                }
                by_basename
                    .entry(basename_id(path))
                    .or_default()
                    .push(path.clone());
            }
            by_space
                .entry(entry.space.clone())
                .or_default()
                .insert(entry.path.clone());
        }

        let mut directory_paths = BTreeSet::new();
        for mut path in author_paths
            .iter()
            .map(String::as_str)
            .chain(directory_sources.keys().map(String::as_str))
        {
            while let Some((parent, _)) = path.rsplit_once('/') {
                if !directory_paths.insert(parent.to_string()) {
                    break;
                }
                path = parent;
            }
        }
        Self {
            all_paths,
            author_paths,
            directory_paths,
            by_suffix,
            by_basename,
            by_space,
        }
    }

    fn resolve_field(
        &self,
        raw: &str,
        field: &SemanticReferenceField,
    ) -> Result<ResolveResult, String> {
        let target = raw.trim();
        if !is_explicit_path_reference(target)
            && let Some(transform) = field.transform.as_deref()
        {
            return Ok(self.resolve(
                &apply_reference_transform(transform, target)?,
                field.space.as_deref(),
            ));
        }
        Ok(self.resolve(target, field.space.as_deref()))
    }

    fn resolve(&self, raw_target: &str, space: Option<&str>) -> ResolveResult {
        self.resolve_candidates(candidate_paths(raw_target), space)
    }

    fn resolve_from(&self, target: &str, source_path: &str, space: Option<&str>) -> ResolveResult {
        // Body references have already been parsed; decoded filename characters
        // must not be interpreted as wiki markup a second time.
        if target.is_empty() {
            return self
                .path_allowed(source_path, space)
                .then(|| ResolveResult::Resolved(source_path.to_string()))
                .unwrap_or(ResolveResult::Unresolved);
        }
        if target.starts_with('/') {
            return crate::operations::normalized_relative_target(source_path, target)
                .into_iter()
                .flat_map(|path| candidate_paths(&path))
                .find(|candidate| self.path_allowed(candidate, space))
                .map_or(ResolveResult::Unresolved, ResolveResult::Resolved);
        }
        if let Some(relative) = relative_reference_path(target, source_path) {
            let result = self.resolve_candidates(candidate_paths(&relative), space);
            if !matches!(result, ResolveResult::Unresolved) {
                return result;
            }
        }
        self.resolve_candidates(candidate_paths(target), space)
    }

    fn resolve_candidates(&self, candidates: Vec<String>, space: Option<&str>) -> ResolveResult {
        for candidate in &candidates {
            if self.path_allowed(candidate, space) {
                return ResolveResult::Resolved(candidate.clone());
            }
        }

        self.resolve_short_candidates(&candidates, |path| self.path_allowed(path, space))
    }

    fn resolve_author_document(&self, target: &str, source_path: &str) -> ResolveResult {
        if target.is_empty() {
            return self
                .author_paths
                .contains(source_path)
                .then(|| ResolveResult::Resolved(source_path.to_string()))
                .unwrap_or(ResolveResult::Unresolved);
        }
        let Some(relative) = crate::operations::normalized_relative_target(source_path, target)
        else {
            return ResolveResult::Unresolved;
        };
        let direct = target.trim_start_matches("./");
        let candidates = author_document_candidates(&relative);
        let rooted = target.starts_with('/');
        let direct_candidates =
            (!rooted && direct != relative).then(|| author_document_candidates(direct));
        if let Some(path) = candidates
            .into_iter()
            .chain(direct_candidates.into_iter().flatten())
            .find(|path| self.author_paths.contains(path))
        {
            return ResolveResult::Resolved(path);
        }
        if rooted {
            return ResolveResult::Unresolved;
        }
        // A short path names a managed entry after one top-level segment. As
        // with the index's wiki resolver, only a bare name can use the final
        // basename tier, and a conflicting tier never picks a winner.
        let cmp = |path: &str| self.author_paths.contains(path);
        if relative != direct && (target.starts_with("./") || target.starts_with("../")) {
            let result = self.resolve_short_candidates(&author_document_candidates(&relative), cmp);
            if !matches!(result, ResolveResult::Unresolved) {
                return result;
            }
        }
        self.resolve_short_candidates(&author_document_candidates(direct), cmp)
    }

    fn resolve_short_candidates(
        &self,
        candidates: &[String],
        path_allowed: impl Fn(&str) -> bool,
    ) -> ResolveResult {
        let suffix_matches = candidates
            .iter()
            .filter_map(|candidate| self.by_suffix.get(candidate))
            .flatten()
            .filter(|path| path_allowed(path))
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        match suffix_matches.len() {
            1 => return ResolveResult::Resolved(suffix_matches[0].clone()),
            2.. => return ResolveResult::Ambiguous,
            0 => {}
        }

        if candidates.iter().any(|candidate| candidate.contains('/')) {
            return ResolveResult::Unresolved;
        }

        let matches = self
            .by_basename
            .get(strip_markdown_extension(&candidates[0]))
            .into_iter()
            .flatten()
            .filter(|path| {
                let basename = path.rsplit('/').next().unwrap_or(path.as_str());
                candidates.iter().any(|candidate| candidate == basename) && path_allowed(path)
            })
            .cloned()
            .collect::<Vec<_>>();

        match matches.len() {
            0 => ResolveResult::Unresolved,
            1 => ResolveResult::Resolved(matches[0].clone()),
            _ => ResolveResult::Ambiguous,
        }
    }

    fn path_allowed(&self, path: &str, space: Option<&str>) -> bool {
        if !self.all_paths.contains(path) {
            return false;
        }
        match space {
            Some(space) => self
                .by_space
                .get(space)
                .is_some_and(|paths| paths.contains(path)),
            None => true,
        }
    }
}

fn candidate_paths(target: &str) -> Vec<String> {
    let target = target.trim_start_matches("./");
    if target.ends_with(".md") || target.ends_with(".mdx") {
        vec![target.to_string()]
    } else {
        vec![
            format!("{target}.md"),
            format!("{target}.mdx"),
            target.to_string(),
        ]
    }
}

fn author_document_candidates(target: &str) -> Vec<String> {
    let mut candidates = vec![target.to_string()];
    if !target.rsplit_once('.').is_some_and(|(_, extension)| {
        extension.eq_ignore_ascii_case("md") || extension.eq_ignore_ascii_case("mdx")
    }) {
        candidates.extend([".md", ".mdx"].map(|extension| format!("{target}{extension}")));
    }
    candidates
}

fn strip_markdown_extension(path: &str) -> &str {
    path.strip_suffix(".md")
        .or_else(|| path.strip_suffix(".mdx"))
        .unwrap_or(path)
}

fn relative_reference_path(target: &str, source_path: &str) -> Option<String> {
    if !(target.starts_with("./") || target.starts_with("../")) {
        return None;
    }

    let source_dir = source_path.rsplit_once('/').map_or("", |(dir, _)| dir);
    normalize_posix_path(&format!("{source_dir}/{target}"))
}

fn normalize_posix_path(path: &str) -> Option<String> {
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            value => parts.push(value),
        }
    }
    Some(parts.join("/"))
}

fn basename_id(path: &str) -> String {
    strip_markdown_extension(path.rsplit('/').next().unwrap_or(path)).to_string()
}

pub(crate) fn title_for_entry(
    value: Option<&Value>,
    space: &crate::config::SpaceDefinition,
) -> Option<String> {
    match space.conventions.title_field.as_deref() {
        Some(field) => convention_scalar_field(value, field),
        None => scalar_field(value, "title"),
    }
}

fn resolved_entry_title(
    value: Option<&Value>,
    space: &crate::config::SpaceDefinition,
    document: &FormaMarkdownDocument,
) -> (Option<String>, bool) {
    resolve_markdown_title(title_for_entry(value, space), document)
}

fn is_false(value: &bool) -> bool {
    !value
}

fn summary_for_entry(
    value: Option<&Value>,
    space: &crate::config::SpaceDefinition,
) -> Option<String> {
    space
        .conventions
        .summary_field
        .as_deref()
        .and_then(|field| convention_scalar_field(value, field))
        .or_else(|| scalar_field(value, "summary"))
}

fn scalar_field(value: Option<&Value>, field: &str) -> Option<String> {
    value_at_path(value?, field).and_then(|value| value.as_str().map(ToString::to_string))
}

fn convention_scalar_field(value: Option<&Value>, field: &str) -> Option<String> {
    scalar_field(value, field.strip_prefix("fields.").unwrap_or(field))
}

fn value_at_path<'a>(value: &'a Value, field: &str) -> Option<&'a Value> {
    let mut current = value;
    for segment in field.split('.') {
        current = current
            .as_mapping()?
            .get(Value::String(segment.to_string()))?;
    }
    Some(current)
}

fn required_string(value: &Value, field: &str) -> Option<String> {
    value_at_path(value, field).and_then(|value| value.as_str().map(ToString::to_string))
}

fn optional_string(value: &Value, field: &str) -> Option<String> {
    required_string(value, field)
}

fn optional_i64(value: &Value, field: &str) -> Option<i64> {
    value_at_path(value, field).and_then(Value::as_i64)
}

fn parse_view_source(value: &Value) -> Option<IndexViewSource> {
    let source = value_at_path(value, "source").or_else(|| value_at_path(value, "view.source"))?;
    let source_type = optional_string(source, "type")?;
    Some(IndexViewSource {
        source_type,
        include: string_sequence(source, "include"),
        exclude: string_sequence(source, "exclude"),
        taxonomy: taxonomy_filter(source),
    })
}

fn source_taxonomy_space(
    source: &IndexViewSource,
    model: &ResolvedWorkspaceModel,
) -> Option<String> {
    source.taxonomy.iter().find_map(|(taxonomy_id, terms)| {
        if terms.len() != 1 {
            return None;
        }
        let term_id = &terms[0];
        model
            .content_group_for_taxonomy_term(taxonomy_id, term_id)
            .map(|_| term_id.clone())
    })
}

fn taxonomy_filter(value: &Value) -> BTreeMap<String, Vec<String>> {
    let Some(taxonomy) = value_at_path(value, "taxonomy") else {
        return BTreeMap::new();
    };
    let Some(mapping) = taxonomy.as_mapping() else {
        return BTreeMap::new();
    };
    mapping
        .iter()
        .filter_map(|(key, value)| {
            Some((
                key.as_str()?.to_string(),
                value
                    .as_sequence()?
                    .iter()
                    .filter_map(Value::as_str)
                    .map(ToOwned::to_owned)
                    .collect(),
            ))
        })
        .collect()
}

fn string_sequence(value: &Value, field: &str) -> Vec<String> {
    value_at_path(value, field)
        .and_then(Value::as_sequence)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn non_empty_string(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.trim().is_empty())
}

pub(crate) fn is_external_target(target: &str) -> bool {
    target.starts_with("http://")
        || target.starts_with("https://")
        || target.starts_with("mailto:")
        || target.starts_with("//")
}

fn is_non_markdown_resource_target(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            !extension.eq_ignore_ascii_case("md") && !extension.eq_ignore_ascii_case("mdx")
        })
}

fn workspace_relative_path(root: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?;
    let value = relative
        .components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/");
    WorkspacePath::parse_config(&value)
        .ok()
        .map(|path| path.as_str().to_string())
}

fn view_id(path: &str) -> String {
    path.strip_suffix(".md")
        .or_else(|| path.strip_suffix(".mdx"))
        .unwrap_or(path)
        .to_string()
}

pub(crate) fn config_error_diagnostic(error: ConfigError) -> Diagnostic {
    match error {
        ConfigError::Read { path, source } => {
            Diagnostic::error("config.readFailed", "Configuration file could not be read.")
                .with_path(path)
                .with_actual(source.to_string())
        }
        ConfigError::Write { path, source } => {
            Diagnostic::error("index.writeFailed", "Summary index could not be written.")
                .with_path(path)
                .with_actual(source.to_string())
        }
        ConfigError::Parse { path, source } => {
            let actual = source.to_string();
            if actual.contains("unknown variant `ref`, expected `entryRef` or `enum`") {
                Diagnostic::error(
                    "config.legacyRefKind",
                    "Named reference type kind `ref` has been renamed to `entryRef`.",
                )
                .with_path(path)
                .with_actual("replace `kind: ref` with `kind: entryRef`".to_string())
            } else {
                Diagnostic::error(
                    "config.parseFailed",
                    "Configuration file could not be parsed.",
                )
                .with_path(path)
                .with_actual(actual)
            }
        }
        ConfigError::LegacyRootInclude { path } => Diagnostic::error(
            "config.legacyRootInclude",
            "Root config field `include` has been renamed to `imports`.",
        )
        .with_path(path)
        .with_actual("replace root `include` with `imports`".to_string()),
    }
}

fn diagnostic_sort_key(diagnostic: &Diagnostic) -> (String, String, String) {
    (
        diagnostic.path.clone().unwrap_or_default(),
        diagnostic.code.clone(),
        diagnostic.message.clone(),
    )
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;
    use crate::path::FORMA_CONFIG_PATH;

    const FIXTURE_VIEWS_DIR: &str = ".forma/views";

    #[test]
    fn entry_titles_fall_back_to_leading_h1_and_only_omit_matching_headings() {
        let root = fixture_root("entry-title-resolution");
        write_workspace(&root);
        let notes_path = root.join(".forma/spaces/notes.md");
        let notes = fs::read_to_string(&notes_path)
            .unwrap()
            .replace("titleField: fields.title", "titleField: fields.name");
        fs::write(notes_path, notes).unwrap();
        write_entry(
            &root,
            "notes/matched.md",
            "---\nkind: note\nname: Matched Title\n---\n\n# Matched   Title\n",
        );
        write_entry(
            &root,
            "notes/fallback.md",
            "---\nkind: note\ntitle: Legacy Title\n---\n\n# Fallback *Title*\n",
        );
        write_entry(
            &root,
            "notes/mismatch.md",
            "---\nkind: note\nname: Metadata Title\n---\n\n# Body Title\n",
        );

        let discovery = discover_workspace(&root).unwrap();
        let entry = |path: &str| {
            discovery
                .index
                .entries
                .iter()
                .find(|entry| entry.path == path)
                .unwrap()
        };

        assert_eq!(
            entry("notes/matched.md").title.as_deref(),
            Some("Matched Title")
        );
        assert!(entry("notes/matched.md").omit_leading_title);
        assert_eq!(
            entry("notes/fallback.md").title.as_deref(),
            Some("Fallback Title")
        );
        assert!(entry("notes/fallback.md").omit_leading_title);
        assert_eq!(
            entry("notes/mismatch.md").title.as_deref(),
            Some("Metadata Title")
        );
        assert!(!entry("notes/mismatch.md").omit_leading_title);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn included_markdown_collection_applies_the_complete_space_glob() {
        let root = fixture_root("included-markdown-scope");
        write_workspace(&root);
        write_entry(
            &root,
            "notes/included.md",
            "---\nkind: note\ntitle: Included\n---\n",
        );
        write_entry(
            &root,
            "outside/ignored.md",
            "---\nkind: note\ntitle: Ignored\n---\n",
        );
        let workspace = load_workspace(&root).unwrap();

        let paths = workspace
            .model
            .scan_plan()
            .content_patterns()
            .matching_files_with_extensions(&["md", "mdx"])
            .unwrap()
            .iter()
            .filter_map(|path| workspace_relative_path(&root, path))
            .collect::<Vec<_>>();

        assert!(paths.contains(&"notes/included.md".to_string()));
        assert!(!paths.contains(&"outside/ignored.md".to_string()));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn loaded_workspace_discovery_reuses_the_loaded_configuration() {
        let root = fixture_root("loaded-workspace-discovery");
        write_workspace(&root);
        let workspace = load_workspace(&root).unwrap();
        let config_path = root.join(FORMA_CONFIG_PATH);
        let changed = fs::read_to_string(&config_path)
            .unwrap()
            .replace("Acme Workspace", "Changed Workspace");
        fs::write(config_path, changed).unwrap();

        let discovery = discover_loaded_workspace(&workspace);

        assert_eq!(discovery.index.workspace.name, "Acme Workspace");
        assert!(
            workspace
                .config_sources
                .iter()
                .any(|source| source.path == FORMA_CONFIG_PATH)
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reports_schema_membership_ambiguity_when_multiple_mode_matches_schema_terms() {
        let root = fixture_root("multiple-schema-membership");
        write_workspace(&root);
        let taxonomy_path = root.join(".forma/spaces/index.md");
        let taxonomy = fs::read_to_string(&taxonomy_path)
            .unwrap()
            .replace("mode: primary", "mode: multiple");
        fs::write(taxonomy_path, taxonomy).unwrap();
        let tasks_path = root.join(".forma/spaces/tasks.md");
        let tasks = fs::read_to_string(&tasks_path)
            .unwrap()
            .replace("  - tasks/**/*.md", "  - tasks/**/*.md\n  - notes/**/*.md");
        fs::write(tasks_path, tasks).unwrap();
        write_entry(
            &root,
            "notes/overlap.md",
            "---\nkind: note\ntitle: Overlap\n---\n",
        );

        let discovery = discover_workspace(&root).unwrap();

        assert!(discovery.index.entries.is_empty());
        assert!(discovery.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == "page.schemaMembership.ambiguous"
                && diagnostic.path.as_deref() == Some("notes/overlap.md")
        }));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn builds_deterministic_summary_index_with_resolved_refs() {
        let root = fixture_root("valid");
        write_workspace(&root);
        write_entry(
            &root,
            "members/alex-chen.md",
            "---\nkind: member\ntitle: Alex Chen\n---\n",
        );
        write_entry(
            &root,
            "notes/account-model.md",
            "---\nkind: note\ntitle: Account model\n---\n",
        );
        write_entry(
            &root,
            "tasks/member-registration.md",
            "---\nkind: task\ntitle: User registration\nsummary: Register members\nassignees:\n  - members/alex-chen.md\n---\nSee [[notes/account-model]] and ![[members/alex-chen]].\n",
        );
        write_view(
            &root,
            "tasks.md",
            "---\nkind: view\ntitle: Tasks\nmode: kanban\nsource:\n  type: pages\n  taxonomy:\n    spaces:\n      - tasks\n---\n<!-- forma:content -->\n",
        );

        let discovery = discover_workspace(&root).unwrap();
        let json = read_model_json(&discovery.index);

        assert!(
            discovery.diagnostics.is_empty(),
            "{:#?}",
            discovery.diagnostics
        );
        assert_eq!(discovery.index.entries.len(), 3);
        assert_eq!(discovery.index.spaces[0].id, "members");
        let expected_json = r#"{
  "schemaVersion": 1,
  "workspace": {
    "name": "Acme Workspace",
    "canonicalLanguage": "en",
    "supportedLanguages": [
      "en"
    ]
  },
  "spaces": [
    {
      "id": "members",
      "title": "Members",
      "include": "members/**/*.md",
      "includePatterns": [
        "members/**/*.md"
      ],
      "entryCount": 1
    },
    {
      "id": "notes",
      "title": "Notes",
      "include": "notes/**/*.md",
      "includePatterns": [
        "notes/**/*.md"
      ],
      "entryCount": 1
    },
    {
      "id": "tasks",
      "title": "Tasks",
      "include": "tasks/**/*.md",
      "includePatterns": [
        "tasks/**/*.md"
      ],
      "entryCount": 1
    }
  ],
  "views": [
    {
      "id": "{{tasks_view_id}}",
      "path": "{{tasks_view_path}}",
      "surface": "page",
      "mode": "kanban",
      "space": "tasks",
      "source": {
        "type": "pages",
        "taxonomy": {
          "spaces": [
            "tasks"
          ]
        }
      },
      "title": "Tasks"
    }
  ],
  "entries": [
    {
      "path": "members/alex-chen.md",
      "space": "members",
      "taxonomies": {
        "spaces": [
          "members"
        ]
      },
      "kind": "member",
      "title": "Alex Chen"
    },
    {
      "path": "notes/account-model.md",
      "space": "notes",
      "taxonomies": {
        "spaces": [
          "notes"
        ]
      },
      "kind": "note",
      "title": "Account model"
    },
    {
      "path": "tasks/member-registration.md",
      "space": "tasks",
      "taxonomies": {
        "spaces": [
          "tasks"
        ]
      },
      "kind": "task",
      "title": "User registration",
      "summary": "Register members",
      "refs": [
        {
          "source": "frontmatter",
          "field": "assignees",
          "rawTarget": "members/alex-chen.md",
          "targetPath": "members/alex-chen.md",
          "resolvedTitle": "Alex Chen",
          "semanticType": "member",
          "intent": "reference"
        },
        {
          "source": "body",
          "rawTarget": "notes/account-model",
          "targetPath": "notes/account-model.md",
          "resolvedTitle": "Account model",
          "intent": "link"
        },
        {
          "source": "body",
          "rawTarget": "members/alex-chen",
          "targetPath": "members/alex-chen.md",
          "resolvedTitle": "Alex Chen",
          "intent": "embed"
        }
      ]
    }
  ]
}
"#
        .replace(
            "{{tasks_view_path}}",
            &format!("{FIXTURE_VIEWS_DIR}/tasks.md"),
        )
        .replace("{{tasks_view_id}}", &format!("{FIXTURE_VIEWS_DIR}/tasks"));
        assert_eq!(json, expected_json);
        assert_eq!(json, read_model_json(&discovery.index));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn uses_namespaced_convention_fields_for_entry_titles() {
        let root = fixture_root("namespaced-title-field");
        write_workspace(&root);
        let members_path = root.join(".forma/spaces/members.md");
        let members = fs::read_to_string(&members_path)
            .unwrap()
            .replace("titleField: fields.title", "titleField: fields.name");
        fs::write(members_path, members).unwrap();
        write_entry(
            &root,
            "members/ava-patel.md",
            "---\nkind: member\nname: Ava Patel\n---\n\n# Ava Patel\n",
        );
        write_entry(
            &root,
            "notes/source.md",
            "---\nkind: note\ntitle: Source\n---\n\nSee [[members/ava-patel]].\n",
        );

        let discovery = discover_workspace(&root).unwrap();
        let entry = discovery
            .index
            .entries
            .iter()
            .find(|entry| entry.path == "members/ava-patel.md")
            .unwrap();

        assert_eq!(entry.title.as_deref(), Some("Ava Patel"));
        let source = discovery
            .index
            .entries
            .iter()
            .find(|entry| entry.path == "notes/source.md")
            .unwrap();
        assert_eq!(source.refs[0].resolved_title.as_deref(), Some("Ava Patel"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn uses_namespaced_convention_fields_for_entry_summaries() {
        let root = fixture_root("namespaced-summary-field");
        write_workspace(&root);
        let members_path = root.join(".forma/spaces/members.md");
        let members = fs::read_to_string(&members_path).unwrap().replace(
            "summaryField: fields.summary",
            "summaryField: fields.description",
        );
        fs::write(members_path, members).unwrap();
        write_entry(
            &root,
            "members/ava-patel.md",
            "---\nkind: member\ntitle: Ava Patel\ndescription: Product lead\n---\n\n# Ava Patel\n",
        );

        let discovery = discover_workspace(&root).unwrap();
        let entry = discovery
            .index
            .entries
            .iter()
            .find(|entry| entry.path == "members/ava-patel.md")
            .unwrap();

        assert_eq!(entry.summary.as_deref(), Some("Product lead"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn language_variant_files_do_not_become_primary_index_entries() {
        let root = fixture_root("language-variants");
        write_workspace(&root);
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Workspace\n  canonicalLanguage: en\n  supportedLanguages:\n    - en\n    - zh-Hans\n  timezone: UTC\nimports:\n  - .forma/spaces/*.md\n  - .forma/views/*.md\n",
        );
        write_entry(
            &root,
            "notes/getting-started.md",
            "---\nkind: note\ntitle: Getting Started\n---\n",
        );
        write_entry(
            &root,
            "notes/getting-started.zh-hans.md",
            "---\nkind: note\ntitle: 快速开始\n---\n",
        );

        let discovery = discover_workspace(&root).unwrap();

        assert!(
            discovery.diagnostics.is_empty(),
            "{:#?}",
            discovery.diagnostics
        );
        assert_eq!(
            discovery
                .index
                .entries
                .iter()
                .map(|entry| entry.path.as_str())
                .collect::<Vec<_>>(),
            vec!["notes/getting-started.md"]
        );
        assert_eq!(
            discovery
                .index
                .spaces
                .iter()
                .find(|space| space.id == "notes")
                .unwrap()
                .entry_count,
            1
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn included_view_config_nodes_can_live_outside_forma_views() {
        let root = fixture_root("included-view-outside-forma-views");
        write_workspace(&root);
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Workspace\n  canonicalLanguage: en\n  supportedLanguages:\n    - en\n  timezone: UTC\nimports:\n  - .forma/spaces/*.md\n  - views/*.md\n",
        );
        write_workspace_file(
            &root,
            "views/tasks.md",
            "---\nkind: view\nmode: table\ntitle: Tasks\nsource:\n  type: pages\n  query:\n    field: taxonomy.space\n    op: equals\n    value: tasks\n---\n\n# Tasks\n",
        );

        let discovery = discover_workspace(&root).unwrap();

        assert!(
            discovery
                .index
                .views
                .iter()
                .any(|view| view.id == "views/tasks" && view.path == "views/tasks.md")
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn broad_space_includes_do_not_index_config_source_nodes_as_entries() {
        let root = fixture_root("broad-include-excludes-config-sources");
        write_workspace(&root);
        // This test excludes imported sources, including nested template sources.
        let config_path = root.join(FORMA_CONFIG_PATH);
        let config = fs::read_to_string(&config_path).unwrap();
        fs::write(
            config_path,
            config.replace("  - .forma/spaces/*.md", "  - .forma/spaces/**/*.md"),
        )
        .unwrap();
        fs::write(
            root.join(".forma/spaces/notes.md"),
            "---\nschemaVersion: 1\nkind: term\ntaxonomy: spaces\ntitle: Notes\ninclude:\n  - \"**/*.md\"\ncreate:\n  directory: notes\n  filename: \"{{ input.slug }}.md\"\n  template: .forma/spaces/templates/note.md\n  inputs:\n    title:\n      required: true\nconventions:\n  titleField: fields.title\n  summaryField: fields.summary\nschema:\n  type: object\n  fields:\n    kind:\n      type: string\n---\n\n# Notes\n",
        )
        .unwrap();
        write_entry(
            &root,
            "notes/ordinary.md",
            "---\nkind: note\ntitle: Ordinary\n---\n",
        );

        let discovery = discover_workspace(&root).unwrap();

        assert!(
            discovery
                .index
                .entries
                .iter()
                .any(|entry| entry.path == "notes/ordinary.md")
        );
        assert!(
            discovery
                .index
                .entries
                .iter()
                .all(|entry| !entry.path.starts_with(".forma/"))
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn canonical_entries_include_available_language_variants() {
        let root = fixture_root("language-variant-metadata");
        write_workspace(&root);
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Workspace\n  canonicalLanguage: en\n  supportedLanguages:\n    - en\n    - zh-Hans\n  timezone: UTC\nimports:\n  - .forma/spaces/*.md\n  - .forma/views/*.md\n",
        );
        let notes_path = root.join(".forma/spaces/notes.md");
        let notes = fs::read_to_string(&notes_path)
            .unwrap()
            .replace("titleField: fields.title", "titleField: fields.name")
            .replace(
                "summaryField: fields.summary",
                "summaryField: fields.description",
            );
        fs::write(notes_path, notes).unwrap();
        write_entry(
            &root,
            "notes/getting-started.md",
            "---\nkind: note\nname: Getting Started\ndescription: Canonical summary\n---\n",
        );
        write_entry(
            &root,
            "notes/getting-started.zh-hans.md",
            "---\nkind: note\nname: Getting Started ZH\ndescription: Variant summary\n---\n\n[[notes/target]]\n",
        );
        write_entry(
            &root,
            "notes/target.md",
            "---\nkind: note\nname: Target\ndescription: \"\"\n---\n",
        );

        let workspace = load_workspace(&root).unwrap();
        let (discovery, runtime) = discover_loaded_workspace_with_runtime(&workspace);
        let entry = discovery
            .index
            .entries
            .iter()
            .find(|entry| entry.path == "notes/getting-started.md")
            .unwrap();

        assert_eq!(entry.variants.len(), 1);
        assert_eq!(entry.variants[0].language, "zh-Hans");
        assert_eq!(entry.variants[0].path, "notes/getting-started.zh-hans.md");
        assert_eq!(
            entry.variants[0].title.as_deref(),
            Some("Getting Started ZH")
        );
        assert_eq!(
            entry.variants[0].summary.as_deref(),
            Some("Variant summary")
        );
        let occurrences = runtime.references_by_target.get("notes/target.md").unwrap();
        assert_eq!(occurrences.len(), 1);
        assert_eq!(
            occurrences[0].source_path,
            "notes/getting-started.zh-hans.md"
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn language_variant_without_canonical_page_reports_diagnostic() {
        let root = fixture_root("language-variant-missing-canonical");
        write_workspace(&root);
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Workspace\n  canonicalLanguage: en\n  supportedLanguages:\n    - en\n    - zh-Hans\n  timezone: UTC\nimports:\n  - .forma/spaces/*.md\n  - .forma/views/*.md\n",
        );
        write_entry(
            &root,
            "notes/missing.zh-hans.md",
            "---\nkind: note\ntitle: Missing Canonical\n---\n",
        );

        let discovery = discover_workspace(&root).unwrap();

        assert!(discovery.index.entries.is_empty());
        assert_eq!(discovery.index.spaces[0].entry_count, 0);
        assert_eq!(discovery.diagnostics.len(), 1);
        let diagnostic = &discovery.diagnostics[0];
        assert_eq!(diagnostic.code, "languageVariant.canonicalMissing");
        assert_eq!(diagnostic.path.as_deref(), Some("notes/missing.zh-hans.md"));
        assert_eq!(diagnostic.actual.as_deref(), Some("zh-Hans"));
        assert_eq!(diagnostic.expected.as_deref(), Some("notes/missing.md"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn resolves_body_markdown_links_relative_to_source_file() {
        let root = fixture_root("relative-links");
        write_workspace(&root);
        write_entry(
            &root,
            "notes/guide/start.md",
            "---\nkind: note\ntitle: Start\n---\n[Next](./next.md)\n",
        );
        write_entry(
            &root,
            "notes/guide/next.md",
            "---\nkind: note\ntitle: Next\n---\n",
        );

        let discovery = discover_workspace(&root).unwrap();
        let entry = discovery
            .index
            .entries
            .iter()
            .find(|entry| entry.path == "notes/guide/start.md")
            .unwrap();

        assert!(
            discovery.diagnostics.is_empty(),
            "{:#?}",
            discovery.diagnostics
        );
        assert_eq!(entry.refs[0].target_path, "notes/guide/next.md");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn resolves_wikilink_fragments_against_page_targets() {
        let root = fixture_root("wikilink-fragments");
        write_workspace(&root);
        write_entry(
            &root,
            "notes/source.md",
            "---\nkind: note\ntitle: Source\n---\nSee [[notes/project-brief#Goals]], [[notes/project-brief#^risk-block]], [[#Local]], and [[#^local-block]].\n\n## Local\n\nLocal. ^local-block\n",
        );
        write_entry(
            &root,
            "notes/project-brief.md",
            "---\nkind: note\ntitle: Project Brief\n---\n## Goals\n\nRisk. ^risk-block\n",
        );

        let discovery = discover_workspace(&root).unwrap();
        let entry = discovery
            .index
            .entries
            .iter()
            .find(|entry| entry.path == "notes/source.md")
            .unwrap();

        assert!(
            discovery.diagnostics.is_empty(),
            "{:#?}",
            discovery.diagnostics
        );
        assert_eq!(entry.refs.len(), 4);
        assert_eq!(entry.refs[0].target_path, "notes/project-brief.md");
        assert_eq!(entry.refs[0].fragment.as_deref(), Some("Goals"));
        assert_eq!(
            entry.refs[0].fragment_kind,
            Some(ReferenceFragmentKind::Heading)
        );
        assert_eq!(entry.refs[1].target_path, "notes/project-brief.md");
        assert_eq!(entry.refs[1].fragment.as_deref(), Some("risk-block"));
        assert_eq!(
            entry.refs[1].fragment_kind,
            Some(ReferenceFragmentKind::Block)
        );
        assert_eq!(entry.refs[2].target_path, "notes/source.md");
        assert_eq!(entry.refs[2].fragment.as_deref(), Some("Local"));
        assert_eq!(
            entry.refs[2].fragment_kind,
            Some(ReferenceFragmentKind::Heading)
        );
        assert_eq!(entry.refs[3].target_path, "notes/source.md");
        assert_eq!(entry.refs[3].fragment.as_deref(), Some("local-block"));
        assert_eq!(
            entry.refs[3].fragment_kind,
            Some(ReferenceFragmentKind::Block)
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn resolves_unique_suffix_paths_for_repository_root_workspaces() {
        let root = fixture_root("repository-root-suffix-links");
        write_workspace(&root);
        fs::write(
            root.join(".forma/spaces/project.md"),
            "---\nschemaVersion: 1\nkind: term\ntaxonomy: spaces\ntitle: Project\ninclude:\n  - knowledge/**/*.md\ncreate:\n  directory: knowledge\n  filename: \"{{ input.slug }}.md\"\n  template: .forma/spaces/templates/note.md\n  inputs:\n    title:\n      required: true\n    slug:\n      default: \"{{ input.title }}\"\n      transform: slugify\n---\n\n# Project\n",
        )
        .unwrap();
        write_entry(
            &root,
            "knowledge/tasks/ship-cli.md",
            "---\nkind: task\ntitle: Ship CLI\n---\nSee [[product/product-direction]].\n",
        );
        write_entry(
            &root,
            "knowledge/product/product-direction.md",
            "---\nkind: note\ntitle: Product Direction\n---\n",
        );

        let discovery = discover_workspace(&root).unwrap();
        let task = discovery
            .index
            .entries
            .iter()
            .find(|entry| entry.path == "knowledge/tasks/ship-cli.md")
            .unwrap();

        assert!(
            discovery.diagnostics.is_empty(),
            "{:#?}",
            discovery.diagnostics
        );
        assert_eq!(
            task.refs[0].target_path,
            "knowledge/product/product-direction.md"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn indexes_workspace_source_graph_view_without_space_filter() {
        let root = fixture_root("graph-view");
        write_workspace(&root);
        write_entry(&root, "notes/a.md", "---\nkind: note\ntitle: A\n---\n");
        write_view(
            &root,
            "workspace-graph.md",
            "---\nkind: view\nmode: graph\ntitle: Workspace Graph\nsource:\n  type: pages\n  include:\n    - \"**/*.md\"\n  exclude:\n    - \".forma/**\"\n    - \"**/local/**\"\n---\n\n# Workspace Graph\n\n<!-- forma:content -->\n",
        );

        let discovery = discover_workspace(&root).unwrap();
        let view = discovery
            .index
            .views
            .iter()
            .find(|view| view.id == ".forma/views/workspace-graph")
            .expect("graph view should be indexed");

        assert!(discovery.diagnostics.is_empty());
        assert_eq!(view.mode, "graph");
        assert_eq!(view.space, None);
        assert_eq!(
            view.source
                .as_ref()
                .map(|source| source.source_type.as_str()),
            Some("pages")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unresolved_and_ambiguous_refs_are_diagnostics_not_index_refs() {
        let root = fixture_root("refs");
        write_workspace(&root);
        write_entry(
            &root,
            "notes/a/duplicate.md",
            "---\nkind: note\ntitle: A\n---\n",
        );
        write_entry(
            &root,
            "notes/b/duplicate.md",
            "---\nkind: note\ntitle: B\n---\n",
        );
        write_entry(
            &root,
            "tasks/broken.md",
            "---\nkind: task\ntitle: Broken\nassignees:\n  - Missing User\n---\n[[duplicate]] [[missing-note]]\n",
        );

        let discovery = discover_workspace(&root).unwrap();
        let task = discovery
            .index
            .entries
            .iter()
            .find(|entry| entry.path == "tasks/broken.md")
            .unwrap();

        assert!(task.refs.is_empty());
        assert!(
            discovery
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "entryRef.unresolved")
        );
        assert!(
            discovery
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "entryRef.ambiguous")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn resolves_named_entry_ref_type_frontmatter_references() {
        let root = fixture_root("named-ref-frontmatter");
        fs::create_dir_all(root.join(".forma/spaces/templates")).unwrap();
        fs::create_dir_all(root.join(FIXTURE_VIEWS_DIR)).unwrap();
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Workspace\n  canonicalLanguage: en\n  supportedLanguages:\n    - en\n  timezone: UTC\ntypes:\n  member:\n    kind: entryRef\n    source: .forma/spaces/members\n    input:\n      transform: slugify\nimports:\n  - .forma/spaces/*.md\n  - .forma/views/*.md\n",
        );
        write_workspace_file(
            &root,
            ".forma/spaces/index.md",
            "---\nschemaVersion: 1\nkind: taxonomy\nid: spaces\nprojection: contentGroups\ntitle: Spaces\nmode: primary\n---\n\n# Spaces\n",
        );
        write_workspace_file(
            &root,
            ".forma/spaces/members.md",
            "---\nschemaVersion: 1\nkind: term\ntaxonomy: spaces\ntitle: Members\ninclude:\n  - members/**/*.md\ncreate:\n  directory: members\n  filename: \"{{ input.slug }}.md\"\n  template: .forma/spaces/templates/member.md\n  inputs:\n    title:\n      required: true\nconventions:\n  titleField: title\nschema:\n  type: object\n  fields:\n    kind:\n      type: string\n    title:\n      type: string\n---\n\n# Members\n",
        );
        write_workspace_file(
            &root,
            ".forma/spaces/tasks.md",
            "---\nschemaVersion: 1\nkind: term\ntaxonomy: spaces\ntitle: Tasks\ninclude:\n  - tasks/**/*.md\ncreate:\n  directory: tasks\n  filename: \"{{ input.slug }}.md\"\n  template: .forma/spaces/templates/task.md\n  inputs:\n    title:\n      required: true\nconventions:\n  titleField: title\nschema:\n  type: object\n  fields:\n    kind:\n      type: string\n    title:\n      type: string\n    assignees:\n      type: list\n      items:\n        type: member\n---\n\n# Tasks\n",
        );
        write_workspace_file(
            &root,
            ".forma/spaces/templates/member.md",
            "---\nkind: member\ntitle: \"{{ input.title }}\"\n---\n",
        );
        write_workspace_file(
            &root,
            ".forma/spaces/templates/task.md",
            "---\nkind: task\ntitle: \"{{ input.title }}\"\n---\n",
        );
        write_entry(
            &root,
            "members/alex-chen.md",
            "---\nkind: member\ntitle: Alex Chen\n---\n",
        );
        write_entry(
            &root,
            "tasks/connect-related-pages.md",
            "---\nkind: task\ntitle: Connect Related Pages\nassignees:\n  - Alex Chen\n---\n",
        );

        let discovery = discover_workspace(&root).unwrap();
        let entry = discovery
            .index
            .entries
            .iter()
            .find(|entry| entry.path == "tasks/connect-related-pages.md")
            .unwrap();

        assert!(
            discovery.diagnostics.is_empty(),
            "{:#?}",
            discovery.diagnostics
        );
        assert_eq!(entry.refs.len(), 1);
        assert_eq!(entry.refs[0].target_path, "members/alex-chen.md");
        assert_eq!(entry.refs[0].semantic_type.as_deref(), Some("member"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn frontmatter_refs_do_not_accept_wikilink_markup() {
        let root = fixture_root("frontmatter-wikilink-ref");
        write_workspace(&root);
        write_entry(
            &root,
            "members/alex-chen.md",
            "---\nkind: member\ntitle: Alex Chen\n---\n",
        );
        write_entry(
            &root,
            "tasks/broken.md",
            "---\nkind: task\ntitle: Broken\nassignees:\n  - \"[[members/alex-chen]]\"\n---\n",
        );

        let discovery = discover_workspace(&root).unwrap();
        let task = discovery
            .index
            .entries
            .iter()
            .find(|entry| entry.path == "tasks/broken.md")
            .unwrap();

        assert!(task.refs.is_empty());
        assert!(discovery.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == "entryRef.unresolved"
                && diagnostic
                    .actual
                    .as_deref()
                    .is_some_and(|actual| actual == "[[members/alex-chen]]")
        }));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn invalid_frontmatter_and_invalid_view_produce_runtime_diagnostics() {
        let root = fixture_root("invalid");
        write_workspace(&root);
        write_entry(&root, "notes/broken.md", "---\ntitle: [broken\n---\nBody\n");
        write_view(
            &root,
            "bad.md",
            "---\nkind: view\ntitle: Bad\nsurface: page\nmode: table\nspace: missing\n---\n",
        );

        let result = check_workspace(&root);

        assert_eq!(result.status, OperationStatus::Failed);
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "markdown.frontmatter.invalidYaml")
        );
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "view.invalid")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn invalid_config_produces_runtime_diagnostic() {
        let root = fixture_root("invalid-config");
        write_workspace(&root);
        fs::write(
            root.join(FORMA_CONFIG_PATH),
            "---\nschemaVersion: [broken\n---\n",
        )
        .unwrap();

        let result = check_workspace(&root);

        assert_eq!(result.status, OperationStatus::Failed);
        assert_eq!(result.diagnostics.len(), 2);
        assert!(result.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == crate::routes::ROUTE_PREFLIGHT_INCOMPLETE_CODE
        }));
        assert!(result.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == "config.parseFailed"
                && diagnostic.path.as_deref() == Some(FORMA_CONFIG_PATH)
        }));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn legacy_ref_type_kind_produces_migration_diagnostic() {
        let root = fixture_root("legacy-ref-kind-diagnostic");
        write_workspace(&root);
        fs::write(
            root.join(FORMA_CONFIG_PATH),
            "---\nschemaVersion: 1\nworkspace:\n  name: Acme Workspace\n  canonicalLanguage: en\n  supportedLanguages:\n    - en\n  timezone: UTC\ntypes:\n  member:\n    kind: ref\n    source: .forma/spaces/members\n---\n",
        )
        .unwrap();

        let result = check_workspace(&root);

        assert_eq!(result.status, OperationStatus::Failed);
        assert_eq!(result.diagnostics.len(), 2);
        assert!(result.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == crate::routes::ROUTE_PREFLIGHT_INCOMPLETE_CODE
        }));
        assert!(result.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == "config.legacyRefKind"
                && diagnostic.path.as_deref() == Some(FORMA_CONFIG_PATH)
        }));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn route_preflight_retains_reserved_routes_and_unreadable_sources() {
        let root = fixture_root("route-preflight-incomplete");
        write_workspace(&root);
        let reserved = ["~/reserved.md", "-/reserved.md"];
        for path in reserved {
            write_workspace_file(&root, path, "# Reserved\n");
        }
        let config_path = root.join(".forma/spaces/notes.md");
        let config = fs::read_to_string(&config_path).unwrap();
        fs::write(
            config_path,
            config.replace(
                "  - notes/**/*.md\n",
                "  - notes/**/*.md\n  - '[-~]/**/*.md'\n",
            ),
        )
        .unwrap();
        fs::create_dir_all(root.join("notes")).unwrap();
        fs::write(root.join("notes/invalid.md"), [0xff]).unwrap();
        write_workspace_file(&root, "notes/readable.md", "# Readable\n");

        let discovery = discover_workspace(&root).unwrap();
        assert!(
            discovery
                .index
                .entries
                .iter()
                .any(|entry| entry.path == "notes/readable.md")
        );
        for path in reserved {
            assert!(
                discovery.diagnostics.iter().any(|diagnostic| {
                    diagnostic.code == crate::routes::ROUTE_RESERVED_CODE
                        && diagnostic.path.as_deref() == Some(path)
                }),
                "{path}: {:#?}",
                discovery.diagnostics
            );
        }
        assert!(discovery.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == crate::routes::ROUTE_PREFLIGHT_INCOMPLETE_CODE
                && diagnostic
                    .actual
                    .as_deref()
                    .is_some_and(|actual| actual.contains("notes/invalid.md"))
        }));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn check_reports_invalid_guideline_skill_metadata() {
        let root = fixture_root("invalid-guideline-skill");
        write_workspace(&root);
        add_workspace_guidelines(&root, &["notes/guideline.md"]);
        write_entry(
            &root,
            "notes/guideline.md",
            "---\ntitle: Guideline\nskill:\n  title: Missing Id\n---\n",
        );

        let result = check_workspace(&root);

        assert_eq!(result.status, OperationStatus::Failed);
        assert!(result.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == "skills.invalidMetadata"
                && diagnostic.path.as_deref() == Some("notes/guideline.md")
        }));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn check_reports_duplicate_guideline_skill_ids() {
        let root = fixture_root("duplicate-guideline-skill");
        write_workspace(&root);
        add_workspace_guidelines(&root, &["notes/first.md", "notes/second.md"]);
        write_entry(
            &root,
            "notes/first.md",
            "---\ntitle: First\nskill:\n  id: duplicate-skill\n  title: Duplicate Skill One\n  description: Route the first duplicate skill.\n  projection: full\n---\n",
        );
        write_entry(
            &root,
            "notes/second.md",
            "---\ntitle: Second\nskill:\n  id: duplicate-skill\n  title: Duplicate Skill Two\n  description: Route the second duplicate skill.\n  projection: full\n---\n",
        );

        let result = check_workspace(&root);

        assert_eq!(result.status, OperationStatus::Failed);
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "skills.duplicateId")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn resource_description_documents_report_missing_targets() {
        let root = fixture_root("resource-description-health");
        write_workspace(&root);
        let notes_config = root.join(".forma/spaces/notes.md");
        let source = fs::read_to_string(&notes_config).unwrap();
        fs::write(
            &notes_config,
            source.replace(
                "include:\n  - notes/**/*.md",
                "include:\n  - notes/**/*.md\n  - assets/**/*.md",
            ),
        )
        .unwrap();
        fs::create_dir_all(root.join("assets")).unwrap();
        fs::write(root.join("assets/logo.png"), b"\x89PNG\r\n\x1a\n").unwrap();
        write_entry(&root, "assets/logo.png.md", "---\ntitle: Logo\n---\n");
        write_entry(&root, "assets/missing.png.md", "---\ntitle: Missing\n---\n");

        let discovery = discover_workspace(&root).unwrap();

        assert!(
            discovery
                .index
                .entries
                .iter()
                .all(|entry| entry.path != "assets/logo.png")
        );
        assert!(
            discovery
                .diagnostics
                .iter()
                .all(|diagnostic| diagnostic.path.as_deref() != Some("assets/logo.png.md"))
        );
        let missing = discovery
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.code == "resource.description.missingTarget")
            .expect("missing resource target should produce a diagnostic");
        assert_eq!(missing.path.as_deref(), Some("assets/missing.png.md"));
        assert_eq!(missing.location, Some(DiagnosticLocation::File));
        assert_eq!(missing.expected.as_deref(), Some("assets/missing.png"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn public_paths_are_workspace_relative_posix_paths() {
        let root = fixture_root("paths");
        write_workspace(&root);
        write_entry(
            &root,
            "notes/nested/path.md",
            "---\nkind: note\ntitle: Path\n---\n",
        );

        let discovery = discover_workspace(&root).unwrap();

        assert_eq!(discovery.index.entries[0].path, "notes/nested/path.md");
        assert!(!read_model_json(&discovery.index).contains(root.to_string_lossy().as_ref()));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn summary_index_uses_all_explicit_config_imports() {
        let root = fixture_root("included-config");
        write_workspace(&root);
        write_entry(&root, "notes/a.md", "---\nkind: note\ntitle: A\n---\n");
        fs::create_dir_all(root.join(".forma/local")).unwrap();
        fs::write(
            root.join(".forma/local/profile.md"),
            "---\nworkspace:\n  name: Explicitly Included\n---\n",
        )
        .unwrap();

        let discovery = discover_workspace(&root).unwrap();

        assert_eq!(discovery.index.workspace.name, "Explicitly Included");
        fs::remove_dir_all(root).unwrap();
    }

    fn write_workspace(root: &Path) {
        fs::create_dir_all(root.join(".forma/spaces/templates")).unwrap();
        fs::create_dir_all(root.join(FIXTURE_VIEWS_DIR)).unwrap();
        write_config(
            root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Workspace\n  canonicalLanguage: en\n  supportedLanguages:\n    - en\n  timezone: UTC\ntypes:\n  member:\n    kind: entryRef\n    source: .forma/spaces/members\n    input:\n      transform: slugify\nimports:\n  - .forma/spaces/*.md\n  - .forma/views/*.md\n  - .forma/local/*.md\n",
        );
        fs::write(
            root.join(".forma/spaces/index.md"),
            "---\nschemaVersion: 1\nkind: taxonomy\nid: spaces\nprojection: contentGroups\ntitle: Spaces\nmode: primary\n---\n\n# Spaces\n",
        )
        .unwrap();
        for (path, title, include, template, title_field, summary_field) in [
            (
                ".forma/spaces/notes.md",
                "Notes",
                "notes/**/*.md",
                ".forma/spaces/templates/note.md",
                "fields.title",
                "fields.summary",
            ),
            (
                ".forma/spaces/tasks.md",
                "Tasks",
                "tasks/**/*.md",
                ".forma/spaces/templates/task.md",
                "fields.title",
                "fields.summary",
            ),
            (
                ".forma/spaces/members.md",
                "Members",
                "members/**/*.md",
                ".forma/spaces/templates/member.md",
                "fields.title",
                "fields.summary",
            ),
        ] {
            let schema = if title == "Tasks" {
                "schema:\n  type: object\n  fields:\n    kind:\n      type: string\n    assignees:\n      type: list\n      items:\n        type: entryRef\n        target: member\n"
            } else {
                "schema:\n  type: object\n  fields:\n    kind:\n      type: string\n"
            };
            fs::write(
                root.join(path),
                format!(
                    "---\nschemaVersion: 1\nkind: term\ntaxonomy: spaces\ntitle: {title}\ninclude:\n  - {include}\ncreate:\n  directory: {}\n  filename: \"{{{{ input.slug }}}}.md\"\n  template: {template}\n  inputs:\n    title:\n      required: true\n    slug:\n      default: \"{{{{ input.title }}}}\"\n      transform: slugify\nconventions:\n  titleField: {title_field}\n  summaryField: {summary_field}\n{schema}---\n\n# {title}\n",
                    include.split('/').next().unwrap_or("notes")
                ),
            )
            .unwrap();
        }
        fs::write(
            root.join(".forma/spaces/templates/note.md"),
            "---\nkind: note\ntitle: \"{{ input.title }}\"\n---\n",
        )
        .unwrap();
        fs::write(
            root.join(".forma/spaces/templates/task.md"),
            "---\nkind: task\ntitle: \"{{ input.title }}\"\n---\n",
        )
        .unwrap();
        fs::write(
            root.join(".forma/spaces/templates/member.md"),
            "---\nkind: member\ntitle: \"{{ input.title }}\"\n---\n",
        )
        .unwrap();
    }

    fn add_workspace_guidelines(root: &Path, paths: &[&str]) {
        let config_path = root.join(FORMA_CONFIG_PATH);
        let mut config = fs::read_to_string(&config_path).unwrap();
        let mut guidelines = String::from("guidelines:\n");
        for path in paths {
            guidelines.push_str(&format!("  - {path}\n"));
        }
        config = config.replacen("\n---\n", &format!("\n{guidelines}---\n"), 1);
        fs::write(config_path, config).unwrap();
    }

    fn write_config(root: &Path, yaml: impl AsRef<str>) {
        let yaml = yaml.as_ref();
        let yaml = if yaml.contains("\ntypes:\n") || yaml.starts_with("types:\n") {
            yaml.to_string()
        } else {
            yaml.replacen(
                "\nimports:\n",
                "\ntypes:\n  member:\n    kind: entryRef\n    source: .forma/spaces/members\n    input:\n      transform: slugify\n\nimports:\n",
                1,
            )
        };
        fs::write(
            root.join(FORMA_CONFIG_PATH),
            format!("---\n{}---\n\n# Forma Workspace\n", yaml),
        )
        .unwrap();
    }

    fn write_entry(root: &Path, path: &str, contents: &str) {
        write_workspace_file(root, path, contents);
    }

    fn write_view(root: &Path, path: &str, contents: &str) {
        write_workspace_file(root, &format!("{FIXTURE_VIEWS_DIR}/{path}"), contents);
    }

    fn write_workspace_file(root: &Path, path: &str, contents: &str) {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    fn fixture_root(name: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("forma-index-{name}-{unique}"))
    }
}
