use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_yml::Value;
use thiserror::Error;

use crate::boundary::{WorkspaceBoundary, WorkspaceBoundaryError};
use crate::classification::{ManagedDocumentKind, classify_managed_document};
use crate::completion::{
    CompletionContext, DocumentCompletion, DocumentCompletionCandidate, DocumentCompletionKind,
    wikilink_completion_context,
};
use crate::config::{
    ConfigError, ConfigSourcePath, FormaWorkspace, SpaceDefinition, WorkspaceConfig,
    WorkspaceSettings, config_source_paths, load_workspace,
};
use crate::diagnostics::{Diagnostic, DiagnosticSeverity, DiagnosticSummary, OperationStatus};
use crate::docs::{DocsError, EmbeddedDoc, EmbeddedDocSummary, embedded_doc, embedded_docs};
use crate::document::{
    DocumentAnalysis, DocumentDiagnostic, DocumentReference, DocumentReferenceSyntax,
    ReferenceOccurrence, ReferenceOccurrenceResolution, analyze_document_references,
    analyze_document_references_from_document, frontmatter_reference_completion_context,
};
use crate::index::{
    Discovery, DiscoveryRuntime, IndexEntry, IndexReference, ReferenceIntent, ReferenceSource,
    config_error_diagnostic, discover_loaded_workspace, discover_loaded_workspace_with_runtime,
    is_external_target, resolve_space_entry_path, title_for_entry,
};
use crate::markdown::{
    FormaMarkdownDocument, MarkdownFragmentProjection, resolve_markdown_title,
    top_level_markdown_headings,
};
use crate::model::ResolvedWorkspaceModel;
use crate::path::{FORMA_CONFIG_PATH, PathError, WorkspacePath};
use crate::render::{RenderedHeading, markdown_with_reference_fallbacks, render_home_headings};
use crate::scan::WorkspaceScanPlan;
use crate::schema::{
    PlaceholderContext, parse_space_schema, render_placeholder_template, resolve_create_inputs,
    resolve_runtime_values, validate_schema_value,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSummary {
    pub root: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logo: Option<WorkspaceLogoSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceLogoSummary {
    pub url: String,
    pub alt: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillsListResult {
    pub schema_version: u16,
    pub operation: String,
    pub status: OperationStatus,
    pub workspace: WorkspaceSummary,
    pub skills: Vec<SkillSummary>,
    pub summary: DiagnosticSummary,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillsGetResult {
    pub schema_version: u16,
    pub operation: String,
    pub status: OperationStatus,
    pub workspace: WorkspaceSummary,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill: Option<SkillDetail>,
    pub summary: DiagnosticSummary,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocsListResult {
    pub schema_version: u16,
    pub operation: String,
    pub status: OperationStatus,
    pub docs: Vec<EmbeddedDocSummary>,
    pub summary: DiagnosticSummary,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocsGetResult {
    pub schema_version: u16,
    pub operation: String,
    pub status: OperationStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doc: Option<EmbeddedDoc>,
    pub summary: DiagnosticSummary,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillSummary {
    pub id: String,
    pub title: String,
    pub description: String,
    pub projection: SkillProjection,
    pub source: SkillSource,
    pub source_path: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub triggers: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillDetail {
    pub id: String,
    pub title: String,
    pub description: String,
    pub projection: SkillProjection,
    pub source: SkillSource,
    pub source_path: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub triggers: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<i64>,
    pub content: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SkillSource {
    BuiltIn,
    Guideline,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SkillProjection {
    #[default]
    Section,
    Full,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateResult {
    pub schema_version: u16,
    pub operation: String,
    pub status: OperationStatus,
    pub workspace: WorkspaceSummary,
    pub created: CreatedEntry,
    pub inputs: BTreeMap<String, CreateInputResult>,
    pub summary: DiagnosticSummary,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatePreviewResult {
    pub schema_version: u16,
    pub operation: String,
    pub status: OperationStatus,
    pub workspace: WorkspaceSummary,
    pub target: CreatePreviewTarget,
    pub inputs: BTreeMap<String, CreateInputResult>,
    pub content: CreatePreviewContent,
    pub summary: DiagnosticSummary,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatePreviewTarget {
    pub path: String,
    pub space: String,
    pub template: String,
    pub conflict: bool,
    pub writable: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatePreviewContent {
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frontmatter: Option<Value>,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InitResult {
    pub schema_version: u16,
    pub operation: String,
    pub status: OperationStatus,
    pub workspace: WorkspaceSummary,
    pub written_paths: Vec<String>,
    pub summary: DiagnosticSummary,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedEntry {
    pub path: String,
    pub space: String,
    pub template: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateInputResult {
    pub source: CreateInputSource,
    pub value: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transform: Option<String>,
}

struct CreateEntryPlan {
    workspace: WorkspaceSummary,
    path: WorkspacePath,
    public_path: String,
    space: String,
    template: String,
    conflict: bool,
    inputs: BTreeMap<String, CreateInputResult>,
    content: CreatePreviewContent,
    diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CreateInputSource {
    Explicit,
    Default,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectResult {
    pub schema_version: u16,
    pub operation: String,
    pub status: OperationStatus,
    pub workspace: WorkspaceSummary,
    pub entry: InspectEntry,
    pub summary: DiagnosticSummary,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectEntry {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space: Option<String>,
    #[serde(default)]
    pub guidelines: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default)]
    pub metadata: Value,
    #[serde(default)]
    pub headings: Vec<String>,
    #[serde(default)]
    pub refs: Vec<crate::index::IndexReference>,
    pub renderable: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListResult {
    pub schema_version: u16,
    pub operation: String,
    pub status: OperationStatus,
    pub workspace: WorkspaceSummary,
    pub space: ListedSpace,
    pub entries: Vec<ListEntry>,
    pub summary: DiagnosticSummary,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigInspectResult {
    pub schema_version: u16,
    pub operation: String,
    pub status: OperationStatus,
    pub workspace: WorkspaceSummary,
    pub config: Value,
    pub sources: Vec<ConfigSource>,
    pub source_patterns: Vec<String>,
    pub summary: DiagnosticSummary,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigSource {
    pub path: String,
    pub present: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilesListResult {
    pub schema_version: u16,
    pub operation: String,
    pub status: OperationStatus,
    pub workspace: WorkspaceSummary,
    pub files: Vec<WorkspaceFile>,
    pub summary: DiagnosticSummary,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceDashboardResult {
    pub schema_version: u16,
    pub route_projection_version: u16,
    pub canonical_language: String,
    pub operation: String,
    pub status: OperationStatus,
    pub workspace: WorkspaceSummary,
    pub home: WorkspaceHomeDocument,
    pub directories: Vec<crate::routes::RouteDirectory>,
    pub taxonomies: Vec<DashboardTaxonomy>,
    pub spaces: Vec<DashboardSpace>,
    pub entries: Vec<DashboardEntrySummary>,
    pub views: Vec<DashboardViewSummary>,
    pub summary: DiagnosticSummary,
    pub diagnostics: Vec<Diagnostic>,
}

/// Read-only content and reader metadata from the workspace root entry (`.forma.md`).
///
/// Its frontmatter remains configuration; its Markdown body is exposed on the
/// root route without assigning the entry to a configured Space.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceHomeDocument {
    pub path: String,
    pub route_path: String,
    pub title: Option<String>,
    pub omit_leading_title: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<DateTime<Utc>>,
    pub markdown: String,
    pub headings: Vec<RenderedHeading>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceExplorerResult {
    pub schema_version: u16,
    pub operation: String,
    pub status: OperationStatus,
    pub workspace: WorkspaceSummary,
    pub taxonomies: Vec<ExplorerTaxonomy>,
    pub views: Vec<DashboardViewSummary>,
    pub summary: DiagnosticSummary,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorerTaxonomy {
    pub id: String,
    pub title: String,
    pub mode: String,
    #[serde(
        default,
        skip_serializing_if = "crate::config::DisplayOptions::is_empty"
    )]
    pub display: crate::config::DisplayOptions,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub terms: Vec<ExplorerTaxonomyTerm>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorerTaxonomyTerm {
    pub id: String,
    pub title: String,
    #[serde(
        default,
        skip_serializing_if = "crate::config::DisplayOptions::is_empty"
    )]
    pub display: crate::config::DisplayOptions,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub entry_count: usize,
    pub status: OperationStatus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceExplorerEntriesResult {
    pub schema_version: u16,
    pub operation: String,
    pub status: OperationStatus,
    pub workspace: WorkspaceSummary,
    pub taxonomy_id: String,
    pub term_id: String,
    pub entries: Vec<DashboardEntrySummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    pub total: usize,
    pub summary: DiagnosticSummary,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardTaxonomy {
    pub id: String,
    pub route_path: String,
    pub title: String,
    pub mode: String,
    #[serde(
        default,
        skip_serializing_if = "crate::config::DisplayOptions::is_empty"
    )]
    pub display: crate::config::DisplayOptions,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub terms: Vec<DashboardTaxonomyTerm>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardTaxonomyTerm {
    pub id: String,
    pub route_path: String,
    pub title: String,
    #[serde(
        default,
        skip_serializing_if = "crate::config::DisplayOptions::is_empty"
    )]
    pub display: crate::config::DisplayOptions,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub entry_count: usize,
    pub status: OperationStatus,
    pub entries: Vec<DashboardEntrySummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardSpace {
    pub id: String,
    pub title: String,
    #[serde(
        default,
        skip_serializing_if = "crate::config::DisplayOptions::is_empty"
    )]
    pub display: crate::config::DisplayOptions,
    pub include: String,
    pub include_patterns: Vec<String>,
    pub entry_count: usize,
    pub status: OperationStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardEntrySummary {
    pub id: String,
    pub path: String,
    pub route_path: String,
    pub raw_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub omit_leading_title: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<DashboardEntryVariant>,
    pub status: OperationStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<DateTime<Utc>>,
    pub renderable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardEntryVariant {
    pub language: String,
    pub path: String,
    pub route_path: String,
    pub raw_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub omit_leading_title: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardViewSummary {
    pub id: String,
    pub path: String,
    pub config_id: String,
    pub source_path: String,
    pub public_id: String,
    pub route_path: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "crate::config::DisplayOptions::is_empty"
    )]
    pub display: crate::config::DisplayOptions,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileReferencesResult {
    pub schema_version: u16,
    pub operation: String,
    pub status: OperationStatus,
    pub workspace: WorkspaceSummary,
    pub file: ReferenceFile,
    pub outgoing: Vec<ReferenceEdge>,
    pub backlinks: Vec<ReferenceEdge>,
    pub summary: DiagnosticSummary,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceResolveResult {
    pub schema_version: u16,
    pub operation: String,
    pub status: OperationStatus,
    pub workspace: WorkspaceSummary,
    pub source_path: String,
    pub raw_target: String,
    pub intent: ReferenceIntent,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<ResolvedReferenceTarget>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<ReferenceResolveCandidate>,
    pub summary: DiagnosticSummary,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedReferenceTarget {
    pub path: String,
    pub space: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fragment: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fragment_kind: Option<crate::index::ReferenceFragmentKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fragment_location: Option<ReferenceFragmentLocation>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceResolveCandidate {
    pub path: String,
    pub space: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceFragmentLocation {
    pub line: usize,
    pub column: usize,
    pub end_line: usize,
    pub end_column: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagedPathReferenceTarget {
    pub path: String,
    pub fragment_location: Option<ReferenceFragmentLocation>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceHealthResult {
    pub schema_version: u16,
    pub operation: String,
    pub status: OperationStatus,
    pub workspace: WorkspaceSummary,
    pub findings: Vec<WorkspaceHealthFinding>,
    pub summary: DiagnosticSummary,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceHealthFinding {
    pub category: WorkspaceHealthCategory,
    pub severity: DiagnosticSeverity,
    pub path: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WorkspaceHealthCategory {
    BrokenReference,
    AmbiguousReference,
    NoOutgoingReferences,
    NoBacklinks,
    ConfigDiagnostic,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceFile {
    pub path: String,
    pub space: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceEdge {
    pub source_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_kind: Option<String>,
    pub target_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fragment: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fragment_kind: Option<crate::index::ReferenceFragmentKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_kind: Option<String>,
    pub source: ReferenceSource,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub semantic_type: Option<String>,
    pub intent: ReferenceIntent,
}

#[derive(Debug, Clone)]
pub struct WorkspaceSnapshot {
    workspace: FormaWorkspace,
    discovery: Discovery,
    scan_plan: Arc<WorkspaceScanPlan>,
    configuration_paths: BTreeSet<String>,
    control_paths: BTreeSet<String>,
    view_paths: BTreeSet<String>,
    runtime: DiscoveryRuntime,
    route_files: Option<Arc<Vec<WorkspaceFile>>>,
}

#[derive(Debug, Clone)]
struct OpenDocument {
    source: String,
    analysis: DocumentAnalysis,
    fragments: MarkdownFragmentProjection,
}

#[derive(Debug, Clone)]
pub struct WorkspaceSession {
    snapshot: WorkspaceSnapshot,
    open_documents: BTreeMap<String, OpenDocument>,
    snapshot_build_count: u64,
    document_analysis_count: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceFile {
    pub path: String,
    pub name: String,
    pub parent: String,
    pub depth: usize,
    pub kind: WorkspaceFileKind,
    pub media_type: String,
    pub features: Vec<WorkspaceFileFeature>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frontmatter: Option<Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WorkspaceFileKind {
    Content,
    View,
    Template,
    Markdown,
    Config,
    Resource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkspaceFileFeature {
    #[serde(rename = "render.markdown")]
    RenderMarkdown,
    #[serde(rename = "render.source")]
    RenderSource,
    #[serde(rename = "render.view")]
    RenderView,
    #[serde(rename = "preview.media")]
    PreviewMedia,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedSpace {
    pub id: String,
    pub title: String,
    pub include: String,
    pub include_patterns: Vec<String>,
    pub entry_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListEntry {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default)]
    pub fields: Value,
}

#[derive(Debug, Error)]
pub enum OperationError {
    #[error("embedded documentation error: {0}")]
    Docs(#[from] DocsError),
    #[error("configuration error: {0}")]
    Config(#[from] ConfigError),
    #[error("space `{0}` was not found")]
    SpaceNotFound(String),
    #[error("content group `{0}` was not found")]
    ContentGroupNotFound(String),
    #[error("space `{0}` does not define create behavior")]
    CreateNotConfigured(String),
    #[error("invalid input `{0}`")]
    InvalidInput(String),
    #[error("operation blocked by an existing diagnostic")]
    Blocked(Box<Diagnostic>),
    #[error("invalid workspace path: {0}")]
    InvalidPath(#[from] PathError),
    #[error("workspace boundary rejected the path: {0}")]
    Boundary(#[from] WorkspaceBoundaryError),
    #[error("configuration path is not inspectable: {0}")]
    ConfigPathNotInspectable(String),
    #[error("entry was not found")]
    EntryNotFound,
    #[error("entry locator matched multiple files")]
    EntryAmbiguous,
    #[error("view `{0}` was not found")]
    ViewNotFound(String),
    #[error("view `{0}` matched multiple files")]
    ViewAmbiguous(String),
    #[error("path already exists: {0}")]
    PathConflict(String),
    #[error("file operation failed for {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
}

pub fn docs_list() -> Result<DocsListResult, OperationError> {
    let docs = embedded_docs()?;
    let diagnostics = Vec::new();
    let summary = DiagnosticSummary::from_diagnostics(&diagnostics);
    Ok(DocsListResult {
        schema_version: 1,
        operation: "docs.list".to_string(),
        status: summary.status(),
        docs: docs.iter().map(EmbeddedDocSummary::from).collect(),
        summary,
        diagnostics,
    })
}

pub fn docs_get(id: &str) -> Result<DocsGetResult, OperationError> {
    let doc = embedded_doc(id)?;
    let diagnostics = if doc.is_some() {
        Vec::new()
    } else {
        vec![
            Diagnostic::error("docs.notFound", "Documentation topic was not found.")
                .with_actual(id.to_string()),
        ]
    };
    let summary = DiagnosticSummary::from_diagnostics(&diagnostics);
    Ok(DocsGetResult {
        schema_version: 1,
        operation: "docs.get".to_string(),
        status: summary.status(),
        doc,
        summary,
        diagnostics,
    })
}

fn block_on_create_errors(diagnostics: &[Diagnostic]) -> Result<(), OperationError> {
    if let Some(error) = diagnostics
        .iter()
        .find(|diagnostic| matches!(diagnostic.severity, DiagnosticSeverity::Error))
    {
        return Err(OperationError::Blocked(Box::new(error.clone())));
    }
    Ok(())
}

pub fn create_entry(
    root: impl AsRef<Path>,
    space_id: &str,
    provided: BTreeMap<String, Value>,
) -> Result<CreateResult, OperationError> {
    let workspace = load_workspace(root.as_ref())?;
    let plan = plan_create_entry(&workspace, space_id, provided)?;
    if plan.conflict {
        return Err(OperationError::PathConflict(plan.public_path));
    }
    block_on_create_errors(&plan.diagnostics)?;
    let boundary = WorkspaceBoundary::new(&workspace.root)?;
    if let Err(error) = boundary.write_new_file(&plan.path, &plan.content.source) {
        if matches!(error, WorkspaceBoundaryError::AlreadyExists { .. }) {
            return Err(OperationError::PathConflict(plan.public_path));
        }
        return Err(error.into());
    }

    Ok(CreateResult {
        schema_version: 1,
        operation: "create".to_string(),
        status: DiagnosticSummary::from_diagnostics(&plan.diagnostics).status(),
        workspace: plan.workspace,
        created: CreatedEntry {
            path: plan.public_path,
            space: plan.space,
            template: plan.template,
        },
        inputs: plan.inputs,
        summary: DiagnosticSummary::from_diagnostics(&plan.diagnostics),
        diagnostics: plan.diagnostics,
    })
}

pub fn create_preview(
    root: impl AsRef<Path>,
    space_id: &str,
    provided: BTreeMap<String, Value>,
) -> Result<CreatePreviewResult, OperationError> {
    let workspace = load_workspace(root.as_ref())?;
    let plan = plan_create_entry(&workspace, space_id, provided)?;
    let mut diagnostics = plan.diagnostics;
    if plan.conflict {
        diagnostics.push(
            Diagnostic::warning(
                "create.pathConflict",
                "The preview target already exists and would not be created.",
            )
            .with_path(plan.public_path.clone()),
        );
    }
    let summary = DiagnosticSummary::from_diagnostics(&diagnostics);

    Ok(CreatePreviewResult {
        schema_version: 1,
        operation: "create.preview".to_string(),
        status: summary.status(),
        workspace: plan.workspace,
        target: CreatePreviewTarget {
            path: plan.public_path,
            space: plan.space,
            template: plan.template,
            conflict: plan.conflict,
            writable: !plan.conflict,
        },
        inputs: plan.inputs,
        content: plan.content,
        summary,
        diagnostics,
    })
}

fn plan_create_entry(
    workspace: &FormaWorkspace,
    space_id: &str,
    provided: BTreeMap<String, Value>,
) -> Result<CreateEntryPlan, OperationError> {
    let boundary = WorkspaceBoundary::new(&workspace.root)?;
    let space = workspace
        .model
        .content_group(space_id)
        .ok_or_else(|| OperationError::SpaceNotFound(space_id.to_string()))?;
    let create = space
        .create
        .as_ref()
        .ok_or_else(|| OperationError::CreateNotConfigured(space_id.to_string()))?;

    for name in provided.keys() {
        if !create.inputs.contains_key(name) {
            return Err(OperationError::InvalidInput(name.clone()));
        }
    }

    let runtime = resolve_runtime_values(&workspace.config, ".");
    let resolved = resolve_create_inputs(&create.inputs, &provided, &runtime);
    let mut diagnostics = workspace.diagnostics.clone();
    diagnostics.extend(runtime.diagnostics.clone());
    // Configuration and runtime failures are not input failures. Report the diagnostic
    // that actually blocks the operation so the caller is not told their inputs are wrong
    // when the workspace configuration is. Input errors keep reporting as input errors.
    block_on_create_errors(&diagnostics)?;
    diagnostics.extend(resolved.diagnostics);
    if DiagnosticSummary::from_diagnostics(&diagnostics).errors > 0 {
        return Err(OperationError::InvalidInput("create inputs".to_string()));
    }

    let context = PlaceholderContext {
        input: resolved.values.clone(),
        runtime_values: runtime.as_map().clone(),
    };
    let filename = render_placeholder_template(&create.filename, &context);
    diagnostics.extend(filename.diagnostics);
    let Some(filename) = filename.value else {
        return Err(OperationError::InvalidInput("filename".to_string()));
    };
    let directory = render_placeholder_template(&create.directory, &context);
    diagnostics.extend(directory.diagnostics);
    let Some(directory) = directory.value else {
        return Err(OperationError::InvalidInput("directory".to_string()));
    };
    let path = WorkspacePath::parse_config(format!("{directory}/{filename}"))?;
    let public_path = path.as_str().to_string();

    let template_path = WorkspacePath::parse_config(&space.template)?;
    let template_source = fs::read_to_string(boundary.resolve_existing_file(&template_path)?)
        .map_err(|source| OperationError::Io {
            path: template_path.as_str().to_string(),
            source,
        })?;
    let rendered =
        crate::schema::render_markdown_template(&template_source, &context, &create.inputs);
    let Some(source) = rendered.value else {
        let diagnostic = rendered.diagnostics.into_iter().next().unwrap_or_else(|| {
            Diagnostic::error("template.invalid", "Could not render Markdown template.")
        });
        return Err(OperationError::Blocked(Box::new(
            diagnostic.with_path(template_path.as_str()),
        )));
    };
    diagnostics.extend(rendered.diagnostics);

    let conflict = boundary.check_new_file(&path)?;
    let document = FormaMarkdownDocument::parse(&source);
    diagnostics.extend(
        document
            .diagnostics
            .into_iter()
            .map(|diagnostic| diagnostic.with_path(&public_path)),
    );
    let schema = parse_space_schema(space).map_err(|error| {
        OperationError::Blocked(Box::new(
            Diagnostic::error("schema.invalid", "Space schema is invalid.")
                .with_path(FORMA_CONFIG_PATH)
                .with_actual(error),
        ))
    })?;
    diagnostics.extend(validate_schema_value(
        &workspace.config,
        &schema,
        document.frontmatter.value.as_ref().unwrap_or(&Value::Null),
        &public_path,
    ));
    let inputs = resolved
        .values
        .into_iter()
        .map(|(name, value)| {
            let source = if provided.contains_key(&name) {
                CreateInputSource::Explicit
            } else {
                CreateInputSource::Default
            };
            let transform = create
                .inputs
                .get(&name)
                .and_then(|input| input.transform.clone());
            (
                name,
                CreateInputResult {
                    source,
                    value,
                    transform,
                },
            )
        })
        .collect();

    Ok(CreateEntryPlan {
        workspace: WorkspaceSummary {
            root: ".".to_string(),
            name: workspace.config.workspace.name.clone(),
            logo: None,
        },
        path,
        public_path,
        space: space_id.to_string(),
        template: space.template.clone(),
        conflict,
        inputs,
        content: CreatePreviewContent {
            source,
            frontmatter: document.frontmatter.value,
            body: document.body,
        },
        diagnostics,
    })
}

pub fn init_workspace(
    root: impl AsRef<Path>,
    name: &str,
    canonical_language: &str,
    timezone: &str,
) -> Result<InitResult, OperationError> {
    let root = root.as_ref();
    let workspace_name = if name.trim().is_empty() {
        "Untitled Forma Workspace"
    } else {
        name.trim()
    };
    let language = if canonical_language.trim().is_empty() {
        "en"
    } else {
        canonical_language.trim()
    };
    let timezone = if timezone.trim().is_empty() {
        "UTC"
    } else {
        timezone.trim()
    };

    let target_paths = [FORMA_CONFIG_PATH, ".agents/skills/forma-cli/SKILL.md"];
    let existing = target_paths
        .iter()
        .find(|path| root.join(path).exists())
        .copied();

    if let Some(path) = existing {
        let diagnostics = vec![
            Diagnostic::error("init.pathExists", "Initialization target already exists.")
                .with_path(path)
                .with_expected("Run init in a directory without existing Forma bootstrap files."),
        ];
        let summary = DiagnosticSummary::from_diagnostics(&diagnostics);
        return Ok(InitResult {
            schema_version: 1,
            operation: "init".to_string(),
            status: summary.status(),
            workspace: WorkspaceSummary {
                root: ".".to_string(),
                name: workspace_name.to_string(),
                logo: None,
            },
            written_paths: Vec::new(),
            summary,
            diagnostics,
        });
    }

    let config = minimal_config_source(workspace_name, language, timezone);
    let skill = forma_cli_runtime_skill_source();

    write_workspace_file(root, FORMA_CONFIG_PATH, &config)?;
    write_workspace_file(root, ".agents/skills/forma-cli/SKILL.md", skill)?;

    let diagnostics = Vec::new();
    let summary = DiagnosticSummary::from_diagnostics(&diagnostics);
    Ok(InitResult {
        schema_version: 1,
        operation: "init".to_string(),
        status: summary.status(),
        workspace: WorkspaceSummary {
            root: ".".to_string(),
            name: workspace_name.to_string(),
            logo: None,
        },
        written_paths: target_paths.iter().map(|path| path.to_string()).collect(),
        summary,
        diagnostics,
    })
}

pub fn skills_list(root: impl AsRef<Path>) -> Result<SkillsListResult, OperationError> {
    let root = root.as_ref();
    let mut skills = builtin_skills(false);
    let mut diagnostics = Vec::new();
    let mut config = None;

    match load_workspace(root) {
        Ok(workspace) => {
            let (workspace_skills, workspace_diagnostics) =
                collect_workspace_skills(root, &workspace.config, false);
            config = Some(workspace.config);
            skills.extend(workspace_skills);
            diagnostics.extend(workspace_diagnostics);
        }
        Err(error) => diagnostics.push(workspace_skill_discovery_warning(error.into())),
    }

    diagnostics.extend(duplicate_skill_id_diagnostics(&skills));
    let summary = DiagnosticSummary::from_diagnostics(&diagnostics);
    let workspace = workspace_summary_from_config_or_fallback(config.as_ref());

    Ok(SkillsListResult {
        schema_version: 1,
        operation: "skills.list".to_string(),
        status: summary.status(),
        workspace,
        skills: skills
            .into_iter()
            .map(|skill| SkillSummary {
                id: skill.id,
                title: skill.title,
                description: skill.description,
                projection: skill.projection,
                source: skill.source,
                source_path: skill.source_path,
                triggers: skill.triggers,
                order: skill.order,
            })
            .collect(),
        summary,
        diagnostics,
    })
}

pub fn skills_get(
    root: impl AsRef<Path>,
    id: &str,
    full: bool,
) -> Result<SkillsGetResult, OperationError> {
    let root = root.as_ref();
    let builtin_skills = builtin_skills(full);
    let requested_builtin = builtin_skills.iter().find(|skill| skill.id == id).cloned();
    let mut skills = builtin_skills;
    let mut diagnostics = Vec::new();
    let mut config = None;

    if let Some(requested_builtin) = requested_builtin {
        if let Ok(workspace) = load_workspace(root) {
            let (workspace_skills, _workspace_diagnostics) =
                collect_workspace_skills(root, &workspace.config, full);
            config = Some(workspace.config);

            // A built-in request is self-contained. Workspace discovery is only
            // consulted to prevent a configured skill from reusing the requested
            // built-in id; unrelated guideline diagnostics must not make that
            // built-in unavailable.
            let conflicting_skills = workspace_skills
                .into_iter()
                .filter(|skill| skill.id == id)
                .collect::<Vec<_>>();
            if conflicting_skills.is_empty() {
                skills = vec![requested_builtin];
            } else {
                skills = vec![requested_builtin];
                skills.extend(conflicting_skills);
            }
        }
    } else {
        match load_workspace(root) {
            Ok(workspace) => {
                let (workspace_skills, workspace_diagnostics) =
                    collect_workspace_skills(root, &workspace.config, full);
                config = Some(workspace.config);
                skills.extend(workspace_skills);
                diagnostics.extend(workspace_diagnostics);
            }
            Err(error) => diagnostics.push(operation_error_diagnostic(error.into())),
        }
    }

    diagnostics.extend(duplicate_skill_id_diagnostics(&skills));
    let mut matches = skills
        .into_iter()
        .filter(|skill| skill.id == id)
        .collect::<Vec<_>>();
    if matches.is_empty() {
        diagnostics.push(
            Diagnostic::error("skills.notFound", "Skill was not found.")
                .with_actual(id.to_string()),
        );
    }
    let skill = if matches.len() == 1 {
        Some(matches.remove(0))
    } else {
        None
    };
    let summary = DiagnosticSummary::from_diagnostics(&diagnostics);
    let workspace = workspace_summary_from_config_or_fallback(config.as_ref());

    Ok(SkillsGetResult {
        schema_version: 1,
        operation: "skills.get".to_string(),
        status: summary.status(),
        workspace,
        skill,
        summary,
        diagnostics,
    })
}

pub fn inspect_entry_by_path(
    root: impl AsRef<Path>,
    path: &str,
) -> Result<InspectResult, OperationError> {
    let path = normalize_entry_path(path)?;
    let workspace = load_workspace(root.as_ref())?;
    let discovery = discover_loaded_workspace(&workspace);
    inspect_entry(&workspace, discovery, &path)
}

pub fn inspect_entry_by_space(
    root: impl AsRef<Path>,
    space: &str,
    entry: &str,
) -> Result<InspectResult, OperationError> {
    let workspace = load_workspace(root.as_ref())?;
    let discovery = discover_loaded_workspace(&workspace);
    let path = resolve_space_entry_path(&discovery.index.entries, space, entry)?;
    inspect_entry(&workspace, discovery, &path)
}

pub fn list_space(root: impl AsRef<Path>, space_id: &str) -> Result<ListResult, OperationError> {
    let workspace = load_workspace(root.as_ref())?;
    let space = workspace
        .model
        .content_group(space_id)
        .ok_or_else(|| OperationError::SpaceNotFound(space_id.to_string()))?;
    let discovery = discover_loaded_workspace(&workspace);
    let entries = discovery
        .index
        .entries
        .iter()
        .filter(|entry| entry.space == space_id)
        .map(|entry| ListEntry {
            path: entry.path.clone(),
            kind: entry.kind.clone(),
            title: entry.title.clone(),
            summary: entry.summary.clone(),
            fields: Value::Mapping(Default::default()),
        })
        .collect::<Vec<_>>();

    let mut diagnostics = read_operation_diagnostics_for_paths(
        discovery.diagnostics,
        entries.iter().map(|entry| entry.path.as_str()),
    );
    diagnostics.sort_by_key(diagnostic_sort_key);
    let summary = DiagnosticSummary::from_diagnostics(&diagnostics);

    Ok(ListResult {
        schema_version: 1,
        operation: "list".to_string(),
        status: summary.status(),
        workspace: WorkspaceSummary {
            root: ".".to_string(),
            name: workspace.config.workspace.name,
            logo: None,
        },
        space: ListedSpace {
            id: space_id.to_string(),
            title: space.title.clone(),
            include: space.include.clone(),
            include_patterns: space.include_patterns.clone(),
            entry_count: entries.len(),
        },
        entries,
        summary,
        diagnostics,
    })
}

pub fn inspect_config(
    root: impl AsRef<Path>,
    path: Option<&str>,
) -> Result<ConfigInspectResult, OperationError> {
    let workspace = load_workspace(root.as_ref())?;
    let path = path
        .map(|path| validate_config_inspect_path(path, &workspace.config_sources))
        .transpose()?;
    let mut diagnostics = workspace.diagnostics;
    diagnostics.sort_by_key(|diagnostic| {
        (
            diagnostic.path.clone().unwrap_or_default(),
            diagnostic.code.clone(),
            diagnostic.message.clone(),
        )
    });
    let summary = DiagnosticSummary::from_diagnostics(&diagnostics);
    // Inspection keeps authored declarations; summary and runtime consumers use resolved paths.
    let mut authored_config = workspace.config;
    authored_config.guidelines.clear();
    for space in authored_config.spaces.values_mut() {
        space.guidelines.clear();
    }
    for source in &workspace.guideline_sources {
        if let Some(group) = &source.content_group {
            if let Some(space) = authored_config.spaces.get_mut(group) {
                space.guidelines.push(source.pattern.clone());
            }
        } else {
            authored_config.guidelines.push(source.pattern.clone());
        }
    }
    let config = inspect_config_value(root.as_ref(), path.as_deref(), &authored_config)?;

    Ok(ConfigInspectResult {
        schema_version: 1,
        operation: "config.inspect".to_string(),
        status: summary.status(),
        workspace: WorkspaceSummary {
            root: ".".to_string(),
            name: authored_config.workspace.name.clone(),
            logo: None,
        },
        config,
        sources: workspace
            .config_sources
            .into_iter()
            .map(|source| ConfigSource {
                path: source.path,
                present: source.present,
            })
            .collect(),
        source_patterns: workspace.config_source_patterns,
        summary,
        diagnostics,
    })
}

pub fn list_files(root: impl AsRef<Path>) -> Result<FilesListResult, OperationError> {
    let workspace = load_workspace(root.as_ref())?;
    let discovery = discover_loaded_workspace(&workspace);
    let mut diagnostics = read_operation_diagnostics(discovery.diagnostics);
    diagnostics.sort_by_key(|diagnostic| {
        (
            diagnostic.path.clone().unwrap_or_default(),
            diagnostic.code.clone(),
            diagnostic.message.clone(),
        )
    });
    let summary = DiagnosticSummary::from_diagnostics(&diagnostics);
    let mut files = collect_workspace_files(&workspace);
    let template_paths = workspace
        .model
        .content_groups()
        .values()
        .filter_map(|space| WorkspacePath::parse_config(&space.template).ok())
        .map(|path| path.as_str().to_string())
        .collect::<BTreeSet<_>>();

    for file in &mut files {
        if let Some(entry) = discovery
            .index
            .entries
            .iter()
            .find(|entry| entry.path == file.path)
        {
            file.kind = WorkspaceFileKind::Content;
            file.features = features_for_media_type(file.kind, &file.media_type);
            file.space = Some(entry.space.clone());
            file.title = entry.title.clone();
        } else if let Some(view) = discovery
            .index
            .views
            .iter()
            .find(|view| view.path == file.path)
        {
            file.kind = WorkspaceFileKind::View;
            file.features = features_for_media_type(file.kind, &file.media_type);
            file.title = view.title.clone();
        } else if template_paths.contains(&file.path) {
            file.kind = WorkspaceFileKind::Template;
            file.features = features_for_media_type(file.kind, &file.media_type);
        }
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));

    Ok(FilesListResult {
        schema_version: 1,
        operation: "files.list".to_string(),
        status: summary.status(),
        workspace: WorkspaceSummary {
            root: ".".to_string(),
            name: workspace.config.workspace.name,
            logo: None,
        },
        files,
        summary,
        diagnostics,
    })
}

pub fn workspace_dashboard(
    root: impl AsRef<Path>,
) -> Result<WorkspaceDashboardResult, OperationError> {
    WorkspaceSnapshot::load_for_routes(root)?.dashboard()
}

impl WorkspaceSnapshot {
    pub fn dashboard(&self) -> Result<WorkspaceDashboardResult, OperationError> {
        let workspace = self.workspace();
        let root = self.root();
        let discovery = self.discovery();
        let mut diagnostics = read_operation_diagnostics(discovery.diagnostics.clone());
        diagnostics.sort_by_key(|diagnostic| {
            (
                diagnostic.path.clone().unwrap_or_default(),
                diagnostic.code.clone(),
                diagnostic.message.clone(),
            )
        });
        let summary = DiagnosticSummary::from_diagnostics(&diagnostics);

        let spaces = discovery
            .index
            .spaces
            .iter()
            .map(|space| DashboardSpace {
                id: space.id.clone(),
                title: space.title.clone(),
                display: space.display.clone(),
                include: space.include.clone(),
                include_patterns: space.include_patterns.clone(),
                entry_count: space.entry_count,
                status: status_for_paths(
                    &diagnostics,
                    discovery
                        .index
                        .entries
                        .iter()
                        .filter(|entry| entry.space == space.id)
                        .map(|entry| entry.path.as_str()),
                ),
            })
            .collect::<Vec<_>>();

        let mut entries = discovery
            .index
            .entries
            .iter()
            .map(|entry| dashboard_entry_summary(root, entry, &diagnostics))
            .collect::<Vec<_>>();

        let config_paths = workspace_config_paths(workspace);
        let workspace_files = self.route_files();
        let taxonomies = dashboard_taxonomies(
            root,
            &workspace.config,
            &workspace.model,
            &workspace_files,
            &config_paths,
            &entries,
            &diagnostics,
        );
        for entry in taxonomies
            .iter()
            .flat_map(|taxonomy| taxonomy.terms.iter())
            .flat_map(|term| term.entries.iter())
        {
            if !entries.iter().any(|existing| existing.path == entry.path) {
                entries.push(entry.clone());
            }
        }
        entries.sort_by(|left, right| left.path.cmp(&right.path));

        let views = dashboard_view_summaries(&discovery.index.views, &workspace.model);
        let source = self.read_route_source(FORMA_CONFIG_PATH)?;
        let home = workspace_home_document(workspace, self.runtime(), source);

        Ok(WorkspaceDashboardResult {
            schema_version: 1,
            route_projection_version: 2,
            canonical_language: workspace.config.workspace.canonical_language.clone(),
            directories: self
                .runtime
                .directories
                .iter()
                .cloned()
                .map(|mut directory| {
                    if let Some(intro) = &mut directory.introduction {
                        let path = &intro.source_path;
                        let document = &self.runtime.directory_sources[path].document;
                        let markdown = markdown_with_reference_fallbacks(
                            workspace,
                            document,
                            path,
                            self.runtime(),
                        );
                        intro.set_markdown(&markdown);
                    }
                    directory
                })
                .collect(),
            operation: "workspace.dashboard".to_string(),
            status: summary.status(),
            workspace: WorkspaceSummary {
                root: ".".to_string(),
                name: workspace.config.workspace.name.clone(),
                logo: workspace_logo_summary(root, &workspace.config.workspace),
            },
            home,
            taxonomies,
            spaces,
            entries,
            views,
            summary,
            diagnostics,
        })
    }
}

fn workspace_home_document(
    workspace: &FormaWorkspace,
    runtime: &DiscoveryRuntime,
    source: &str,
) -> WorkspaceHomeDocument {
    let root = &workspace.root;
    let document = FormaMarkdownDocument::parse(source);
    let (title, omit_leading_title) = resolve_markdown_title(None, &document);
    WorkspaceHomeDocument {
        path: FORMA_CONFIG_PATH.to_string(),
        route_path: "/".to_string(),
        title,
        omit_leading_title,
        updated_at: file_modified_at(root, FORMA_CONFIG_PATH),
        // Keep the root document on the same Markdown contract as entries
        // returned by `file.render --format markdown`: wikilinks and embeds
        // first become ordinary Markdown links, then the reader resolves them
        // to workspace routes.
        markdown: markdown_with_reference_fallbacks(
            workspace,
            &document,
            FORMA_CONFIG_PATH,
            runtime,
        ),
        headings: render_home_headings(&document),
    }
}

pub fn workspace_explorer(
    root: impl AsRef<Path>,
) -> Result<WorkspaceExplorerResult, OperationError> {
    let workspace = load_workspace(root.as_ref())?;
    let discovery = discover_loaded_workspace(&workspace);
    let mut all_diagnostics = read_operation_diagnostics(discovery.diagnostics);
    all_diagnostics.sort_by_key(diagnostic_sort_key);
    let diagnostics = all_diagnostics
        .iter()
        .filter(|diagnostic| is_config_health_diagnostic(diagnostic))
        .cloned()
        .collect::<Vec<_>>();
    let summary = DiagnosticSummary::from_diagnostics(&diagnostics);
    let config_paths = workspace_config_paths(&workspace);
    let workspace_files = collect_workspace_files(&workspace);
    let taxonomies = explorer_taxonomies(
        &workspace.config,
        &workspace.model,
        &workspace_files,
        &config_paths,
        &all_diagnostics,
    );
    let views = dashboard_view_summaries(&discovery.index.views, &workspace.model);

    Ok(WorkspaceExplorerResult {
        schema_version: 1,
        operation: "workspace.explorer".to_string(),
        status: summary.status(),
        workspace: WorkspaceSummary {
            root: ".".to_string(),
            name: workspace.config.workspace.name.clone(),
            logo: workspace_logo_summary(root.as_ref(), &workspace.config.workspace),
        },
        taxonomies,
        views,
        summary,
        diagnostics,
    })
}

pub fn workspace_explorer_entries(
    root: impl AsRef<Path>,
    taxonomy_id: &str,
    term_id: &str,
    cursor: Option<&str>,
    limit: usize,
) -> Result<WorkspaceExplorerEntriesResult, OperationError> {
    if limit == 0 || limit > 500 {
        return Err(OperationError::InvalidInput("limit".to_string()));
    }
    let offset = cursor
        .unwrap_or("0")
        .parse::<usize>()
        .map_err(|_| OperationError::InvalidInput("cursor".to_string()))?;
    let workspace = load_workspace(root.as_ref())?;
    workspace
        .config
        .terms
        .get(taxonomy_id)
        .and_then(|terms| terms.get(term_id))
        .ok_or_else(|| OperationError::InvalidInput("taxonomy term".to_string()))?;
    let discovery = discover_loaded_workspace(&workspace);
    let config_paths = workspace_config_paths(&workspace);
    let workspace_files = collect_workspace_files(&workspace);
    let indexed_entries = discovery
        .index
        .entries
        .iter()
        .map(|entry| (entry.path.as_str(), entry))
        .collect::<BTreeMap<_, _>>();
    let title_space = workspace
        .model
        .content_group_for_taxonomy_term(taxonomy_id, term_id);
    let all_diagnostics = read_operation_diagnostics(discovery.diagnostics);
    let term_patterns = workspace
        .model
        .scan_plan()
        .taxonomy_term_patterns()
        .get(taxonomy_id)
        .and_then(|terms| terms.get(term_id));
    let mut entries = taxonomy_term_files(term_patterns, &workspace_files, &config_paths)
        .into_iter()
        .map(|file| {
            indexed_entries
                .get(file.path.as_str())
                .map(|entry| dashboard_entry_summary(root.as_ref(), entry, &all_diagnostics))
                .unwrap_or_else(|| {
                    dashboard_entry_summary_from_file(
                        root.as_ref(),
                        term_id,
                        file,
                        title_space,
                        &all_diagnostics,
                    )
                })
        })
        .collect::<Vec<_>>();
    entries.sort_by(|left, right| {
        left.title
            .as_deref()
            .unwrap_or(&left.path)
            .cmp(right.title.as_deref().unwrap_or(&right.path))
            .then_with(|| left.path.cmp(&right.path))
    });
    let total = entries.len();
    let entries = entries
        .into_iter()
        .skip(offset)
        .take(limit)
        .collect::<Vec<_>>();
    let next_offset = offset.saturating_add(entries.len());
    let next_cursor = (next_offset < total).then(|| next_offset.to_string());
    let mut diagnostics = read_operation_diagnostics_for_paths(
        all_diagnostics,
        entries.iter().map(|entry| entry.path.as_str()),
    );
    diagnostics.sort_by_key(diagnostic_sort_key);
    let summary = DiagnosticSummary::from_diagnostics(&diagnostics);

    Ok(WorkspaceExplorerEntriesResult {
        schema_version: 1,
        operation: "workspace.explorerEntries".to_string(),
        status: summary.status(),
        workspace: WorkspaceSummary {
            root: ".".to_string(),
            name: workspace.config.workspace.name.clone(),
            logo: workspace_logo_summary(root.as_ref(), &workspace.config.workspace),
        },
        taxonomy_id: taxonomy_id.to_string(),
        term_id: term_id.to_string(),
        entries,
        next_cursor,
        total,
        summary,
        diagnostics,
    })
}

fn explorer_taxonomies(
    config: &WorkspaceConfig,
    model: &ResolvedWorkspaceModel,
    files: &[WorkspaceFile],
    config_paths: &BTreeSet<String>,
    diagnostics: &[Diagnostic],
) -> Vec<ExplorerTaxonomy> {
    let mut taxonomies = config
        .taxonomies
        .iter()
        .map(|(taxonomy_id, value)| {
            let mut terms = config
                .terms
                .get(taxonomy_id)
                .into_iter()
                .flat_map(|terms| terms.iter())
                .map(|(term_id, term)| {
                    let term_patterns = model
                        .scan_plan()
                        .taxonomy_term_patterns()
                        .get(taxonomy_id)
                        .and_then(|terms| terms.get(term_id));
                    let paths = taxonomy_term_files(term_patterns, files, config_paths)
                        .into_iter()
                        .map(|file| file.path.as_str())
                        .collect::<Vec<_>>();
                    ExplorerTaxonomyTerm {
                        id: term_id.clone(),
                        title: term.title.clone(),
                        display: term.display.clone(),
                        description: term.description.clone(),
                        entry_count: paths.len(),
                        status: status_for_paths(diagnostics, paths.into_iter()),
                    }
                })
                .collect::<Vec<_>>();
            terms.sort_by_key(|term| {
                (
                    term.display.order.is_none(),
                    term.display.order.unwrap_or(0),
                    term.title.clone(),
                    term.id.clone(),
                )
            });
            ExplorerTaxonomy {
                id: taxonomy_id.clone(),
                title: config_value_string(value, "title").unwrap_or_else(|| taxonomy_id.clone()),
                mode: config_value_string(value, "mode").unwrap_or_else(|| "multiple".to_string()),
                display: config_value_display(value),
                description: config_value_string(value, "description"),
                terms,
            }
        })
        .collect::<Vec<_>>();
    taxonomies.sort_by_key(|taxonomy| {
        (
            taxonomy.display.order.is_none(),
            taxonomy.display.order.unwrap_or(0),
            taxonomy.title.clone(),
            taxonomy.id.clone(),
        )
    });
    taxonomies
}

fn dashboard_view_summaries(
    views: &[crate::index::IndexView],
    model: &ResolvedWorkspaceModel,
) -> Vec<DashboardViewSummary> {
    let allocation = crate::routes::allocate_view_routes(views);
    views
        .iter()
        .map(|view| DashboardViewSummary {
            id: view.id.clone(),
            path: view.path.clone(),
            config_id: view.id.clone(),
            source_path: view.path.clone(),
            public_id: allocation.ids.get(&view.id).cloned().unwrap_or_default(),
            route_path: allocation
                .ids
                .get(&view.id)
                .map_or_else(String::new, |id| crate::routes::view_route_path(id)),
            kind: view.mode.clone(),
            title: view.title.clone(),
            display: view.display.clone(),
            space: view
                .space
                .clone()
                .or_else(|| view_taxonomy_space(view, model)),
        })
        .collect()
}

fn dashboard_taxonomies(
    root: &Path,
    config: &WorkspaceConfig,
    model: &ResolvedWorkspaceModel,
    files: &[WorkspaceFile],
    config_paths: &BTreeSet<String>,
    indexed_entries: &[DashboardEntrySummary],
    diagnostics: &[Diagnostic],
) -> Vec<DashboardTaxonomy> {
    let mut taxonomies = config
        .taxonomies
        .iter()
        .map(|(taxonomy_id, value)| {
            let mut terms = config
                .terms
                .get(taxonomy_id)
                .into_iter()
                .flat_map(|terms| terms.iter())
                .map(|(term_id, term)| {
                    let entries = dashboard_term_entries(
                        root,
                        term_id,
                        model
                            .scan_plan()
                            .taxonomy_term_patterns()
                            .get(taxonomy_id)
                            .and_then(|terms| terms.get(term_id)),
                        model.content_group_for_taxonomy_term(taxonomy_id, term_id),
                        files,
                        config_paths,
                        indexed_entries,
                        diagnostics,
                    );
                    DashboardTaxonomyTerm {
                        id: term_id.clone(),
                        route_path: crate::routes::taxonomy_term_route_path(taxonomy_id, term_id),
                        title: term.title.clone(),
                        display: term.display.clone(),
                        description: term.description.clone(),
                        entry_count: entries.len(),
                        status: status_for_paths(
                            diagnostics,
                            entries.iter().map(|entry| entry.path.as_str()),
                        ),
                        entries,
                    }
                })
                .collect::<Vec<_>>();
            terms.sort_by_key(taxonomy_term_sort_key);
            DashboardTaxonomy {
                id: taxonomy_id.clone(),
                route_path: crate::routes::taxonomy_route_path(taxonomy_id),
                title: config_value_string(value, "title").unwrap_or_else(|| taxonomy_id.clone()),
                mode: config_value_string(value, "mode").unwrap_or_else(|| "multiple".to_string()),
                display: config_value_display(value),
                description: config_value_string(value, "description"),
                terms,
            }
        })
        .collect::<Vec<_>>();
    taxonomies.sort_by_key(taxonomy_sort_key);
    taxonomies
}

#[allow(clippy::too_many_arguments)]
fn dashboard_term_entries(
    root: &Path,
    term_id: &str,
    term_patterns: Option<&crate::scan::WorkspacePatternSet>,
    title_space: Option<&SpaceDefinition>,
    files: &[WorkspaceFile],
    config_paths: &BTreeSet<String>,
    indexed_entries: &[DashboardEntrySummary],
    diagnostics: &[Diagnostic],
) -> Vec<DashboardEntrySummary> {
    let mut entries = taxonomy_term_files(term_patterns, files, config_paths)
        .into_iter()
        .map(|file| {
            indexed_entries
                .iter()
                .find(|entry| entry.path == file.path)
                .cloned()
                .unwrap_or_else(|| {
                    dashboard_entry_summary_from_file(root, term_id, file, title_space, diagnostics)
                })
        })
        .collect::<Vec<_>>();
    entries.sort_by(|left, right| {
        left.title
            .as_deref()
            .unwrap_or(&left.path)
            .cmp(right.title.as_deref().unwrap_or(&right.path))
            .then_with(|| left.path.cmp(&right.path))
    });
    entries
}

fn taxonomy_term_files<'a>(
    patterns: Option<&crate::scan::WorkspacePatternSet>,
    files: &'a [WorkspaceFile],
    config_paths: &BTreeSet<String>,
) -> Vec<&'a WorkspaceFile> {
    let Some(matcher) = patterns.filter(|patterns| !patterns.patterns().is_empty()) else {
        return Vec::new();
    };
    files
        .iter()
        .filter(|file| {
            file.media_type == "text/markdown"
                && !config_paths.contains(&file.path)
                && matcher.is_match(&file.path)
        })
        .collect()
}

fn dashboard_entry_summary(
    root: &Path,
    entry: &IndexEntry,
    diagnostics: &[Diagnostic],
) -> DashboardEntrySummary {
    DashboardEntrySummary {
        id: document_id_for_path(&entry.path),
        path: entry.path.clone(),
        route_path: crate::routes::entry_route_path(&entry.path),
        raw_path: crate::routes::raw_route_path(&entry.path),
        space: Some(entry.space.clone()),
        kind: entry.kind.clone(),
        title: entry.title.clone(),
        omit_leading_title: entry.omit_leading_title,
        summary: entry.summary.clone(),
        variants: entry
            .variants
            .iter()
            .map(|variant| DashboardEntryVariant {
                language: variant.language.clone(),
                path: variant.path.clone(),
                route_path: crate::routes::entry_route_path(&variant.path),
                raw_path: crate::routes::raw_route_path(&variant.path),
                kind: variant.kind.clone(),
                title: variant.title.clone(),
                omit_leading_title: variant.omit_leading_title,
                summary: variant.summary.clone(),
            })
            .collect(),
        status: status_for_paths(diagnostics, std::iter::once(entry.path.as_str())),
        updated_at: file_modified_at(root, &entry.path),
        renderable: true,
    }
}

fn dashboard_entry_summary_from_file(
    root: &Path,
    term_id: &str,
    file: &WorkspaceFile,
    title_space: Option<&SpaceDefinition>,
    diagnostics: &[Diagnostic],
) -> DashboardEntrySummary {
    let configured_title = title_space
        .map(|space| title_for_entry(file.frontmatter.as_ref(), space))
        .unwrap_or_else(|| {
            file.frontmatter
                .as_ref()
                .and_then(|value| config_value_string(value, "title"))
        });
    let document = fs::read_to_string(root.join(&file.path))
        .ok()
        .map(|source| FormaMarkdownDocument::parse(&source));
    let (title, omit_leading_title) = match document.as_ref() {
        Some(document) => resolve_markdown_title(configured_title, document),
        None => (configured_title, false),
    };

    DashboardEntrySummary {
        id: document_id_for_path(&file.path),
        path: file.path.clone(),
        route_path: crate::routes::entry_route_path(&file.path),
        raw_path: crate::routes::raw_route_path(&file.path),
        space: title_space.map(|_| term_id.to_string()),
        kind: file
            .frontmatter
            .as_ref()
            .and_then(|value| config_value_string(value, "kind")),
        title,
        omit_leading_title,
        summary: file
            .frontmatter
            .as_ref()
            .and_then(|value| config_value_string(value, "summary")),
        variants: Vec::new(),
        status: status_for_paths(diagnostics, std::iter::once(file.path.as_str())),
        updated_at: file_modified_at(root, &file.path),
        renderable: true,
    }
}

fn config_value_string(value: &Value, field: &str) -> Option<String> {
    value.get(field)?.as_str().map(ToOwned::to_owned)
}

fn config_value_display(value: &Value) -> crate::config::DisplayOptions {
    value
        .get("display")
        .cloned()
        .and_then(|value| serde_yml::from_value::<crate::config::DisplayOptions>(value).ok())
        .unwrap_or_default()
        .sanitized()
}

fn taxonomy_sort_key(taxonomy: &DashboardTaxonomy) -> (bool, i64, String, String) {
    (
        taxonomy.display.order.is_none(),
        taxonomy.display.order.unwrap_or(0),
        taxonomy.title.clone(),
        taxonomy.id.clone(),
    )
}

fn taxonomy_term_sort_key(term: &DashboardTaxonomyTerm) -> (bool, i64, String, String) {
    (
        term.display.order.is_none(),
        term.display.order.unwrap_or(0),
        term.title.clone(),
        term.id.clone(),
    )
}

fn view_taxonomy_space(
    view: &crate::index::IndexView,
    model: &ResolvedWorkspaceModel,
) -> Option<String> {
    view.source
        .as_ref()?
        .taxonomy
        .iter()
        .find_map(|(taxonomy_id, terms)| {
            if terms.len() != 1 {
                return None;
            }
            let term_id = &terms[0];
            model
                .content_group_for_taxonomy_term(taxonomy_id, term_id)
                .map(|_| term_id.clone())
        })
}

fn workspace_logo_summary(
    root: &Path,
    workspace: &WorkspaceSettings,
) -> Option<WorkspaceLogoSummary> {
    let logo = workspace.logo.as_ref()?;
    let path = WorkspacePath::parse_config(&logo.path).ok()?;
    let path = path.as_str();
    if !is_public_workspace_path_allowed(root, path) {
        return None;
    }
    if !matches!(
        media_type_for_workspace_path(path),
        Some("image/png" | "image/jpeg" | "image/webp" | "image/svg+xml")
    ) {
        return None;
    }

    Some(WorkspaceLogoSummary {
        url: crate::routes::raw_route_path(path),
        alt: logo.alt.clone().unwrap_or_else(|| workspace.name.clone()),
    })
}

pub fn list_file_references(
    root: impl AsRef<Path>,
    path: &str,
) -> Result<FileReferencesResult, OperationError> {
    WorkspaceSnapshot::load(root)?.file_references(path)
}

fn snapshot_file_references(
    snapshot: &WorkspaceSnapshot,
    path: &str,
) -> Result<FileReferencesResult, OperationError> {
    let path = normalize_entry_path(path)?;
    let workspace = snapshot.workspace();
    let discovery = snapshot.discovery();
    let index_entry = snapshot
        .route_entry(&path)
        .ok_or(OperationError::EntryNotFound)?;
    let mut diagnostics = diagnostics_for_workspace_path(discovery.diagnostics.clone(), &path);
    diagnostics.sort_by_key(diagnostic_sort_key);
    let summary = DiagnosticSummary::from_diagnostics(&diagnostics);
    let outgoing = unique_references_by_target(index_entry.refs.iter())
        .into_iter()
        .map(|reference| reference_edge(&index_entry, reference, &discovery.index.entries))
        .collect::<Vec<_>>();
    let mut backlinks = discovery
        .index
        .entries
        .iter()
        .filter(|entry| entry.path != path)
        .flat_map(|entry| {
            unique_references_by_target(
                entry
                    .refs
                    .iter()
                    .filter(|reference| reference.target_path == path),
            )
            .into_iter()
            .map(|reference| reference_edge(entry, reference, &discovery.index.entries))
        })
        .collect::<Vec<_>>();
    backlinks.sort_by_key(reference_edge_sort_key);

    Ok(FileReferencesResult {
        schema_version: 1,
        operation: "file.references".to_string(),
        status: summary.status(),
        workspace: WorkspaceSummary {
            root: ".".to_string(),
            name: workspace.config.workspace.name.clone(),
            logo: None,
        },
        file: ReferenceFile {
            path: index_entry.path.clone(),
            space: index_entry.space.clone(),
            kind: index_entry.kind.clone(),
            title: index_entry.title.clone(),
        },
        outgoing,
        backlinks,
        summary,
        diagnostics,
    })
}

impl WorkspaceSnapshot {
    pub fn load(root: impl AsRef<Path>) -> Result<Self, OperationError> {
        let workspace = load_workspace(root.as_ref())?;
        let (discovery, runtime) = discover_loaded_workspace_with_runtime(&workspace);
        let scan_plan = workspace.model.scan_plan_arc();
        let configuration_paths = workspace
            .config_sources
            .iter()
            .map(|source| source.path.clone())
            .collect::<BTreeSet<_>>();
        let mut control_paths = configuration_paths.clone();
        control_paths.extend(workspace.config.guidelines.iter().cloned());
        for space in workspace.model.content_groups().values() {
            if !space.template.is_empty() {
                control_paths.insert(space.template.clone());
            }
            control_paths.extend(space.guidelines.iter().cloned());
        }
        let view_paths = discovery
            .index
            .views
            .iter()
            .map(|view| view.path.clone())
            .collect();
        Ok(Self {
            workspace,
            discovery,
            scan_plan,
            configuration_paths,
            control_paths,
            view_paths,
            runtime,
            route_files: None,
        })
    }

    pub fn load_for_routes(root: impl AsRef<Path>) -> Result<Self, OperationError> {
        let mut snapshot = Self::load(root)?;
        snapshot.route_files = Some(Arc::new(collect_workspace_files_from_candidates(
            &snapshot.workspace,
            snapshot.runtime.content_candidates.iter().cloned(),
        )));
        Ok(snapshot)
    }

    pub(crate) fn route_files(&self) -> std::borrow::Cow<'_, [WorkspaceFile]> {
        match &self.route_files {
            Some(files) => std::borrow::Cow::Borrowed(files),
            None => std::borrow::Cow::Owned(collect_workspace_files_from_candidates(
                &self.workspace,
                self.runtime.content_candidates.iter().cloned(),
            )),
        }
    }

    pub fn root(&self) -> &Path {
        &self.workspace.root
    }

    pub fn read_route_source(&self, path: &str) -> Result<&str, OperationError> {
        self.runtime
            .entry_sources
            .get(path)
            .or_else(|| self.workspace.config_text.get(path))
            .map(String::as_str)
            .ok_or(OperationError::EntryNotFound)
    }

    /// Validate captured source bytes and candidate membership before publishing a route snapshot.
    pub fn route_sources_match_workspace(&self) -> bool {
        let mut diagnostics = Vec::new();
        let config_candidates = self
            .scan_plan
            .config_patterns()
            .route_markdown_files(&mut diagnostics);
        let content_candidates = self
            .scan_plan
            .content_patterns()
            .route_files(&mut diagnostics);
        if !diagnostics.is_empty()
            || config_candidates != *self.workspace.config_candidates
            || content_candidates != *self.runtime.content_candidates
        {
            return false;
        }
        let Ok(boundary) = WorkspaceBoundary::new(self.root()) else {
            return false;
        };
        self.workspace
            .config_text
            .iter()
            .chain(self.runtime.entry_sources.iter())
            .chain(
                self.runtime
                    .directory_sources
                    .iter()
                    .map(|(path, file)| (path, &file.source)),
            )
            .all(|(path, source)| {
                WorkspacePath::parse_config(path)
                    .ok()
                    .and_then(|path| boundary.resolve_existing_file(&path).ok())
                    .and_then(|path| fs::read(path).ok())
                    .is_some_and(|bytes| bytes == source.as_bytes())
            })
    }

    pub(crate) fn route_entry(&self, path: &str) -> Option<std::borrow::Cow<'_, IndexEntry>> {
        for entry in &self.discovery.index.entries {
            if entry.path == path {
                return Some(std::borrow::Cow::Borrowed(entry));
            }
            if let Some(variant) = entry.variants.iter().find(|variant| variant.path == path) {
                return Some(std::borrow::Cow::Owned(IndexEntry {
                    path: variant.path.clone(),
                    space: entry.space.clone(),
                    taxonomies: entry.taxonomies.clone(),
                    kind: variant.kind.clone(),
                    title: variant.title.clone(),
                    omit_leading_title: variant.omit_leading_title,
                    summary: variant.summary.clone(),
                    variants: Vec::new(),
                    refs: self
                        .runtime
                        .variant_references
                        .get(path)
                        .cloned()
                        .unwrap_or_default(),
                }));
            }
        }
        None
    }

    pub fn file_references(&self, path: &str) -> Result<FileReferencesResult, OperationError> {
        snapshot_file_references(self, path)
    }

    pub fn health(&self) -> WorkspaceHealthResult {
        build_workspace_health_result(
            &self.workspace.config.workspace.name,
            &self.discovery.index.entries,
            &self.discovery.diagnostics,
        )
    }

    pub fn workspace(&self) -> &FormaWorkspace {
        &self.workspace
    }

    pub fn discovery(&self) -> &Discovery {
        &self.discovery
    }

    pub(crate) fn runtime(&self) -> &DiscoveryRuntime {
        &self.runtime
    }

    pub fn document_kind(&self, source_path: &str) -> Result<ManagedDocumentKind, OperationError> {
        let source_path = WorkspacePath::parse_cli(source_path)?.as_str().to_string();
        Ok(classify_managed_document(
            &source_path,
            &self.scan_plan,
            &self.control_paths,
            &self.view_paths,
        ))
    }

    pub fn affects_configuration(&self, source_path: &str) -> Result<bool, OperationError> {
        let source_path = WorkspacePath::parse_cli(source_path)?.as_str().to_string();
        if crate::routes::is_reserved_document_source(&source_path) {
            return Ok(source_path == FORMA_CONFIG_PATH);
        }
        Ok(self.view_paths.contains(&source_path)
            || self.configuration_paths.contains(&source_path)
            || self.scan_plan.guideline_patterns().is_match(&source_path)
            || self.scan_plan.config_patterns().is_match(&source_path))
    }

    pub fn watch_patterns(&self) -> Vec<String> {
        self.scan_plan.watch_patterns().patterns().to_vec()
    }

    pub fn scan_plan(&self) -> Arc<WorkspaceScanPlan> {
        Arc::clone(&self.scan_plan)
    }

    pub fn analyze_document(&self, source_path: &str, source: &str) -> DocumentAnalysis {
        analyze_document_references(&self.workspace, source_path, source)
    }

    fn analyze_document_with_fragments(
        &self,
        source_path: &str,
        source: &str,
    ) -> (DocumentAnalysis, MarkdownFragmentProjection) {
        let document = FormaMarkdownDocument::parse(source);
        let fragments = MarkdownFragmentProjection::from_document(&document);
        let analysis = analyze_document_references_from_document(
            &self.workspace,
            source_path,
            source,
            &document,
        );
        (analysis, fragments)
    }

    pub fn resolve_reference(
        &self,
        source_path: &str,
        raw_target: &str,
        intent: ReferenceIntent,
        explicit_fragment: Option<String>,
    ) -> Result<ReferenceResolveResult, OperationError> {
        resolve_reference_in_snapshot(
            self,
            source_path,
            raw_target,
            intent,
            explicit_fragment,
            None,
            true,
            false,
        )
    }

    pub fn resolve_document_reference(
        &self,
        source_path: &str,
        reference: &DocumentReference,
    ) -> Result<ReferenceResolveResult, OperationError> {
        resolve_reference_in_snapshot(
            self,
            source_path,
            &reference.target,
            reference.intent,
            reference.fragment.clone(),
            reference.target_space.as_deref(),
            false,
            matches!(
                reference.syntax,
                crate::document::DocumentReferenceSyntax::MarkdownLink
                    | crate::document::DocumentReferenceSyntax::MarkdownImage
            ),
        )
    }
}

impl WorkspaceSession {
    pub fn load(root: impl AsRef<Path>) -> Result<Self, OperationError> {
        Ok(Self {
            snapshot: WorkspaceSnapshot::load(root)?,
            open_documents: BTreeMap::new(),
            snapshot_build_count: 1,
            document_analysis_count: 0,
        })
    }

    pub fn snapshot(&self) -> &WorkspaceSnapshot {
        &self.snapshot
    }

    pub fn snapshot_build_count(&self) -> u64 {
        self.snapshot_build_count
    }

    pub fn document_analysis_count(&self) -> u64 {
        self.document_analysis_count
    }

    pub fn has_document(&self, source_path: &str) -> Result<bool, OperationError> {
        let source_path = normalize_entry_path(source_path)?;
        Ok(self.open_documents.contains_key(&source_path))
    }

    pub fn rebuild_snapshot(&mut self) -> Result<(), OperationError> {
        self.rebuild_snapshot_inner(true)
    }

    pub fn rebuild_snapshot_preserving_document_analysis(&mut self) -> Result<(), OperationError> {
        self.rebuild_snapshot_inner(false)
    }

    fn rebuild_snapshot_inner(&mut self, reanalyze_documents: bool) -> Result<(), OperationError> {
        let snapshot = WorkspaceSnapshot::load(self.snapshot.root())?;
        self.open_documents.retain(|path, document| {
            let managed = snapshot
                .document_kind(path)
                .is_ok_and(ManagedDocumentKind::is_language_document);
            if managed && reanalyze_documents {
                let (analysis, fragments) =
                    snapshot.analyze_document_with_fragments(path, &document.source);
                document.analysis = analysis;
                document.fragments = fragments;
                self.document_analysis_count += 1;
            }
            managed
        });
        self.snapshot = snapshot;
        self.snapshot_build_count += 1;
        Ok(())
    }

    pub fn set_document(
        &mut self,
        source_path: &str,
        source: String,
    ) -> Result<DocumentAnalysis, OperationError> {
        let source_path = normalize_entry_path(source_path)?;
        if let Some(document) = self.open_documents.get(&source_path)
            && document.source == source
        {
            return Ok(document.analysis.clone());
        }
        let (analysis, fragments) = self
            .snapshot
            .analyze_document_with_fragments(&source_path, &source);
        self.document_analysis_count += 1;
        self.open_documents.insert(
            source_path,
            OpenDocument {
                source,
                analysis: analysis.clone(),
                fragments,
            },
        );
        Ok(analysis)
    }

    pub fn close_document(&mut self, source_path: &str) -> Result<(), OperationError> {
        let source_path = normalize_entry_path(source_path)?;
        self.open_documents.remove(&source_path);
        Ok(())
    }

    pub fn document_analysis(&self, source_path: &str) -> Result<DocumentAnalysis, OperationError> {
        let source_path = normalize_entry_path(source_path)?;
        if let Some(document) = self.open_documents.get(&source_path) {
            return Ok(document.analysis.clone());
        }
        let source =
            fs::read_to_string(self.snapshot.root().join(&source_path)).map_err(|source| {
                OperationError::Io {
                    path: source_path.clone(),
                    source,
                }
            })?;
        Ok(self.snapshot.analyze_document(&source_path, &source))
    }

    pub fn document_diagnostics(
        &self,
        source_path: &str,
    ) -> Result<Vec<DocumentDiagnostic>, OperationError> {
        let source_path = normalize_entry_path(source_path)?;
        let analysis = self.document_analysis(&source_path)?;
        let mut diagnostics = analysis
            .diagnostics
            .iter()
            .cloned()
            .map(|diagnostic| DocumentDiagnostic {
                diagnostic,
                span: None,
            })
            .collect::<Vec<_>>();

        for reference in analysis.references.iter().filter(|reference| {
            matches!(
                reference.syntax,
                DocumentReferenceSyntax::Frontmatter
                    | DocumentReferenceSyntax::Wikilink
                    | DocumentReferenceSyntax::ObsidianEmbed
            )
        }) {
            let result = self.resolve_document_reference(&source_path, reference)?;
            if result.target.is_none()
                && result.candidates.is_empty()
                && self
                    .resolve_managed_path_reference(&source_path, reference)?
                    .is_some()
            {
                continue;
            }
            for diagnostic in result.diagnostics {
                let span = if diagnostic.code == "reference.fragmentUnresolved" {
                    reference
                        .fragment_span
                        .or(reference.target_span)
                        .or(Some(reference.syntax_span))
                } else {
                    reference.target_span.or(Some(reference.syntax_span))
                };
                let item = DocumentDiagnostic { diagnostic, span };
                if !diagnostics.contains(&item) {
                    diagnostics.push(item);
                }
            }
        }

        diagnostics.sort_by(|left, right| {
            (
                left.span.map(|span| span.start_byte).unwrap_or(usize::MAX),
                left.span.map(|span| span.end_byte).unwrap_or(usize::MAX),
                left.diagnostic.code.as_str(),
                left.diagnostic.message.as_str(),
            )
                .cmp(&(
                    right.span.map(|span| span.start_byte).unwrap_or(usize::MAX),
                    right.span.map(|span| span.end_byte).unwrap_or(usize::MAX),
                    right.diagnostic.code.as_str(),
                    right.diagnostic.message.as_str(),
                ))
        });
        Ok(diagnostics)
    }

    pub fn complete_document(
        &self,
        source_path: &str,
        cursor_byte: usize,
    ) -> Result<Option<DocumentCompletion>, OperationError> {
        let source_path = normalize_entry_path(source_path)?;
        let source = if let Some(document) = self.open_documents.get(&source_path) {
            document.source.clone()
        } else {
            fs::read_to_string(self.snapshot.root().join(&source_path)).map_err(|source| {
                OperationError::Io {
                    path: source_path.clone(),
                    source,
                }
            })?
        };
        let context = wikilink_completion_context(&source, cursor_byte);
        if context.is_none()
            && let Some(context) = frontmatter_reference_completion_context(
                &self.snapshot.workspace,
                &source_path,
                &source,
                cursor_byte,
            )
        {
            return Ok(Some(DocumentCompletion {
                replace_span: context.replace_span,
                candidates: entry_completion_candidates(
                    &self.snapshot.discovery.index.entries,
                    &context.query,
                    context.target_space.as_deref(),
                ),
            }));
        }
        let Some(context) = context else {
            return Ok(None);
        };

        let completion = match context {
            CompletionContext::Target {
                query,
                intent: _,
                replace_span,
            } => DocumentCompletion {
                replace_span,
                candidates: entry_completion_candidates(
                    &self.snapshot.discovery.index.entries,
                    &query,
                    None,
                ),
            },
            CompletionContext::Fragment {
                target,
                query,
                replace_span,
            } => {
                let target_path = if target.is_empty() {
                    Some(source_path.clone())
                } else {
                    let resolved = resolve_reference_in_snapshot(
                        &self.snapshot,
                        &source_path,
                        &target,
                        ReferenceIntent::Link,
                        None,
                        None,
                        false,
                        false,
                    )?
                    .target
                    .map(|target| target.path);
                    if resolved.is_some() {
                        resolved
                    } else {
                        let managed_reference = DocumentReference {
                            source: ReferenceSource::Body,
                            syntax: DocumentReferenceSyntax::Wikilink,
                            intent: ReferenceIntent::Link,
                            raw_target: target.clone(),
                            target,
                            label: None,
                            fragment: None,
                            fragment_kind: None,
                            field: None,
                            index: None,
                            target_space: None,
                            syntax_span: replace_span,
                            target_span: None,
                            label_span: None,
                            fragment_span: None,
                        };
                        self.resolve_managed_path_reference(&source_path, &managed_reference)?
                            .map(|target| target.path)
                    }
                };
                let Some(target_path) = target_path else {
                    return Ok(Some(DocumentCompletion {
                        replace_span,
                        candidates: Vec::new(),
                    }));
                };
                let target_document = self
                    .open_documents
                    .get(&target_path)
                    .map(|document| &document.fragments)
                    .or_else(|| {
                        self.snapshot
                            .runtime()
                            .fragment_projections
                            .get(&target_path)
                    });
                DocumentCompletion {
                    replace_span,
                    candidates: target_document.map_or_else(Vec::new, |document| {
                        fragment_completion_candidates(&target_path, document, &query)
                    }),
                }
            }
        };
        Ok(Some(completion))
    }

    pub fn references_for_document_position(
        &self,
        source_path: &str,
        cursor_byte: usize,
    ) -> Result<Vec<ReferenceOccurrence>, OperationError> {
        let source_path = normalize_entry_path(source_path)?;
        let analysis = self.document_analysis(&source_path)?;
        let Some(reference) = analysis.references.iter().find(|reference| {
            is_find_references_syntax(reference.syntax)
                && reference.syntax_span.start_byte <= cursor_byte
                && cursor_byte < reference.syntax_span.end_byte
        }) else {
            return Ok(Vec::new());
        };
        let resolution = self.resolve_document_reference(&source_path, reference)?;
        let Some(target_path) = resolution.target.map(|target| target.path) else {
            return Ok(Vec::new());
        };

        let open_paths = self.open_documents.keys().cloned().collect::<BTreeSet<_>>();
        let mut occurrences = self
            .snapshot
            .runtime()
            .references_by_target
            .get(&target_path)
            .into_iter()
            .flatten()
            .filter(|occurrence| !open_paths.contains(&occurrence.source_path))
            .cloned()
            .collect::<Vec<_>>();

        for (path, document) in &self.open_documents {
            for reference in document
                .analysis
                .references
                .iter()
                .filter(|reference| is_find_references_syntax(reference.syntax))
            {
                let resolution = self.resolve_document_reference(path, reference)?;
                if resolution
                    .target
                    .as_ref()
                    .is_none_or(|target| target.path != target_path)
                {
                    continue;
                }
                occurrences.push(ReferenceOccurrence {
                    source_path: path.clone(),
                    target_path: target_path.clone(),
                    fragment: reference.fragment.clone(),
                    syntax: reference.syntax,
                    intent: reference.intent,
                    field: reference.field.clone(),
                    span: reference.target_span.unwrap_or(reference.syntax_span),
                    resolution: ReferenceOccurrenceResolution::Resolved,
                });
            }
        }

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
        Ok(occurrences)
    }

    pub fn resolve_document_reference(
        &self,
        source_path: &str,
        reference: &DocumentReference,
    ) -> Result<ReferenceResolveResult, OperationError> {
        let mut result = self
            .snapshot
            .resolve_document_reference(source_path, reference)?;
        let mut overlay_fragment_resolution = None;
        if let Some(target) = &mut result.target
            && let (Some(fragment), Some(document)) = (
                target.fragment.as_deref(),
                self.open_documents.get(&target.path),
            )
        {
            target.fragment_location = resolve_fragment_location_in_source(
                &document.source,
                fragment,
                target.fragment_kind,
            );
            overlay_fragment_resolution = Some((fragment.to_string(), target.fragment_location));
        }
        if let Some((fragment, location)) = overlay_fragment_resolution {
            result
                .diagnostics
                .retain(|diagnostic| diagnostic.code != "reference.fragmentUnresolved");
            if location.is_none() {
                result.diagnostics.push(
                    Diagnostic::error(
                        "reference.fragmentUnresolved",
                        "Reference fragment cannot be resolved.",
                    )
                    .with_path(result.source_path.clone())
                    .with_actual(fragment),
                );
            }
            result.diagnostics.sort_by_key(diagnostic_sort_key);
            result.summary = DiagnosticSummary::from_diagnostics(&result.diagnostics);
            result.status = result.summary.status();
        }
        Ok(result)
    }

    pub fn resolve_managed_path_reference(
        &self,
        source_path: &str,
        reference: &DocumentReference,
    ) -> Result<Option<ManagedPathReferenceTarget>, OperationError> {
        if !matches!(
            reference.syntax,
            crate::document::DocumentReferenceSyntax::Wikilink
                | crate::document::DocumentReferenceSyntax::ObsidianEmbed
        ) {
            return Ok(None);
        }
        let source_path = normalize_entry_path(source_path)?;
        let raw_target = reference.target.trim();
        if !raw_target.is_empty()
            && !raw_target.contains('/')
            && !raw_target.ends_with(".md")
            && !raw_target.ends_with(".mdx")
        {
            return Ok(None);
        }

        let mut candidates = Vec::new();
        if raw_target.is_empty() {
            candidates.push(source_path.clone());
        } else {
            if let Some(relative) = normalized_relative_target(&source_path, raw_target) {
                candidates.extend(reference_path_variants(&relative));
            }
            candidates.extend(reference_path_variants(raw_target.trim_start_matches("./")));
        }
        candidates.dedup();

        for candidate in candidates {
            if !self
                .snapshot
                .document_kind(&candidate)?
                .is_language_document()
            {
                continue;
            }
            let source = if let Some(document) = self.open_documents.get(&candidate) {
                document.source.clone()
            } else {
                let path = self.snapshot.root().join(&candidate);
                if !path.is_file() {
                    continue;
                }
                fs::read_to_string(path).map_err(|source| OperationError::Io {
                    path: candidate.clone(),
                    source,
                })?
            };
            let fragment_location = reference.fragment.as_deref().and_then(|fragment| {
                resolve_fragment_location_in_source(&source, fragment, reference.fragment_kind)
            });
            if reference.fragment.is_some() && fragment_location.is_none() {
                return Ok(None);
            }
            return Ok(Some(ManagedPathReferenceTarget {
                path: candidate,
                fragment_location,
            }));
        }
        Ok(None)
    }
}

fn entry_completion_candidates(
    entries: &[IndexEntry],
    query: &str,
    target_space: Option<&str>,
) -> Vec<DocumentCompletionCandidate> {
    let query = query.trim().to_lowercase();
    let mut candidates = entries
        .iter()
        .filter(|entry| target_space.is_none_or(|space| entry.space == space))
        .filter_map(|entry| {
            let canonical = entry
                .path
                .strip_suffix(".md")
                .or_else(|| entry.path.strip_suffix(".mdx"))
                .unwrap_or(&entry.path);
            let title = entry.title.as_deref().unwrap_or(canonical);
            completion_match_rank(&query, canonical, Some(title)).map(|rank| {
                (
                    rank,
                    title.to_lowercase(),
                    canonical.to_lowercase(),
                    DocumentCompletionCandidate {
                        label: title.to_string(),
                        insert_text: canonical.to_string(),
                        detail: Some(match entry.kind.as_deref() {
                            Some(kind) => format!("{} · {} · {kind}", entry.path, entry.space),
                            None => format!("{} · {}", entry.path, entry.space),
                        }),
                        kind: DocumentCompletionKind::Entry,
                    },
                )
            })
        })
        .collect::<Vec<_>>();
    candidates
        .sort_by(|left, right| (&left.0, &left.1, &left.2).cmp(&(&right.0, &right.1, &right.2)));
    candidates
        .into_iter()
        .map(|(_, _, _, candidate)| candidate)
        .collect()
}

fn is_find_references_syntax(syntax: DocumentReferenceSyntax) -> bool {
    matches!(
        syntax,
        DocumentReferenceSyntax::Frontmatter
            | DocumentReferenceSyntax::Wikilink
            | DocumentReferenceSyntax::ObsidianEmbed
    )
}

fn fragment_completion_candidates(
    target_path: &str,
    document: &MarkdownFragmentProjection,
    query: &str,
) -> Vec<DocumentCompletionCandidate> {
    let query = query.trim().to_lowercase();
    let query_without_caret = query.strip_prefix('^').unwrap_or(&query);
    let mut ranked = document
        .headings
        .iter()
        .filter_map(|heading| {
            completion_match_rank(&query, &heading.text, None).map(|rank| {
                (
                    rank,
                    heading.text.to_lowercase(),
                    DocumentCompletionCandidate {
                        label: heading.text.clone(),
                        insert_text: heading.text.clone(),
                        detail: Some(format!("Heading · {target_path}")),
                        kind: DocumentCompletionKind::Heading,
                    },
                )
            })
        })
        .collect::<Vec<_>>();
    for block_id in &document.block_ids {
        let Some(rank) = completion_match_rank(query_without_caret, block_id, None) else {
            continue;
        };
        ranked.push((
            rank,
            format!("^{block_id}").to_lowercase(),
            DocumentCompletionCandidate {
                label: format!("^{block_id}"),
                insert_text: format!("^{block_id}"),
                detail: Some(format!("Block · {target_path}")),
                kind: DocumentCompletionKind::Block,
            },
        ));
    }
    ranked.sort_by(|left, right| (&left.0, &left.1).cmp(&(&right.0, &right.1)));
    ranked.dedup_by(|left, right| left.2.insert_text == right.2.insert_text);
    ranked
        .into_iter()
        .map(|(_, _, candidate)| candidate)
        .collect()
}

fn completion_match_rank(query: &str, value: &str, alternate: Option<&str>) -> Option<u8> {
    if query.is_empty() {
        return Some(0);
    }
    let value = value.to_lowercase();
    let alternate = alternate.map(str::to_lowercase);
    if value.starts_with(query) {
        Some(0)
    } else if alternate
        .as_deref()
        .is_some_and(|alternate| alternate.starts_with(query))
    {
        Some(1)
    } else if value.contains(query) {
        Some(2)
    } else if alternate
        .as_deref()
        .is_some_and(|alternate| alternate.contains(query))
    {
        Some(3)
    } else {
        None
    }
}

pub fn resolve_reference(
    root: impl AsRef<Path>,
    source_path: &str,
    raw_target: &str,
    intent: ReferenceIntent,
    explicit_fragment: Option<String>,
) -> Result<ReferenceResolveResult, OperationError> {
    WorkspaceSnapshot::load(root)?.resolve_reference(
        source_path,
        raw_target,
        intent,
        explicit_fragment,
    )
}

#[allow(clippy::too_many_arguments)]
fn resolve_reference_in_snapshot(
    snapshot: &WorkspaceSnapshot,
    source_path: &str,
    raw_target: &str,
    intent: ReferenceIntent,
    explicit_fragment: Option<String>,
    target_space: Option<&str>,
    require_source_entry: bool,
    markdown_uri: bool,
) -> Result<ReferenceResolveResult, OperationError> {
    let source_path = normalize_entry_path(source_path)?;
    let source_entry = snapshot
        .discovery
        .index
        .entries
        .iter()
        .find(|entry| entry.path == source_path);
    if require_source_entry && source_entry.is_none() {
        return Err(OperationError::EntryNotFound);
    }

    let (target_text, inline_fragment) = if markdown_uri {
        // Document analysis has already removed Markdown syntax. Filename `!` and
        // `|` characters must not be interpreted as wiki/embed markup again.
        let (path, fragment) = raw_target
            .trim()
            .split_once('#')
            .unwrap_or((raw_target.trim(), ""));
        (
            path.to_string(),
            (!fragment.is_empty()).then(|| fragment.to_string()),
        )
    } else {
        split_resolve_target(raw_target)
    };
    let target_text = if markdown_uri {
        let path = target_text
            .split_once('?')
            .map_or(target_text.as_str(), |(path, _)| path);
        crate::routes::decode_markdown_uri_path(path)
    } else {
        Some(target_text)
    };
    let fragment = explicit_fragment.or(inline_fragment).map(|fragment| {
        if markdown_uri {
            crate::routes::decode_public_path_once(&fragment)
        } else {
            fragment
        }
    });
    let fragment_kind = fragment.as_deref().map(|value| {
        if value.starts_with('^') {
            crate::index::ReferenceFragmentKind::Block
        } else {
            crate::index::ReferenceFragmentKind::Heading
        }
    });
    let fragment = fragment.map(|value| value.trim_start_matches('^').to_string());
    let mut diagnostics = Vec::new();
    let matches = target_text.as_deref().map_or_else(Vec::new, |target_text| {
        if intent == ReferenceIntent::Reference
            && target_space.is_none()
            && let Some(entry) = source_entry
        {
            let semantic_matches = semantic_reference_candidates(entry, target_text);
            if !semantic_matches.is_empty() {
                return semantic_matches;
            }
        }
        resolve_reference_candidates(
            &snapshot.discovery.index.entries,
            &source_path,
            target_text,
            target_space,
        )
    });
    let mut candidates = if matches.len() > 1 {
        matches
            .iter()
            .filter_map(|path| {
                snapshot
                    .discovery
                    .index
                    .entries
                    .iter()
                    .find(|entry| &entry.path == path)
                    .map(reference_candidate)
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    candidates.sort_by(|left, right| left.path.cmp(&right.path));

    let target = if matches.len() == 1 {
        let entry = snapshot
            .discovery
            .index
            .entries
            .iter()
            .find(|entry| entry.path == matches[0])
            .expect("resolved reference candidate should exist");
        let fragment_location = fragment.as_deref().and_then(|fragment| {
            resolve_fragment_location(snapshot.root(), &entry.path, fragment, fragment_kind)
        });
        if fragment.is_some() && fragment_location.is_none() {
            diagnostics.push(
                Diagnostic::error(
                    "reference.fragmentUnresolved",
                    "Reference fragment cannot be resolved.",
                )
                .with_path(source_path.clone())
                .with_actual(fragment.clone().unwrap_or_default()),
            );
        }
        Some(ResolvedReferenceTarget {
            path: entry.path.clone(),
            space: entry.space.clone(),
            kind: entry.kind.clone(),
            title: entry.title.clone(),
            fragment,
            fragment_kind,
            fragment_location,
        })
    } else {
        let (code, message) = if matches.is_empty() {
            ("reference.unresolved", "Reference cannot be resolved.")
        } else {
            (
                "reference.ambiguous",
                "Reference resolves to multiple entries.",
            )
        };
        diagnostics.push(
            Diagnostic::error(code, message)
                .with_path(source_path.clone())
                .with_actual(raw_target.to_string()),
        );
        None
    };
    diagnostics.sort_by_key(diagnostic_sort_key);
    let summary = DiagnosticSummary::from_diagnostics(&diagnostics);

    Ok(ReferenceResolveResult {
        schema_version: 1,
        operation: "reference.resolve".to_string(),
        status: summary.status(),
        workspace: WorkspaceSummary {
            root: ".".to_string(),
            name: snapshot.workspace.config.workspace.name.clone(),
            logo: None,
        },
        source_path,
        raw_target: raw_target.to_string(),
        intent,
        target,
        candidates,
        summary,
        diagnostics,
    })
}

fn split_resolve_target(raw_target: &str) -> (String, Option<String>) {
    let mut target = raw_target.trim();
    target = target.strip_prefix('!').unwrap_or(target);
    if let Some(inner) = target
        .strip_prefix("[[")
        .and_then(|value| value.strip_suffix("]]"))
    {
        target = inner;
    }
    target = target.split('|').next().unwrap_or(target).trim();
    let (path, fragment) = target.split_once('#').unwrap_or((target, ""));
    (
        path.to_string(),
        (!fragment.trim().is_empty()).then(|| fragment.trim().to_string()),
    )
}

fn resolve_reference_candidates(
    entries: &[IndexEntry],
    source_path: &str,
    raw_target: &str,
    target_space: Option<&str>,
) -> Vec<String> {
    if raw_target.is_empty() {
        return vec![source_path.to_string()];
    }
    if raw_target.contains("://")
        || raw_target.starts_with("mailto:")
        || raw_target.starts_with("//")
    {
        return Vec::new();
    }

    let candidate_entries = entries
        .iter()
        .filter(|entry| target_space.is_none_or(|space| entry.space == space))
        .collect::<Vec<_>>();
    let paths = candidate_entries
        .iter()
        .map(|entry| entry.path.as_str())
        .collect::<BTreeSet<_>>();
    if raw_target.starts_with('/') {
        return normalized_relative_target(source_path, raw_target)
            .into_iter()
            .flat_map(|path| reference_path_variants(&path))
            .find(|candidate| paths.contains(candidate.as_str()))
            .into_iter()
            .collect();
    }

    let mut direct_candidates = Vec::new();
    if let Some(relative) = normalized_relative_target(source_path, raw_target) {
        direct_candidates.extend(reference_path_variants(&relative));
    }
    direct_candidates.extend(reference_path_variants(raw_target.trim_start_matches("./")));
    direct_candidates.dedup();
    for candidate in direct_candidates {
        if paths.contains(candidate.as_str()) {
            return vec![candidate];
        }
    }

    let normalized = strip_markdown_extension(raw_target.trim_start_matches("./"));
    let mut matches = candidate_entries
        .into_iter()
        .filter(|entry| {
            let without_extension = strip_markdown_extension(&entry.path);
            if normalized.contains('/') {
                without_extension == normalized
                    || without_extension.ends_with(&format!("/{normalized}"))
            } else {
                without_extension
                    .rsplit('/')
                    .next()
                    .is_some_and(|basename| basename == normalized)
            }
        })
        .map(|entry| entry.path.clone())
        .collect::<Vec<_>>();
    matches.sort();
    matches.dedup();
    matches
}

fn semantic_reference_candidates(source: &IndexEntry, raw_target: &str) -> Vec<String> {
    let normalized = strip_markdown_extension(raw_target.trim_start_matches("./"));
    let mut matches = source
        .refs
        .iter()
        .filter(|reference| {
            reference.source == ReferenceSource::Frontmatter
                && reference.intent == ReferenceIntent::Reference
        })
        .filter(|reference| {
            let without_extension = strip_markdown_extension(&reference.target_path);
            without_extension == normalized
                || without_extension.ends_with(&format!("/{normalized}"))
        })
        .map(|reference| reference.target_path.clone())
        .collect::<Vec<_>>();
    matches.sort();
    matches.dedup();
    matches
}

pub(crate) fn normalized_relative_target(source_path: &str, target: &str) -> Option<String> {
    if target.starts_with('/') {
        return WorkspacePath::parse_config(target.trim_start_matches('/'))
            .ok()
            .map(|path| path.as_str().to_string());
    }
    let mut segments = source_path
        .rsplit_once('/')
        .map(|(parent, _)| parent.split('/').collect::<Vec<_>>())
        .unwrap_or_default();
    let normalized_target = target.replace('\\', "/");
    for segment in normalized_target.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop()?;
            }
            value => segments.push(value),
        }
    }
    (!segments.is_empty()).then(|| segments.join("/"))
}

fn reference_path_variants(target: &str) -> Vec<String> {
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

fn strip_markdown_extension(path: &str) -> &str {
    path.strip_suffix(".md")
        .or_else(|| path.strip_suffix(".mdx"))
        .unwrap_or(path)
}

fn reference_candidate(entry: &IndexEntry) -> ReferenceResolveCandidate {
    ReferenceResolveCandidate {
        path: entry.path.clone(),
        space: entry.space.clone(),
        kind: entry.kind.clone(),
        title: entry.title.clone(),
    }
}

fn resolve_fragment_location(
    root: &Path,
    path: &str,
    fragment: &str,
    kind: Option<crate::index::ReferenceFragmentKind>,
) -> Option<ReferenceFragmentLocation> {
    let source = fs::read_to_string(root.join(path)).ok()?;
    resolve_fragment_location_in_source(&source, fragment, kind)
}

fn resolve_fragment_location_in_source(
    source: &str,
    fragment: &str,
    kind: Option<crate::index::ReferenceFragmentKind>,
) -> Option<ReferenceFragmentLocation> {
    if kind == Some(crate::index::ReferenceFragmentKind::Block) {
        return source.lines().enumerate().find_map(|(line, value)| {
            let caret = value.find('^')?;
            value
                .trim_end()
                .ends_with(&format!(" ^{fragment}"))
                .then(|| {
                    let column = value[..caret].chars().count() + 1;
                    ReferenceFragmentLocation {
                        line: line + 1,
                        column,
                        end_line: line + 1,
                        end_column: column + 1 + fragment.chars().count(),
                    }
                })
        });
    }
    let encoded = format!("anchor={}", fragment.replace('+', "%2B"));
    let decoded = url::form_urlencoded::parse(encoded.as_bytes())
        .next()
        .map(|(_, value)| value.into_owned())
        .unwrap_or_default();
    if decoded.starts_with("forma-heading-") {
        let document = crate::markdown::parse_markdown(source);
        let line_offset = source[..source.len().saturating_sub(document.body.len())]
            .bytes()
            .filter(|byte| *byte == b'\n')
            .count();
        let headings = crate::markdown::rendered_markdown_headings(&document.body);
        let location = |heading: &crate::markdown::FormaHeading| {
            let span = heading.span?;
            Some(ReferenceFragmentLocation {
                line: span.start_line + line_offset,
                column: span.start_column,
                end_line: span.end_line + line_offset,
                end_column: span.end_column,
            })
        };
        // Preserve a pre-existing heading whose legacy ID happens to use the new namespace.
        if let Some(heading) = headings
            .iter()
            .find(|heading| heading.text == decoded || heading_slug(&heading.text) == decoded)
        {
            return location(heading);
        }
        let mut used = BTreeSet::new();
        return headings.iter().find_map(|heading| {
            let id = crate::render::readable_heading_anchor(&heading.text, &mut used);
            if id != decoded {
                return None;
            }
            location(heading)
        });
    }
    source.lines().enumerate().find_map(|(line, value)| {
        let trimmed = value.trim_start();
        let level = trimmed
            .chars()
            .take_while(|character| *character == '#')
            .count();
        if !(1..=6).contains(&level)
            || !trimmed
                .as_bytes()
                .get(level)
                .is_some_and(u8::is_ascii_whitespace)
        {
            return None;
        }
        let text = trimmed[level..].trim().trim_end_matches('#').trim();
        (text == fragment || heading_slug(text) == fragment).then_some(ReferenceFragmentLocation {
            line: line + 1,
            column: value.chars().count() - trimmed.chars().count() + 1,
            end_line: line + 1,
            end_column: value.chars().count() + 1,
        })
    })
}

fn heading_slug(value: &str) -> String {
    value
        .trim()
        .to_lowercase()
        .chars()
        .map(|character| {
            if character.is_alphanumeric() || character == '_' || character == '-' {
                character
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

pub fn workspace_health(root: impl AsRef<Path>) -> Result<WorkspaceHealthResult, OperationError> {
    let workspace = match load_workspace(root.as_ref()) {
        Ok(workspace) => workspace,
        Err(error) => {
            return Ok(workspace_health_failure_result(
                "Unknown Workspace",
                config_error_diagnostic(error),
            ));
        }
    };
    let discovery = discover_loaded_workspace(&workspace);
    Ok(build_workspace_health_result(
        &workspace.config.workspace.name,
        &discovery.index.entries,
        &discovery.diagnostics,
    ))
}

fn workspace_health_failure_result(
    workspace_name: &str,
    diagnostic: Diagnostic,
) -> WorkspaceHealthResult {
    let finding = workspace_health_config_finding_from_diagnostic(&diagnostic);
    let diagnostics = vec![workspace_health_diagnostic(&finding)];
    let summary = DiagnosticSummary::from_diagnostics(&diagnostics);

    WorkspaceHealthResult {
        schema_version: 1,
        operation: "workspace.health".to_string(),
        status: summary.status(),
        workspace: WorkspaceSummary {
            root: ".".to_string(),
            name: workspace_name.to_string(),
            logo: None,
        },
        findings: vec![finding],
        summary,
        diagnostics,
    }
}

fn build_workspace_health_result(
    workspace_name: &str,
    entries: &[IndexEntry],
    discovery_diagnostics: &[Diagnostic],
) -> WorkspaceHealthResult {
    let mut findings = discovery_diagnostics
        .iter()
        .filter_map(workspace_health_finding_from_diagnostic)
        .collect::<Vec<_>>();
    let reference_problem_paths = discovery_diagnostics
        .iter()
        .filter(|diagnostic| is_reference_problem_diagnostic(diagnostic))
        .filter_map(|diagnostic| diagnostic.path.clone())
        .collect::<BTreeSet<_>>();

    let mut inbound_counts = BTreeMap::<String, usize>::new();

    for entry in entries {
        let internal_targets = unique_internal_non_self_reference_targets(&entry.path, &entry.refs);
        if internal_targets.is_empty() && !reference_problem_paths.contains(&entry.path) {
            findings.push(WorkspaceHealthFinding {
                category: WorkspaceHealthCategory::NoOutgoingReferences,
                severity: DiagnosticSeverity::Warning,
                path: entry.path.clone(),
                message: "Entry has no outgoing internal references.".to_string(),
                target: None,
            });
        }

        for target in internal_targets {
            *inbound_counts.entry(target).or_default() += 1;
        }
    }

    for entry in entries {
        if inbound_counts.get(&entry.path).copied().unwrap_or_default() == 0
            && !reference_problem_paths.contains(&entry.path)
        {
            findings.push(WorkspaceHealthFinding {
                category: WorkspaceHealthCategory::NoBacklinks,
                severity: DiagnosticSeverity::Warning,
                path: entry.path.clone(),
                message: "Entry has no inbound internal references.".to_string(),
                target: None,
            });
        }
    }

    findings.sort_by_key(workspace_health_finding_sort_key);

    let mut diagnostics = findings
        .iter()
        .map(workspace_health_diagnostic)
        .collect::<Vec<_>>();
    diagnostics.extend(
        discovery_diagnostics
            .iter()
            .filter(|diagnostic| workspace_health_finding_from_diagnostic(diagnostic).is_none())
            .cloned(),
    );
    diagnostics.sort_by_key(workspace_health_diagnostic_sort_key);
    let summary = DiagnosticSummary::from_diagnostics(&diagnostics);

    WorkspaceHealthResult {
        schema_version: 1,
        operation: "workspace.health".to_string(),
        status: summary.status(),
        workspace: WorkspaceSummary {
            root: ".".to_string(),
            name: workspace_name.to_string(),
            logo: None,
        },
        findings,
        summary,
        diagnostics,
    }
}

pub(crate) fn unique_references_by_target<'a>(
    references: impl IntoIterator<Item = &'a IndexReference>,
) -> Vec<&'a IndexReference> {
    let mut seen = BTreeSet::new();
    references
        .into_iter()
        .filter(|reference| seen.insert(reference.target_path.as_str()))
        .collect()
}

pub(crate) fn diagnostics_for_workspace_path(
    diagnostics: impl IntoIterator<Item = Diagnostic>,
    path: &str,
) -> Vec<Diagnostic> {
    diagnostics
        .into_iter()
        .filter(|diagnostic| diagnostic.path.as_deref() == Some(path))
        .collect()
}

pub(crate) fn diagnostic_sort_key(diagnostic: &Diagnostic) -> (String, String, String) {
    (
        diagnostic.path.clone().unwrap_or_default(),
        diagnostic.code.clone(),
        diagnostic.message.clone(),
    )
}

fn status_for_paths<'a>(
    diagnostics: &[Diagnostic],
    paths: impl Iterator<Item = &'a str>,
) -> OperationStatus {
    let paths = paths.collect::<Vec<_>>();
    let relevant = diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic
                .path
                .as_deref()
                .is_some_and(|path| paths.contains(&path))
        })
        .cloned()
        .collect::<Vec<_>>();
    DiagnosticSummary::from_diagnostics(&relevant).status()
}

pub(crate) fn document_id_for_path(path: &str) -> String {
    let without_extension = path.strip_suffix(".md").unwrap_or(path);
    let id = without_extension
        .split('/')
        .filter_map(|segment| crate::path::slugify_path_segment(segment).ok())
        .collect::<Vec<_>>()
        .join("--");

    if id.is_empty() {
        path.replace(['/', '.'], "-")
    } else {
        id
    }
}

fn file_modified_at(root: &Path, path: &str) -> Option<DateTime<Utc>> {
    let modified = fs::metadata(root.join(path)).ok()?.modified().ok()?;
    Some(modified.into())
}

pub(crate) fn reference_edge(
    source_entry: &IndexEntry,
    reference: &IndexReference,
    entries: &[IndexEntry],
) -> ReferenceEdge {
    let target_entry = entries
        .iter()
        .find(|entry| entry.path == reference.target_path);
    reference_edge_with_target(source_entry, reference, target_entry)
}

pub(crate) fn reference_edge_with_target(
    source_entry: &IndexEntry,
    reference: &IndexReference,
    target_entry: Option<&IndexEntry>,
) -> ReferenceEdge {
    ReferenceEdge {
        source_path: source_entry.path.clone(),
        source_title: source_entry.title.clone(),
        source_kind: source_entry.kind.clone(),
        target_path: reference.target_path.clone(),
        fragment: reference.fragment.clone(),
        fragment_kind: reference.fragment_kind,
        target_title: target_entry
            .and_then(|entry| entry.title.clone())
            .or_else(|| reference.target_title.clone()),
        target_kind: target_entry.and_then(|entry| entry.kind.clone()),
        source: reference.source,
        field: reference.field.clone(),
        semantic_type: reference.semantic_type.clone(),
        intent: reference.intent,
    }
}

pub(crate) fn reference_edge_sort_key(
    edge: &ReferenceEdge,
) -> (String, String, ReferenceIntent, ReferenceSource) {
    (
        edge.source_path.clone(),
        edge.target_path.clone(),
        edge.intent,
        edge.source,
    )
}

fn workspace_health_finding_from_diagnostic(
    diagnostic: &Diagnostic,
) -> Option<WorkspaceHealthFinding> {
    let path = diagnostic.path.clone().unwrap_or_else(|| ".".to_string());
    match diagnostic.code.as_str() {
        "entryRef.unresolved" => Some(WorkspaceHealthFinding {
            category: WorkspaceHealthCategory::BrokenReference,
            severity: DiagnosticSeverity::Warning,
            path,
            message: "Reference cannot be resolved.".to_string(),
            target: diagnostic.actual.clone(),
        }),
        "entryRef.ambiguous" => Some(WorkspaceHealthFinding {
            category: WorkspaceHealthCategory::AmbiguousReference,
            severity: DiagnosticSeverity::Warning,
            path,
            message: "Reference resolves to multiple entries.".to_string(),
            target: diagnostic.actual.clone(),
        }),
        _ if is_config_health_diagnostic(diagnostic) => {
            Some(workspace_health_config_finding_from_diagnostic(diagnostic))
        }
        _ => None,
    }
}

fn workspace_health_config_finding_from_diagnostic(
    diagnostic: &Diagnostic,
) -> WorkspaceHealthFinding {
    WorkspaceHealthFinding {
        category: WorkspaceHealthCategory::ConfigDiagnostic,
        severity: diagnostic.severity,
        path: diagnostic.path.clone().unwrap_or_else(|| ".".to_string()),
        message: diagnostic.message.clone(),
        target: diagnostic.actual.clone(),
    }
}

fn is_reference_problem_diagnostic(diagnostic: &Diagnostic) -> bool {
    matches!(
        diagnostic.code.as_str(),
        "entryRef.unresolved" | "entryRef.ambiguous" | "entryRef.transformFailed"
    )
}

pub(crate) fn read_operation_diagnostics(diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    diagnostics
        .into_iter()
        .map(|mut diagnostic| {
            if matches!(
                diagnostic.code.as_str(),
                "entryRef.unresolved" | "entryRef.ambiguous"
            ) {
                diagnostic.severity = DiagnosticSeverity::Warning;
            }
            diagnostic
        })
        .collect()
}

fn read_operation_diagnostics_for_paths<'a>(
    diagnostics: Vec<Diagnostic>,
    paths: impl IntoIterator<Item = &'a str>,
) -> Vec<Diagnostic> {
    let paths = paths.into_iter().collect::<BTreeSet<_>>();
    read_operation_diagnostics(diagnostics)
        .into_iter()
        .filter(|diagnostic| {
            diagnostic
                .path
                .as_deref()
                .is_some_and(|path| paths.contains(path))
        })
        .collect()
}

fn is_config_health_diagnostic(diagnostic: &Diagnostic) -> bool {
    matches!(
        diagnostic.code.split('.').next(),
        Some("config" | "workspace" | "path" | "space" | "schema" | "taxonomy" | "view")
    )
}

fn unique_internal_non_self_reference_targets(
    source_path: &str,
    references: &[IndexReference],
) -> BTreeSet<String> {
    references
        .iter()
        .filter(|reference| {
            !is_external_target(&reference.target_path)
                && !reference.target_path.starts_with('#')
                && reference.target_path != source_path
        })
        .map(|reference| reference.target_path.clone())
        .collect()
}

fn workspace_health_finding_sort_key(
    finding: &WorkspaceHealthFinding,
) -> (String, WorkspaceHealthCategory, String, Option<String>) {
    (
        finding.path.clone(),
        finding.category,
        finding.message.clone(),
        finding.target.clone(),
    )
}

fn workspace_health_diagnostic(finding: &WorkspaceHealthFinding) -> Diagnostic {
    let diagnostic = match finding.severity {
        DiagnosticSeverity::Error => Diagnostic::error(
            workspace_health_diagnostic_code(finding.category),
            &finding.message,
        ),
        DiagnosticSeverity::Warning => Diagnostic::warning(
            workspace_health_diagnostic_code(finding.category),
            &finding.message,
        ),
        DiagnosticSeverity::Info => Diagnostic {
            severity: DiagnosticSeverity::Info,
            code: workspace_health_diagnostic_code(finding.category).to_string(),
            message: finding.message.clone(),
            path: None,
            location: None,
            actual: None,
            expected: None,
            instance_path: None,
            schema_path: None,
            keyword: None,
        },
    };

    let diagnostic = diagnostic.with_path(finding.path.clone());
    if let Some(target) = &finding.target {
        diagnostic.with_actual(target.clone())
    } else {
        diagnostic
    }
}

fn workspace_health_diagnostic_code(category: WorkspaceHealthCategory) -> &'static str {
    match category {
        WorkspaceHealthCategory::BrokenReference => "workspaceHealth.brokenReference",
        WorkspaceHealthCategory::AmbiguousReference => "workspaceHealth.ambiguousReference",
        WorkspaceHealthCategory::NoOutgoingReferences => "workspaceHealth.noOutgoingReferences",
        WorkspaceHealthCategory::NoBacklinks => "workspaceHealth.noBacklinks",
        WorkspaceHealthCategory::ConfigDiagnostic => "workspaceHealth.configDiagnostic",
    }
}

fn workspace_health_diagnostic_sort_key(diagnostic: &Diagnostic) -> (String, String, String) {
    (
        diagnostic.path.clone().unwrap_or_default(),
        diagnostic.code.clone(),
        diagnostic.message.clone(),
    )
}

fn inspect_entry(
    workspace: &FormaWorkspace,
    discovery: Discovery,
    path: &str,
) -> Result<InspectResult, OperationError> {
    let (space, kind, title, entry_summary, refs) = if let Some(entry) = discovery
        .index
        .entries
        .iter()
        .find(|entry| entry.path == path)
    {
        (
            Some(entry.space.clone()),
            entry.kind.clone(),
            entry.title.clone(),
            entry.summary.clone(),
            entry.refs.clone(),
        )
    } else if let Some(view) = discovery.index.views.iter().find(|view| view.path == path) {
        (
            None,
            Some("view".to_string()),
            view.title.clone(),
            None,
            Vec::new(),
        )
    } else {
        return Err(OperationError::EntryNotFound);
    };
    let source =
        fs::read_to_string(workspace.root.join(path)).map_err(|source| OperationError::Io {
            path: path.to_string(),
            source,
        })?;
    let document = FormaMarkdownDocument::parse(&source);
    let mut diagnostics =
        read_operation_diagnostics_for_paths(discovery.diagnostics, std::iter::once(path));
    diagnostics.extend(
        document
            .diagnostics
            .iter()
            .cloned()
            .map(|diagnostic| diagnostic.with_path(path.to_string())),
    );
    diagnostics.sort_by_key(|diagnostic| {
        (
            diagnostic.path.clone().unwrap_or_default(),
            diagnostic.code.clone(),
            diagnostic.message.clone(),
        )
    });
    let summary = DiagnosticSummary::from_diagnostics(&diagnostics);
    let guidelines = applicable_guidelines(
        &workspace.config,
        &workspace.model,
        space.as_deref().unwrap_or_default(),
    );

    Ok(InspectResult {
        schema_version: 1,
        operation: "inspect".to_string(),
        status: summary.status(),
        workspace: WorkspaceSummary {
            root: ".".to_string(),
            name: workspace.config.workspace.name.clone(),
            logo: None,
        },
        entry: InspectEntry {
            path: path.to_string(),
            space,
            guidelines,
            kind,
            title,
            summary: entry_summary,
            metadata: document
                .frontmatter
                .value
                .unwrap_or(Value::Mapping(Default::default())),
            headings: Vec::new(),
            refs,
            renderable: true,
        },
        summary,
        diagnostics,
    })
}

fn applicable_guidelines(
    config: &WorkspaceConfig,
    model: &ResolvedWorkspaceModel,
    space_id: &str,
) -> Vec<String> {
    let mut guidelines = Vec::new();
    for guideline in config.guidelines.iter().chain(
        model
            .content_group(space_id)
            .into_iter()
            .flat_map(|space| space.guidelines.iter()),
    ) {
        if !guidelines.contains(guideline) {
            guidelines.push(guideline.clone());
        }
    }
    guidelines
}

fn workspace_config_paths(workspace: &FormaWorkspace) -> BTreeSet<String> {
    workspace
        .config_sources
        .iter()
        .map(|source| source.path.clone())
        .collect()
}

fn validate_config_inspect_path(
    path: &str,
    sources: &[ConfigSourcePath],
) -> Result<String, OperationError> {
    let path = WorkspacePath::parse_cli(path)?;
    let path = path.as_str();
    let inspectable = sources.iter().any(|source| source.path == path);
    if inspectable {
        Ok(path.to_string())
    } else {
        Err(OperationError::ConfigPathNotInspectable(path.to_string()))
    }
}

fn inspect_config_value(
    root: &Path,
    path: Option<&str>,
    config: &crate::config::WorkspaceConfig,
) -> Result<Value, OperationError> {
    let Some(path) = path else {
        return Ok(
            serde_yml::to_value(config).unwrap_or_else(|_| Value::Mapping(Default::default()))
        );
    };
    let source = fs::read_to_string(root.join(path)).map_err(|source| OperationError::Io {
        path: path.to_string(),
        source,
    })?;
    if media_type_for_workspace_path(path) == Some("text/markdown") {
        return Ok(FormaMarkdownDocument::parse(&source)
            .frontmatter
            .value
            .unwrap_or(Value::Null));
    }
    serde_yml::from_str(&source).map_err(|source| OperationError::Io {
        path: path.to_string(),
        source: std::io::Error::new(std::io::ErrorKind::InvalidData, source),
    })
}

fn collect_workspace_files(workspace: &FormaWorkspace) -> Vec<WorkspaceFile> {
    let candidates = workspace
        .model
        .scan_plan()
        .content_patterns()
        .matching_files()
        .unwrap_or_default();
    collect_workspace_files_from_candidates(workspace, candidates)
}

fn collect_workspace_files_from_candidates(
    workspace: &FormaWorkspace,
    candidates: impl IntoIterator<Item = PathBuf>,
) -> Vec<WorkspaceFile> {
    let root = &workspace.root;
    let mut files = BTreeMap::<String, WorkspaceFile>::new();
    for path in candidates {
        if let Some(file) = workspace_file_from_path(root, path)
            .filter(|file| !crate::routes::is_reserved_document_source(&file.path))
        {
            files.insert(file.path.clone(), file);
        }
    }

    let known_paths = workspace
        .model
        .scan_plan()
        .control_paths()
        .iter()
        .chain(workspace.model.scan_plan().resource_paths())
        .cloned()
        .collect::<BTreeSet<_>>();
    let boundary = WorkspaceBoundary::new(root).ok();
    for path in known_paths {
        let workspace_path = WorkspacePath::parse_config(&path).ok();
        let candidate = root.join(&path);
        if boundary
            .as_ref()
            .zip(workspace_path.as_ref())
            .is_some_and(|(boundary, path)| boundary.resolve_existing_file(path).is_ok())
            && (path == FORMA_CONFIG_PATH || !crate::routes::is_reserved_document_source(&path))
            && let Some(file) = workspace_file_from_path(root, candidate)
        {
            files.insert(file.path.clone(), file);
        }
    }
    files.into_values().collect()
}

fn workspace_file_from_path(root: &Path, path: PathBuf) -> Option<WorkspaceFile> {
    let relative = workspace_relative_path(root, &path)?;
    let media_type = media_type_for_workspace_path(&relative)?;
    let kind = if matches!(relative.as_str(), FORMA_CONFIG_PATH) {
        WorkspaceFileKind::Config
    } else if media_type == "text/markdown" {
        WorkspaceFileKind::Markdown
    } else {
        WorkspaceFileKind::Resource
    };

    Some(WorkspaceFile {
        name: file_name_from_workspace_path(&relative),
        parent: parent_from_workspace_path(&relative),
        depth: relative.matches('/').count(),
        path: relative,
        kind,
        media_type: media_type.to_string(),
        features: features_for_media_type(kind, media_type),
        space: None,
        title: None,
        frontmatter: frontmatter_from_workspace_file(root, &path),
    })
}

pub fn media_type_for_workspace_path(path: &str) -> Option<&'static str> {
    let extension = path.rsplit_once('.')?.1.to_ascii_lowercase();
    match extension.as_str() {
        "md" | "mdx" => Some("text/markdown"),
        "yml" | "yaml" => Some("application/yaml"),
        "json" => Some("application/json"),
        "txt" => Some("text/plain"),
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "svg" => Some("image/svg+xml"),
        "mp3" => Some("audio/mpeg"),
        "wav" => Some("audio/wav"),
        "ogg" => Some("audio/ogg"),
        "mp4" => Some("video/mp4"),
        "webm" => Some("video/webm"),
        "mov" => Some("video/quicktime"),
        _ => None,
    }
}

pub fn is_raw_workspace_path_allowed(path: &str) -> bool {
    let normalized = path.to_ascii_lowercase();
    !crate::routes::is_reserved_document_source(&normalized)
}

pub fn is_public_workspace_path_allowed(root: impl AsRef<Path>, path: &str) -> bool {
    let root = root.as_ref();
    if !is_raw_workspace_path_allowed(path) {
        return false;
    }
    let Ok(sources) = config_source_paths(root) else {
        return false;
    };
    !sources
        .iter()
        .any(|source| source.path.eq_ignore_ascii_case(path))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SkillMetadata {
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    triggers: Vec<String>,
    order: Option<i64>,
    #[serde(default)]
    projection: SkillProjection,
}

fn builtin_skills(full: bool) -> Vec<SkillDetail> {
    let mut skills = embedded_docs()
        .expect("canonical embedded docs should parse")
        .into_iter()
        .filter_map(|doc| {
            let skill = doc.skill.clone()?;
            let source_path = format!("builtin:{}", skill.id);
            let source_ref = format!("docs:{}", doc.id);
            let content = skill_markdown_content(
                &source_ref,
                &skill.id,
                &skill.description,
                &doc.body,
                full,
                SkillProjection::Section,
            )
            .expect("canonical built-in skill section is validated at build time");
            Some(SkillDetail {
                id: skill.id,
                title: skill.title,
                description: skill.description,
                projection: SkillProjection::Section,
                source: SkillSource::BuiltIn,
                source_path: source_path.clone(),
                triggers: skill.triggers,
                order: skill.order,
                content,
            })
        })
        .collect::<Vec<_>>();
    // Documentation navigation order is independent of Agent workflow order.
    skills.sort_by(|a, b| {
        a.order
            .unwrap_or(i64::MAX)
            .cmp(&b.order.unwrap_or(i64::MAX))
            .then_with(|| a.id.cmp(&b.id))
    });
    skills
}

fn workspace_summary_from_config_or_fallback(config: Option<&WorkspaceConfig>) -> WorkspaceSummary {
    WorkspaceSummary {
        root: ".".to_string(),
        name: config
            .map(|config| config.workspace.name.clone())
            .unwrap_or_else(|| "Forma Workspace".to_string()),
        logo: None,
    }
}

fn workspace_skill_discovery_warning(error: OperationError) -> Diagnostic {
    Diagnostic::warning(
        "skills.workspaceUnavailable",
        "Workspace skills could not be discovered; built-in skills are still available.",
    )
    .with_actual(error.to_string())
}

fn configured_guideline_paths(config: &WorkspaceConfig) -> Vec<String> {
    let mut paths = Vec::new();
    for path in config.guidelines.iter().chain(
        config
            .spaces
            .values()
            .flat_map(|space| space.guidelines.iter()),
    ) {
        if !paths.contains(path) {
            paths.push(path.clone());
        }
    }
    paths
}

#[derive(Serialize)]
struct SkillMarkdownFrontmatter<'a> {
    name: &'a str,
    description: &'a str,
    metadata: SkillMarkdownMetadata<'a>,
}

#[derive(Serialize)]
struct SkillMarkdownMetadata<'a> {
    #[serde(rename = "forma-source-ref")]
    source_ref: &'a str,
}

fn skill_markdown_content(
    source_ref: &str,
    id: &str,
    description: &str,
    body: &str,
    full: bool,
    projection: SkillProjection,
) -> Option<String> {
    let body = body.trim_start_matches('\n').trim_end();
    let body = if full || projection == SkillProjection::Full {
        body
    } else {
        agent_skill_section(body)?
    };
    let frontmatter = serde_yml::to_string(&SkillMarkdownFrontmatter {
        name: id,
        description,
        metadata: SkillMarkdownMetadata { source_ref },
    })
    .expect("skill frontmatter should serialize");
    Some(format!("---\n{frontmatter}---\n\n{body}\n"))
}

fn agent_skill_section(body: &str) -> Option<&str> {
    let headings = top_level_markdown_headings(body);
    agent_section_with_heading(body, &headings, "Agent Skill")
        .or_else(|| agent_section_with_heading(body, &headings, "Agent Guidance"))
}

fn agent_section_with_heading<'a>(
    body: &'a str,
    headings: &[crate::markdown::FormaHeading],
    expected: &str,
) -> Option<&'a str> {
    let index = headings
        .iter()
        .position(|heading| heading.level == 2 && heading.text.trim() == expected)?;
    let start = headings[index].span?.start_byte;
    let end = headings[index + 1..]
        .iter()
        .find(|heading| heading.level <= 2)
        .and_then(|heading| heading.span)
        .map_or(body.len(), |span| span.start_byte);
    body.get(start..end).map(str::trim_end)
}

fn write_workspace_file(root: &Path, path: &str, content: &str) -> Result<(), OperationError> {
    let target = root.join(path);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|source| ConfigError::Write {
            path: parent.to_string_lossy().replace('\\', "/"),
            source,
        })?;
    }
    fs::write(&target, content).map_err(|source| ConfigError::Write {
        path: path.to_string(),
        source,
    })?;
    Ok(())
}

fn minimal_config_source(name: &str, language: &str, timezone: &str) -> String {
    format!(
        r#"---
schemaVersion: 1

workspace:
  name: "{name}"
  canonicalLanguage: "{language}"
  supportedLanguages:
    - "{language}"
  timezone: "{timezone}"

runtime:
  values:
    currentDateTime:
      kind: currentDateTime
    workspaceRoot:
      kind: workspaceRoot

imports:
  - ".forma/*.md"
  - ".forma/spaces/*.md"
  - ".forma/views/*.md"
  - ".forma/local/*.md"
---

# {name}

This file is the Forma workspace entry point. Its frontmatter defines the workspace configuration; this body is for Human and Agent-readable notes.
"#,
        name = yaml_double_quoted(name),
        language = yaml_double_quoted(language),
        timezone = yaml_double_quoted(timezone)
    )
}

fn yaml_double_quoted(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn forma_cli_runtime_skill_source() -> &'static str {
    r#"---
name: forma-cli
description: Use for Forma workspace bootstrap, content operations, and Agent-facing read workflows through the local `forma` binary.
---

# Forma CLI

Run `forma` commands from the target workspace root. If you cannot guarantee the current working directory, pass `--workspace <path>` explicitly.

Before Forma workspace or configuration work, load the built-in guide:

```sh
forma skills get forma-cli-core
```

Then inspect the workspace:

```sh
forma skills list --json
forma config summary --json
forma workspace health --json
```

Use the built-in guide and any workspace-projected skills before creating content groups, templates, views, guidelines, or shared Markdown content.
"#
}

fn collect_workspace_skills(
    root: &Path,
    config: &WorkspaceConfig,
    full: bool,
) -> (Vec<SkillDetail>, Vec<Diagnostic>) {
    let mut skills = Vec::new();
    let mut diagnostics = Vec::new();

    for source_path in configured_guideline_paths(config) {
        if media_type_for_workspace_path(&source_path) != Some("text/markdown") {
            continue;
        }
        let source_path = match WorkspacePath::parse_config(&source_path) {
            Ok(path) => path.as_str().to_string(),
            Err(error) => {
                diagnostics.push(
                    Diagnostic::error(
                        "skills.invalidSourcePath",
                        "Configured skill guideline must use a workspace-relative POSIX path.",
                    )
                    .with_path(source_path)
                    .with_actual(error.to_string()),
                );
                continue;
            }
        };
        let source = match fs::read_to_string(root.join(&source_path)) {
            Ok(source) => source,
            Err(error) => {
                diagnostics.push(
                    Diagnostic::warning(
                        "skills.guidelineReadFailed",
                        "Configured guideline could not be read for skill discovery.",
                    )
                    .with_path(source_path.clone())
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
                .map(|diagnostic| diagnostic.with_path(source_path.clone())),
        );
        let Some(frontmatter) = document.frontmatter.value.clone() else {
            continue;
        };
        let Some(skill_value) = skill_value_from_frontmatter(&frontmatter) else {
            continue;
        };
        let metadata = match serde_yml::from_value::<SkillMetadata>(skill_value) {
            Ok(metadata) => metadata,
            Err(error) => {
                diagnostics.push(
                    Diagnostic::error(
                        "skills.invalidMetadata",
                        "Guideline skill metadata is invalid.",
                    )
                    .with_path(source_path.clone())
                    .with_actual(error.to_string())
                    .with_expected(
                        "skill metadata may contain only id, title, description, triggers, order, and projection",
                    ),
                );
                continue;
            }
        };
        let (validation_diagnostics, invalid) =
            validate_workspace_skill_metadata(&source_path, &metadata, &document.body);
        diagnostics.extend(validation_diagnostics);
        if invalid {
            continue;
        }
        let source_ref = format!("workspace:{source_path}");
        let Some(content) = skill_markdown_content(
            &source_ref,
            &metadata.id,
            &metadata.description,
            &document.body,
            full,
            metadata.projection,
        ) else {
            diagnostics.push(
                Diagnostic::error(
                    "skills.projectionFailed",
                    "Validated Agent Skill section could not be projected.",
                )
                .with_path(source_path),
            );
            continue;
        };
        skills.push(SkillDetail {
            id: metadata.id,
            title: metadata.title,
            description: metadata.description,
            projection: metadata.projection,
            source: SkillSource::Guideline,
            source_path: source_path.clone(),
            triggers: metadata.triggers,
            order: metadata.order,
            content,
        });
    }

    skills.sort_by(|a, b| {
        a.order
            .unwrap_or(i64::MAX)
            .cmp(&b.order.unwrap_or(i64::MAX))
            .then_with(|| a.id.cmp(&b.id))
            .then_with(|| a.source_path.cmp(&b.source_path))
    });

    (skills, diagnostics)
}

pub(crate) fn workspace_skill_diagnostics(
    root: &Path,
    config: &WorkspaceConfig,
) -> Vec<Diagnostic> {
    let mut skills = builtin_skills(false);
    let (workspace_skills, mut diagnostics) = collect_workspace_skills(root, config, false);
    skills.extend(workspace_skills);
    diagnostics.extend(duplicate_skill_id_diagnostics(&skills));
    diagnostics
}

fn skill_value_from_frontmatter(frontmatter: &Value) -> Option<Value> {
    let Value::Mapping(mapping) = frontmatter else {
        return None;
    };
    mapping.get(Value::String("skill".to_string())).cloned()
}

// Keep this runtime contract aligned with build.rs and
// https://agentskills.io/specification.
const MAX_AGENT_SKILL_NAME_LENGTH: usize = 64;
const MAX_AGENT_SKILL_DESCRIPTION_LENGTH: usize = 1024;

fn agent_skill_name_error(name: &str) -> Option<String> {
    if name.trim().is_empty() {
        return Some("Skill id must not be empty.".to_string());
    }
    if name.len() > MAX_AGENT_SKILL_NAME_LENGTH {
        return Some(format!(
            "Skill id must not exceed {MAX_AGENT_SKILL_NAME_LENGTH} characters."
        ));
    }
    if name.starts_with('-') || name.ends_with('-') {
        return Some("Skill id must not start or end with a hyphen.".to_string());
    }
    if name.contains("--") {
        return Some("Skill id must not contain consecutive hyphens.".to_string());
    }
    if !name
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Some(
            "Skill id may contain only lowercase ASCII letters, numbers, and hyphens.".to_string(),
        );
    }
    None
}

fn agent_skill_description_error(description: &str) -> Option<String> {
    if description.trim().is_empty() {
        return Some("Skill description must not be empty.".to_string());
    }
    if description.chars().count() > MAX_AGENT_SKILL_DESCRIPTION_LENGTH {
        return Some(format!(
            "Skill description must not exceed {MAX_AGENT_SKILL_DESCRIPTION_LENGTH} characters."
        ));
    }
    None
}

fn heading_occurrences(body: &str, heading: &str) -> usize {
    top_level_markdown_headings(body)
        .iter()
        .filter(|candidate| candidate.level == 2 && candidate.text.trim() == heading)
        .count()
}

fn validate_workspace_skill_metadata(
    source_path: &str,
    metadata: &SkillMetadata,
    body: &str,
) -> (Vec<Diagnostic>, bool) {
    let mut diagnostics = Vec::new();
    let mut invalid = false;

    if let Some(message) = agent_skill_name_error(&metadata.id) {
        diagnostics.push(
            Diagnostic::error("skills.invalidId", message)
                .with_path(source_path.to_string())
                .with_actual(metadata.id.clone())
                .with_expected(
                    "1-64 lowercase ASCII letters, numbers, or hyphens without edge or repeated hyphens",
                ),
        );
        invalid = true;
    }
    if metadata.title.trim().is_empty() {
        diagnostics.push(
            Diagnostic::error("skills.invalidTitle", "Skill title must not be empty.")
                .with_path(source_path.to_string()),
        );
        invalid = true;
    }
    if let Some(message) = agent_skill_description_error(&metadata.description) {
        diagnostics.push(
            Diagnostic::error("skills.invalidDescription", message)
                .with_path(source_path.to_string())
                .with_actual(format!(
                    "{} characters",
                    metadata.description.chars().count()
                )),
        );
        invalid = true;
    }

    let mut seen_triggers = BTreeSet::new();
    for trigger in &metadata.triggers {
        let trigger = trigger.trim();
        if trigger.is_empty() {
            diagnostics.push(
                Diagnostic::error("skills.invalidTrigger", "Skill trigger must not be empty.")
                    .with_path(source_path.to_string()),
            );
            invalid = true;
        } else if !seen_triggers.insert(trigger) {
            diagnostics.push(
                Diagnostic::error(
                    "skills.duplicateTrigger",
                    "Skill triggers must be unique within a guideline.",
                )
                .with_path(source_path.to_string())
                .with_actual(trigger.to_string()),
            );
            invalid = true;
        }
    }

    if metadata.projection != SkillProjection::Section {
        return (diagnostics, invalid);
    }

    let agent_skill_sections = heading_occurrences(body, "Agent Skill");
    let legacy_sections = heading_occurrences(body, "Agent Guidance");
    match (agent_skill_sections, legacy_sections) {
        (1, 0) => {}
        (0, 1) => diagnostics.push(
            Diagnostic::warning(
                "skills.legacyAgentGuidance",
                "Rename `## Agent Guidance` to `## Agent Skill`.",
            )
            .with_path(source_path.to_string()),
        ),
        (0, 0) => {
            diagnostics.push(
                Diagnostic::error(
                    "skills.agentSkillSectionMissing",
                    "Section-projected skills require exactly one `## Agent Skill` section.",
                )
                .with_path(source_path.to_string())
                .with_expected(
                    "add `## Agent Skill` or set `skill.projection: full` intentionally",
                ),
            );
            invalid = true;
        }
        _ => {
            diagnostics.push(
                Diagnostic::error(
                    "skills.ambiguousProjection",
                    "Section-projected skills must have exactly one Agent Skill section.",
                )
                .with_path(source_path.to_string())
                .with_actual(format!(
                    "{agent_skill_sections} `## Agent Skill`, {legacy_sections} legacy `## Agent Guidance`"
                )),
            );
            invalid = true;
        }
    }

    (diagnostics, invalid)
}

fn duplicate_skill_id_diagnostics(skills: &[SkillDetail]) -> Vec<Diagnostic> {
    let mut seen: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for skill in skills {
        seen.entry(skill.id.as_str())
            .or_default()
            .push(skill.source_path.as_str());
    }
    seen.into_iter()
        .filter(|(_, paths)| paths.len() > 1)
        .map(|(id, paths)| {
            Diagnostic::error("skills.duplicateId", "Skill id must be unique.")
                .with_expected(format!("unique skill id `{id}`"))
                .with_actual(paths.join(", "))
        })
        .collect()
}

fn workspace_relative_path(root: &Path, path: &Path) -> Option<String> {
    path.strip_prefix(root)
        .ok()
        .map(|path| path.to_string_lossy().replace('\\', "/"))
}

fn features_for_media_type(kind: WorkspaceFileKind, media_type: &str) -> Vec<WorkspaceFileFeature> {
    match kind {
        WorkspaceFileKind::Content => vec![
            WorkspaceFileFeature::RenderMarkdown,
            WorkspaceFileFeature::RenderSource,
        ],
        WorkspaceFileKind::View => vec![
            WorkspaceFileFeature::RenderView,
            WorkspaceFileFeature::RenderSource,
        ],
        WorkspaceFileKind::Template | WorkspaceFileKind::Markdown | WorkspaceFileKind::Config => {
            vec![WorkspaceFileFeature::RenderSource]
        }
        WorkspaceFileKind::Resource
            if media_type.starts_with("image/")
                || media_type.starts_with("audio/")
                || media_type.starts_with("video/") =>
        {
            vec![WorkspaceFileFeature::PreviewMedia]
        }
        WorkspaceFileKind::Resource
            if media_type.starts_with("text/") || media_type == "application/json" =>
        {
            vec![WorkspaceFileFeature::RenderSource]
        }
        WorkspaceFileKind::Resource => Vec::new(),
    }
}

fn frontmatter_from_workspace_file(root: &Path, path: &Path) -> Option<Value> {
    let relative = path.strip_prefix(root).ok()?.to_string_lossy();
    if media_type_for_workspace_path(&relative) != Some("text/markdown") {
        return None;
    }
    let source = fs::read_to_string(path).ok()?;
    FormaMarkdownDocument::parse(&source).frontmatter.value
}

fn file_name_from_workspace_path(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

fn parent_from_workspace_path(path: &str) -> String {
    path.rsplit_once('/')
        .map(|(parent, _)| parent.to_string())
        .unwrap_or_default()
}

pub(crate) fn normalize_entry_path(path: &str) -> Result<String, OperationError> {
    let normalized = WorkspacePath::parse_cli(path)?;
    let value = normalized.as_str();
    if value.ends_with(".md") || value.ends_with(".mdx") {
        Ok(value.to_string())
    } else {
        Ok(format!("{value}.md"))
    }
}

pub fn detect_environment_timezone() -> String {
    if let Ok(value) = std::env::var("TZ")
        && !value.trim().is_empty()
    {
        return value;
    }
    if let Ok(target) = fs::read_link("/etc/localtime") {
        let target = target.to_string_lossy();
        if let Some((_, zone)) = target.split_once("zoneinfo/") {
            return zone.to_string();
        }
    }
    "UTC".to_string()
}

pub fn operation_error_diagnostic(error: OperationError) -> Diagnostic {
    match error {
        OperationError::Docs(error) => Diagnostic::error(
            "docs.invalidEmbeddedDocument",
            "Built-in documentation could not be loaded.",
        )
        .with_actual(error.to_string()),
        OperationError::Config(error) => config_error_diagnostic(error),
        OperationError::SpaceNotFound(space) => {
            Diagnostic::error("space.notFound", format!("Space `{space}` was not found."))
        }
        OperationError::ContentGroupNotFound(group) => Diagnostic::error(
            "contentGroup.notFound",
            format!("Content group `{group}` was not found."),
        )
        .with_actual(group),
        OperationError::CreateNotConfigured(space) => Diagnostic::error(
            "create.notConfigured",
            format!("Space `{space}` does not define create behavior."),
        ),
        OperationError::InvalidInput(input) => {
            Diagnostic::error("operation.inputInvalid", "Operation input is invalid.")
                .with_actual(input)
        }
        OperationError::Blocked(diagnostic) => *diagnostic,
        OperationError::InvalidPath(error) => Diagnostic::error(
            "path.invalid",
            "Workspace-relative path parameter is invalid.",
        )
        .with_actual(error.to_string()),
        OperationError::Boundary(error) => Diagnostic::error(
            "path.boundaryViolation",
            "Workspace path violates the filesystem boundary.",
        )
        .with_actual(error.to_string()),
        OperationError::ConfigPathNotInspectable(path) => Diagnostic::error(
            "config.pathNotInspectable",
            "Configuration inspect path must reference a known configuration source.",
        )
        .with_path(path),
        OperationError::EntryNotFound => {
            Diagnostic::error("entry.notFound", "Entry was not found.")
        }
        OperationError::EntryAmbiguous => {
            Diagnostic::error("entry.ambiguous", "Entry locator matched multiple files.")
        }
        OperationError::ViewNotFound(view) => {
            Diagnostic::error("view.notFound", "View was not found.").with_actual(view)
        }
        OperationError::ViewAmbiguous(view) => {
            Diagnostic::error("view.ambiguous", "View locator matched multiple files.")
                .with_actual(view)
        }
        OperationError::PathConflict(path) => {
            Diagnostic::error("create.pathConflict", "Target path already exists.").with_path(path)
        }
        OperationError::Io { path, source } => {
            Diagnostic::error("file.writeFailed", "File operation failed.")
                .with_path(path)
                .with_actual(source.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    use serde_yml::Value;

    use super::{
        CreateInputSource, DiagnosticSeverity, ManagedDocumentKind, OperationError,
        SkillProjection, SkillSource, WorkspaceFileFeature, WorkspaceHealthCategory,
        WorkspaceSession, WorkspaceSnapshot, agent_skill_description_error, agent_skill_name_error,
        build_workspace_health_result, create_entry, create_preview,
        dashboard_entry_summary_from_file, docs_get, docs_list, inspect_config,
        inspect_entry_by_path, is_public_workspace_path_allowed, is_raw_workspace_path_allowed,
        list_file_references, list_files, resolve_reference, skills_get, skills_list,
        workspace_dashboard, workspace_explorer, workspace_explorer_entries,
        workspace_file_from_path, workspace_health,
    };
    use crate::boundary::WorkspaceBoundaryError;
    use crate::config::load_workspace;
    use crate::{
        Diagnostic, FormaMarkdownDocument, IndexEntry, OperationStatus, ReferenceIntent,
        WorkspaceFileKind,
    };

    const FIXTURE_VIEWS_DIR: &str = ".forma/views";

    fn copy_starter_workspace(root: &Path) {
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("examples/getting-started-workspace");
        copy_dir_recursive(&source, root);
        remove_guideline_references(root);
        clear_starter_content(root);
    }

    fn copy_dir_recursive(source: &Path, target: &Path) {
        fs::create_dir_all(target).unwrap();
        for entry in fs::read_dir(source).unwrap() {
            let entry = entry.unwrap();
            let source_path = entry.path();
            let target_path = target.join(entry.file_name());
            if source_path.is_dir() {
                copy_dir_recursive(&source_path, &target_path);
            } else {
                fs::copy(&source_path, &target_path).unwrap();
            }
        }
    }

    fn clear_starter_content(root: &Path) {
        for directory in ["notes", "tasks", "members", "guidelines"] {
            let path = root.join(directory);
            if path.exists() {
                fs::remove_dir_all(&path).unwrap();
            }
            fs::create_dir_all(path).unwrap();
        }
    }

    fn remove_guideline_references(root: &Path) {
        let config_path = root.join(".forma.md");
        let config = fs::read_to_string(&config_path).unwrap();
        fs::write(
            &config_path,
            config.replace(
                "\nguidelines:\n  - \"guidelines/workspace-operations.md\"\n  - \"guidelines/task-selection.md\"\n",
                "\n",
            ),
        )
        .unwrap();

        let tasks_path = root.join(".forma/spaces/tasks.md");
        let tasks = fs::read_to_string(&tasks_path).unwrap();
        fs::write(
            &tasks_path,
            tasks.replace(
                "guidelines:\n  - \"guidelines/workspace-operations.md\"\n",
                "",
            ),
        )
        .unwrap();
    }

    fn write_config(root: &Path, yaml: impl AsRef<str>) {
        fs::write(
            root.join(".forma.md"),
            format!("---\n{}---\n\n# Forma Workspace\n", yaml.as_ref()),
        )
        .unwrap();
    }

    #[test]
    fn config_inspect_returns_effective_config_sources_and_diagnostics() {
        let root = fixture_root("config-inspect");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);

        let result = inspect_config(&root, None).unwrap();

        assert_eq!(result.operation, "config.inspect");
        assert_eq!(result.status, OperationStatus::Passed);
        assert_eq!(
            result.workspace.name,
            "Choral Forma Getting Started Workspace"
        );
        assert_eq!(
            result.config["workspace"]["timezone"],
            Value::String("UTC".to_string())
        );
        assert!(
            result
                .sources
                .iter()
                .any(|source| source.path == ".forma.md" && source.present)
        );
        assert!(result.sources.iter().all(|source| source.present));
        assert_eq!(
            result.source_patterns,
            vec![
                ".forma/local/*.md".to_string(),
                ".forma/spaces/*.md".to_string(),
                ".forma/views/*.md".to_string(),
            ]
        );

        let narrowed = inspect_config(&root, Some(".forma.md")).unwrap();
        assert_eq!(
            narrowed.config["workspace"]["name"],
            Value::String("Choral Forma Getting Started Workspace".to_string())
        );
        assert!(narrowed.config.get("imports").is_some());

        fs::write(root.join("notes.yml"), "secret: value").unwrap();
        assert!(matches!(
            inspect_config(&root, Some("notes.yml")),
            Err(OperationError::ConfigPathNotInspectable(path)) if path == "notes.yml"
        ));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn inspect_by_path_returns_view_metadata_without_requiring_a_content_mount() {
        let root = fixture_root("inspect-view-metadata");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        let view_path = root.join(".forma/views/recent.md");
        let source = fs::read_to_string(&view_path).unwrap();
        fs::write(&view_path, source.replace("\n<!-- forma:content -->", "")).unwrap();

        let result = inspect_entry_by_path(&root, ".forma/views/recent.md").unwrap();

        assert_eq!(result.entry.kind.as_deref(), Some("view"));
        assert_eq!(result.entry.space, None);
        assert_eq!(result.entry.path, ".forma/views/recent.md");
        assert_eq!(
            result.entry.metadata["kind"],
            Value::String("view".to_string())
        );
    }

    #[test]
    fn config_inspect_returns_all_space_include_patterns() {
        let root = fixture_root("config-inspect-space-include-patterns");
        fs::create_dir_all(root.join(".forma/spaces")).unwrap();
        write_config(
            &root,
            r#"schemaVersion: 1
workspace:
  name: Include Pattern Inspect
  canonicalLanguage: en
  supportedLanguages:
    - en
  timezone: UTC
imports:
  - .forma/spaces/*.md
"#,
        );
        fs::write(
            root.join(".forma/spaces/notes.md"),
            r#"---
schemaVersion: 1
kind: term
taxonomy: spaces
title: Notes
include:
  - notes/**/*.md
  - research/**/*.md
schema:
  type: object
  fields:
    title:
      type: string
---

# Notes
"#,
        )
        .unwrap();

        let result = inspect_config(&root, None).unwrap();

        assert_eq!(
            result.config["spaces"]["notes"]["include"],
            Value::String("notes/**/*.md".to_string())
        );
        assert_eq!(
            result.config["spaces"]["notes"]["includePatterns"],
            Value::Sequence(vec![
                Value::String("notes/**/*.md".to_string()),
                Value::String("research/**/*.md".to_string()),
            ])
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn skills_get_builtin_cli_core_without_workspace_config() {
        let root = fixture_root("skills-builtin-no-config");
        fs::create_dir_all(&root).unwrap();

        let result = skills_get(&root, "forma-cli-core", false).unwrap();

        assert_eq!(result.status, OperationStatus::Passed);
        let skill = result.skill.expect("built-in skill should be returned");
        assert_eq!(skill.id, "forma-cli-core");
        assert_eq!(skill.projection, SkillProjection::Section);
        assert_eq!(skill.source, SkillSource::BuiltIn);
        assert_eq!(skill.source_path, "builtin:forma-cli-core");
        let frontmatter = FormaMarkdownDocument::parse(&skill.content)
            .frontmatter
            .value
            .expect("generated skill frontmatter");
        assert_eq!(
            frontmatter["metadata"]["forma-source-ref"],
            Value::String("docs:agents.forma-cli-core".to_string())
        );
        assert!(frontmatter["source"].is_null());
        assert!(skill.content.contains("## Agent Skill"));
        assert!(
            skill
                .content
                .contains("Run `forma` commands from the target workspace root")
        );
        assert!(!skill.content.contains("## Reference"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn skills_get_builtin_cli_core_with_malformed_workspace_config() {
        let root = fixture_root("skills-builtin-malformed-config");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join(".forma.md"), "---\nschemaVersion: [\n---\n").unwrap();

        let result = skills_get(&root, "forma-cli-core", false).unwrap();

        assert_eq!(result.status, OperationStatus::Passed);
        let skill = result.skill.expect("built-in skill should be returned");
        assert_eq!(skill.id, "forma-cli-core");
        assert_eq!(skill.source, SkillSource::BuiltIn);
        assert!(skill.content.contains("## Agent Skill"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn builtin_skills_project_complete_agent_guidance() {
        let root = fixture_root("skills-builtin-workspace-authoring");
        fs::create_dir_all(&root).unwrap();

        let docs = docs_list().unwrap().docs;
        assert!(docs.iter().any(|doc| doc.skill.is_some()));
        for doc in docs {
            let Some(metadata) = doc.skill else {
                continue;
            };
            let result = skills_get(&root, &metadata.id, false).unwrap();
            assert_eq!(result.status, OperationStatus::Passed, "{}", metadata.id);
            let skill = result.skill.expect("built-in skill should be returned");
            assert_eq!(skill.id, metadata.id);
            assert_eq!(skill.source, SkillSource::BuiltIn);
            assert_eq!(skill.projection, SkillProjection::Section);

            let source = docs_get(&doc.id).unwrap().doc.unwrap().body;
            let (_, section) = source.split_once("\n## Agent Skill\n").unwrap();
            let section = section
                .split_once("\n## ")
                .map_or(section, |(body, _)| body);
            let (_, projected) = skill.content.split_once("\n## Agent Skill\n").unwrap();
            assert_eq!(projected.trim_end(), section.trim_end(), "{}", skill.id);
            assert!(
                projected.contains("### Completion Criteria"),
                "{}",
                skill.id
            );
        }

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn skills_list_discovers_skill_metadata_from_configured_guidelines() {
        let root = fixture_root("skills-list");
        fs::create_dir_all(root.join("knowledge/guidelines")).unwrap();
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Content\n  canonicalLanguage: en\n  supportedLanguages: [en]\n  timezone: UTC\nguidelines:\n  - knowledge/guidelines/authoring.md\n",
        );
        fs::write(
            root.join("knowledge/guidelines/authoring.md"),
            "---\ntitle: Content Capture\nskill:\n  id: markdown-authoring\n  title: Agent Markdown Authoring\n  description: Use for Markdown edits.\n  triggers:\n    - create shared content\n  order: 20\n---\n\n# Content Capture\n\n## Agent Skill\n\nFollow the workflow.\n",
        )
        .unwrap();

        let result = skills_list(&root).unwrap();

        assert_eq!(result.status, OperationStatus::Passed);
        assert!(
            result
                .skills
                .iter()
                .any(|skill| skill.id == "forma-cli-core")
        );
        let skill = result
            .skills
            .iter()
            .find(|skill| skill.id == "markdown-authoring")
            .expect("workspace skill should be discovered");
        assert_eq!(skill.projection, SkillProjection::Section);
        assert_eq!(skill.source, SkillSource::Guideline);
        assert_eq!(skill.source_path, "knowledge/guidelines/authoring.md");

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn skills_list_returns_builtin_skills_when_workspace_config_is_missing() {
        let root = fixture_root("skills-list-no-config");
        fs::create_dir_all(&root).unwrap();

        let result = skills_list(&root).unwrap();

        assert_eq!(result.status, OperationStatus::Warning);
        assert!(
            result
                .skills
                .iter()
                .any(|skill| skill.id == "forma-cli-core")
        );
        for id in [
            "forma-workspace-design",
            "forma-workspace-bootstrap",
            "forma-workspace-maintenance",
            "forma-workspace-troubleshooting",
        ] {
            assert!(
                result.skills.iter().any(|skill| skill.id == id),
                "missing {id}"
            );
        }
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "skills.workspaceUnavailable")
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn docs_operations_are_available_without_workspace_config() {
        let root = fixture_root("docs-no-config");
        fs::create_dir_all(&root).unwrap();

        let list = docs_list().unwrap();
        assert_eq!(list.status, OperationStatus::Passed);
        assert!(list.docs.iter().any(|doc| doc.id == "cli.docs"));
        assert!(
            list.docs
                .iter()
                .any(|doc| doc.id == "agents.workspace-troubleshooting")
        );

        let get = docs_get("agents.workspace-troubleshooting").unwrap();
        assert_eq!(get.status, OperationStatus::Passed);
        assert!(
            get.doc
                .expect("canonical doc should be returned")
                .body
                .contains("## Agent Skill")
        );

        let missing = docs_get("missing.topic").unwrap();
        assert_eq!(missing.status, OperationStatus::Failed);
        assert!(
            missing
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "docs.notFound")
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn skills_list_keeps_builtins_when_configured_guideline_is_missing() {
        let root = fixture_root("skills-list-missing-guideline");
        fs::create_dir_all(&root).unwrap();
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Content\n  canonicalLanguage: en\n  supportedLanguages: [en]\n  timezone: UTC\nguidelines:\n  - knowledge/guidelines/missing.md\n",
        );

        let result = skills_list(&root).unwrap();

        assert_eq!(result.status, OperationStatus::Warning);
        assert!(
            result
                .skills
                .iter()
                .any(|skill| skill.id == "forma-cli-core")
        );
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "skills.guidelineReadFailed")
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn skills_list_reports_invalid_skill_metadata() {
        let root = fixture_root("skills-list-invalid-metadata");
        fs::create_dir_all(root.join("knowledge/guidelines")).unwrap();
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Content\n  canonicalLanguage: en\n  supportedLanguages: [en]\n  timezone: UTC\nguidelines:\n  - knowledge/guidelines/invalid.md\n",
        );
        fs::write(
            root.join("knowledge/guidelines/invalid.md"),
            "---\nskill:\n  title: Missing Id\n---\n\n# Invalid\n",
        )
        .unwrap();

        let result = skills_list(&root).unwrap();

        assert_eq!(result.status, OperationStatus::Failed);
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "skills.invalidMetadata")
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn skills_list_fails_when_workspace_reuses_builtin_id() {
        let root = fixture_root("skills-duplicate-builtin");
        fs::create_dir_all(root.join("knowledge/guidelines")).unwrap();
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Content\n  canonicalLanguage: en\n  supportedLanguages: [en]\n  timezone: UTC\nguidelines:\n  - knowledge/guidelines/core.md\n",
        );
        fs::write(
            root.join("knowledge/guidelines/core.md"),
            "---\nskill:\n  id: forma-cli-core\n  title: Bad Override\n  description: Should not override built-in.\n  projection: full\n---\n\n# Bad\n",
        )
        .unwrap();

        let result = skills_list(&root).unwrap();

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
    fn skills_get_builtin_fails_when_workspace_reuses_builtin_id() {
        let root = fixture_root("skills-get-duplicate-builtin");
        fs::create_dir_all(root.join("knowledge/guidelines")).unwrap();
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Content\n  canonicalLanguage: en\n  supportedLanguages: [en]\n  timezone: UTC\nguidelines:\n  - knowledge/guidelines/core.md\n",
        );
        fs::write(
            root.join("knowledge/guidelines/core.md"),
            "---\nskill:\n  id: forma-cli-core\n  title: Bad Override\n  description: Should not override built-in.\n  projection: full\n---\n\n# Bad\n",
        )
        .unwrap();

        let result = skills_get(&root, "forma-cli-core", false).unwrap();

        assert_eq!(result.status, OperationStatus::Failed);
        assert!(result.skill.is_none());
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "skills.duplicateId")
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn skills_get_builtin_ignores_unrelated_workspace_skill_diagnostics() {
        let root = fixture_root("skills-get-builtin-ignores-unrelated-diagnostics");
        fs::create_dir_all(root.join("knowledge/guidelines")).unwrap();
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Content\n  canonicalLanguage: en\n  supportedLanguages: [en]\n  timezone: UTC\nguidelines:\n  - knowledge/guidelines/invalid.md\n",
        );
        fs::write(
            root.join("knowledge/guidelines/invalid.md"),
            "---\nskill:\n  id: unrelated-invalid\n  title: Unrelated Invalid\n  description: This metadata has an intentional typo.\n  projecton: full\n---\n\n# Invalid\n",
        )
        .unwrap();

        let result = skills_get(&root, "forma-cli-core", false).unwrap();

        assert_eq!(result.status, OperationStatus::Passed);
        assert_eq!(
            result
                .skill
                .expect("built-in skill should remain available")
                .id,
            "forma-cli-core"
        );
        assert!(result.diagnostics.is_empty());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn skills_get_returns_markdown_content_for_workspace_skill() {
        let root = fixture_root("skills-get");
        fs::create_dir_all(root.join("knowledge/guidelines")).unwrap();
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Content\n  canonicalLanguage: en\n  supportedLanguages: [en]\n  timezone: UTC\nguidelines:\n  - knowledge/guidelines/authoring.md\n",
        );
        fs::write(
            root.join("knowledge/guidelines/authoring.md"),
            "---\nskill:\n  id: markdown-authoring\n  title: Agent Markdown Authoring\n  description: Use for Markdown edits.\n---\n\n# Content Capture\n\n## Purpose\n\nHuman-facing background.\n\n## Agent Skill\n\nFollow the workflow.\n\n### Details\n\nKeep agent details.\n\n## Reference\n\nFull reference material.\n",
        )
        .unwrap();

        let result = skills_get(&root, "markdown-authoring", false).unwrap();

        assert_eq!(result.status, OperationStatus::Passed);
        let skill = result.skill.unwrap();
        assert_eq!(skill.source, SkillSource::Guideline);
        let frontmatter = FormaMarkdownDocument::parse(&skill.content)
            .frontmatter
            .value
            .expect("generated skill frontmatter");
        assert!(skill.content.contains("name: markdown-authoring"));
        assert!(
            skill
                .content
                .contains("description: Use for Markdown edits.")
        );
        assert_eq!(
            frontmatter["metadata"]["forma-source-ref"],
            Value::String("workspace:knowledge/guidelines/authoring.md".to_string())
        );
        assert!(frontmatter["source"].is_null());
        assert!(skill.content.contains("## Agent Skill"));
        assert!(skill.content.contains("Follow the workflow."));
        assert!(skill.content.contains("Keep agent details."));
        assert!(!skill.content.contains("Human-facing background."));
        assert!(!skill.content.contains("Full reference material."));

        let full_result = skills_get(&root, "markdown-authoring", true).unwrap();
        let full_skill = full_result.skill.unwrap();
        let full_frontmatter = FormaMarkdownDocument::parse(&full_skill.content)
            .frontmatter
            .value
            .expect("generated full skill frontmatter");
        assert_eq!(
            full_frontmatter["metadata"]["forma-source-ref"],
            Value::String("workspace:knowledge/guidelines/authoring.md".to_string())
        );
        assert!(full_skill.content.contains("Human-facing background."));
        assert!(full_skill.content.contains("Full reference material."));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn skills_get_uses_markdown_structure_for_section_projection() {
        let root = fixture_root("skills-get-structured-section");
        fs::create_dir_all(root.join("knowledge/guidelines")).unwrap();
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Content\n  canonicalLanguage: en\n  supportedLanguages: [en]\n  timezone: UTC\nguidelines:\n  - knowledge/guidelines/structured.md\n",
        );
        fs::write(
            root.join("knowledge/guidelines/structured.md"),
            r#"---
skill:
  id: structured-skill
  title: Structured Skill
  description: Project only the real Agent Skill section.
---

# Structured Skill

```md
## Agent Skill

Decoy before the real section.
```

## Agent Skill ##

Keep the real instructions.

```md
# Not a section boundary
## Reference
```

Keep content after fenced headings.

## Reference

Exclude the real reference section.
"#,
        )
        .unwrap();

        let result = skills_get(&root, "structured-skill", false).unwrap();

        assert_eq!(result.status, OperationStatus::Passed);
        let content = result.skill.expect("structured skill").content;
        assert!(content.contains("## Agent Skill ##"));
        assert!(content.contains("Keep the real instructions."));
        assert!(content.contains("Keep content after fenced headings."));
        assert!(!content.contains("Decoy before the real section."));
        assert!(!content.contains("Exclude the real reference section."));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn skills_get_ignores_agent_skill_headings_inside_tilde_fences() {
        let root = fixture_root("skills-get-tilde-fence-section");
        fs::create_dir_all(root.join("knowledge/guidelines")).unwrap();
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Content\n  canonicalLanguage: en\n  supportedLanguages: [en]\n  timezone: UTC\nguidelines:\n  - knowledge/guidelines/tilde.md\n",
        );
        fs::write(
            root.join("knowledge/guidelines/tilde.md"),
            r#"---
skill:
  id: tilde-fence-skill
  title: Tilde Fence Skill
  description: Project one real Agent Skill section after a tilde fence.
---

# Tilde Fence Skill

~~~markdown
## Agent Skill

This is a fenced decoy.
~~~

## Agent Skill

Keep the real instructions.

## Reference

Exclude this reference.
"#,
        )
        .unwrap();

        let result = skills_get(&root, "tilde-fence-skill", false).unwrap();

        assert_eq!(result.status, OperationStatus::Passed);
        let content = result.skill.expect("tilde fence skill").content;
        assert!(content.contains("Keep the real instructions."));
        assert!(!content.contains("This is a fenced decoy."));
        assert!(!content.contains("Exclude this reference."));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn agent_skill_name_validation_matches_the_portable_contract() {
        assert!(agent_skill_name_error("a").is_none());
        assert!(agent_skill_name_error(&"a".repeat(64)).is_none());
        for invalid in [
            "",
            "UPPERCASE",
            "contains space",
            "contains_underscore",
            "-leading",
            "trailing-",
            "double--hyphen",
        ] {
            assert!(
                agent_skill_name_error(invalid).is_some(),
                "{invalid:?} should be rejected"
            );
        }
        assert!(agent_skill_name_error(&"a".repeat(65)).is_some());
    }

    #[test]
    fn agent_skill_description_validation_matches_the_portable_contract() {
        assert!(agent_skill_description_error("a").is_none());
        assert!(agent_skill_description_error(&"a".repeat(1024)).is_none());
        assert!(agent_skill_description_error("").is_some());
        assert!(agent_skill_description_error("   ").is_some());
        assert!(agent_skill_description_error(&"a".repeat(1025)).is_some());
    }

    #[test]
    fn skills_list_rejects_unknown_metadata_and_long_description() {
        let root = fixture_root("skills-list-strict-contract");
        fs::create_dir_all(root.join("knowledge/guidelines")).unwrap();
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Content\n  canonicalLanguage: en\n  supportedLanguages: [en]\n  timezone: UTC\nguidelines:\n  - knowledge/guidelines/unknown.md\n  - knowledge/guidelines/long.md\n",
        );
        fs::write(
            root.join("knowledge/guidelines/unknown.md"),
            "---\nskill:\n  id: unknown-field\n  title: Unknown Field\n  description: Reject misspelled metadata.\n  projecton: full\n---\n\n# Unknown\n",
        )
        .unwrap();
        fs::write(
            root.join("knowledge/guidelines/long.md"),
            format!(
                "---\nskill:\n  id: long-description\n  title: Long Description\n  description: '{}'\n  projection: full\n---\n\n# Long\n",
                "a".repeat(1025)
            ),
        )
        .unwrap();

        let result = skills_list(&root).unwrap();

        assert_eq!(result.status, OperationStatus::Failed);
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "skills.invalidMetadata")
        );
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "skills.invalidDescription")
        );
        assert!(result.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == "skills.invalidMetadata"
                && diagnostic.expected.as_deref()
                    == Some(
                        "skill metadata may contain only id, title, description, triggers, order, and projection",
                    )
        }));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn skills_list_allows_omitted_triggers_but_rejects_invalid_declared_triggers() {
        let root = fixture_root("skills-list-trigger-contract");
        fs::create_dir_all(root.join("knowledge/guidelines")).unwrap();
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Content\n  canonicalLanguage: en\n  supportedLanguages: [en]\n  timezone: UTC\nguidelines:\n  - knowledge/guidelines/invalid-triggers.md\n",
        );
        fs::write(
            root.join("knowledge/guidelines/invalid-triggers.md"),
            "---\nskill:\n  id: invalid-triggers\n  title: Invalid Triggers\n  description: Reject invalid declared triggers.\n  triggers:\n    - ''\n    - duplicate\n    - duplicate\n  projection: full\n---\n\n# Invalid Triggers\n",
        )
        .unwrap();

        let result = skills_list(&root).unwrap();

        assert_eq!(result.status, OperationStatus::Failed);
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "skills.invalidTrigger")
        );
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "skills.duplicateTrigger")
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn skills_get_rejects_section_projection_without_agent_skill_section() {
        let root = fixture_root("skills-get-without-agent-section");
        fs::create_dir_all(root.join("knowledge/guidelines")).unwrap();
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Content\n  canonicalLanguage: en\n  supportedLanguages: [en]\n  timezone: UTC\nguidelines:\n  - knowledge/guidelines/authoring.md\n",
        );
        fs::write(
            root.join("knowledge/guidelines/authoring.md"),
            "---\nskill:\n  id: markdown-authoring\n  title: Agent Markdown Authoring\n  description: Use for Markdown edits.\n---\n\n# Content Capture\n\n## Purpose\n\nLegacy guideline body.\n",
        )
        .unwrap();

        let result = skills_get(&root, "markdown-authoring", false).unwrap();

        assert_eq!(result.status, OperationStatus::Failed);
        assert!(result.skill.is_none());
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "skills.agentSkillSectionMissing")
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn skills_get_projects_full_guideline_only_when_declared() {
        let root = fixture_root("skills-get-full-projection");
        fs::create_dir_all(root.join("knowledge/guidelines")).unwrap();
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Content\n  canonicalLanguage: en\n  supportedLanguages: [en]\n  timezone: UTC\nguidelines:\n  - knowledge/guidelines/reference.md\n",
        );
        fs::write(
            root.join("knowledge/guidelines/reference.md"),
            "---\nskill:\n  id: workspace-reference\n  title: Workspace Reference\n  description: Classify workspace concepts from the complete reference.\n  projection: full\n---\n\n# Workspace Reference\n\n## Purpose\n\nComplete reference body.\n",
        )
        .unwrap();

        let result = skills_get(&root, "workspace-reference", false).unwrap();

        assert_eq!(result.status, OperationStatus::Passed);
        let skill = result.skill.expect("full skill should be returned");
        assert_eq!(skill.projection, SkillProjection::Full);
        assert!(skill.content.contains("name: workspace-reference"));
        assert!(skill.content.contains("# Workspace Reference"));
        assert!(skill.content.contains("Complete reference body."));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn skills_get_reads_legacy_agent_guidance_with_warning() {
        let root = fixture_root("skills-get-legacy-agent-guidance");
        fs::create_dir_all(root.join("knowledge/guidelines")).unwrap();
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Content\n  canonicalLanguage: en\n  supportedLanguages: [en]\n  timezone: UTC\nguidelines:\n  - knowledge/guidelines/legacy.md\n",
        );
        fs::write(
            root.join("knowledge/guidelines/legacy.md"),
            "---\nskill:\n  id: legacy-skill\n  title: Legacy Skill\n  description: Route legacy guidance while it is migrated.\n---\n\n# Legacy\n\n## Agent Guidance\n\nFollow the legacy workflow.\n",
        )
        .unwrap();

        let result = skills_get(&root, "legacy-skill", false).unwrap();

        assert_eq!(result.status, OperationStatus::Warning);
        assert!(
            result
                .skill
                .expect("legacy skill should remain readable")
                .content
                .contains("Follow the legacy workflow.")
        );
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "skills.legacyAgentGuidance")
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn skills_list_rejects_empty_title_and_description() {
        let root = fixture_root("skills-list-empty-required-metadata");
        fs::create_dir_all(root.join("knowledge/guidelines")).unwrap();
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Content\n  canonicalLanguage: en\n  supportedLanguages: [en]\n  timezone: UTC\nguidelines:\n  - knowledge/guidelines/invalid.md\n",
        );
        fs::write(
            root.join("knowledge/guidelines/invalid.md"),
            "---\nskill:\n  id: invalid-skill\n  title: ''\n  description: ''\n---\n\n# Invalid\n\n## Agent Skill\n\nDo nothing.\n",
        )
        .unwrap();

        let result = skills_list(&root).unwrap();

        assert_eq!(result.status, OperationStatus::Failed);
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "skills.invalidTitle")
        );
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "skills.invalidDescription")
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn skills_get_fails_when_skill_is_missing() {
        let root = fixture_root("skills-missing");
        fs::create_dir_all(&root).unwrap();
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Acme Content\n  canonicalLanguage: en\n  supportedLanguages: [en]\n  timezone: UTC\n",
        );

        let result = skills_get(&root, "missing", false).unwrap();

        assert_eq!(result.status, OperationStatus::Failed);
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "skills.notFound")
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn route_snapshot_checks_captured_candidate_membership_and_source_bytes() {
        let root = fixture_root("route-snapshot-source-inventory");
        copy_starter_workspace(&root);
        let snapshot = WorkspaceSnapshot::load_for_routes(&root).unwrap();
        assert!(snapshot.route_sources_match_workspace());

        let content_path = root.join("notes/added.md");
        fs::write(&content_path, "# Before\n").unwrap();
        assert!(!snapshot.route_sources_match_workspace());
        let snapshot = WorkspaceSnapshot::load_for_routes(&root).unwrap();
        assert!(snapshot.route_sources_match_workspace());

        let config_path = root.join(".forma/views/added.md");
        fs::write(&config_path, "# Imported\n").unwrap();
        assert!(!snapshot.route_sources_match_workspace());
        let snapshot = WorkspaceSnapshot::load_for_routes(&root).unwrap();
        assert!(snapshot.route_sources_match_workspace());
        fs::write(&content_path, "# Edited\n").unwrap();
        assert!(!snapshot.route_sources_match_workspace());
        assert_eq!(
            snapshot.read_route_source("notes/added.md").unwrap(),
            "# Before\n"
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_dashboard_uses_path_derived_entry_ids() {
        let root = fixture_root("dashboard-entry-ids");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("notes/shared.md"),
            "---\nkind: note\ntitle: Note Shared\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Note Shared\n",
        )
        .unwrap();
        fs::write(
            root.join("tasks/shared.md"),
            "---\nkind: task\ntitle: Task Shared\nsummary: \"\"\nstatus: todo\nreadiness: ready\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Task Shared\n",
        )
        .unwrap();
        let config = fs::read_to_string(root.join(".forma.md")).unwrap();
        fs::write(
            root.join(".forma.md"),
            format!("{config}\n\n[[notes/shared|Shared note]]\n"),
        )
        .unwrap();

        let result = workspace_dashboard(&root).unwrap();
        let ids = result
            .entries
            .iter()
            .map(|entry| entry.id.as_str())
            .collect::<Vec<_>>();

        assert!(ids.contains(&"notes--shared"));
        assert!(ids.contains(&"tasks--shared"));
        assert_eq!(result.home.path, ".forma.md");
        assert_eq!(result.home.title.as_deref(), Some("Forma Workspace"));
        assert!(result.home.omit_leading_title);
        assert!(!result.home.markdown.trim().is_empty());
        assert!(
            result
                .home
                .markdown
                .contains("[Shared note](<notes/shared.md>)")
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_explorer_returns_compact_term_summaries_without_entries() {
        let root = fixture_root("workspace-explorer-compact");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("notes/guide.md"),
            "---\nkind: note\ntitle: Guide\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n",
        )
        .unwrap();

        let result = workspace_explorer(&root).unwrap();
        let value = serde_json::to_value(&result).unwrap();
        let notes = result
            .taxonomies
            .iter()
            .flat_map(|taxonomy| taxonomy.terms.iter())
            .find(|term| term.id == "notes")
            .unwrap();

        assert_eq!(result.operation, "workspace.explorer");
        assert_eq!(notes.entry_count, 1);
        assert!(value["taxonomies"][0]["terms"][0].get("entries").is_none());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_explorer_entries_paginates_term_entries() {
        let root = fixture_root("workspace-explorer-pagination");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        for index in 0..3 {
            fs::write(
                root.join(format!("notes/note-{index}.md")),
                format!(
                    "---\nkind: note\ntitle: Note {index}\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n"
                ),
            )
            .unwrap();
        }

        let first = workspace_explorer_entries(&root, "spaces", "notes", None, 2).unwrap();
        let second =
            workspace_explorer_entries(&root, "spaces", "notes", first.next_cursor.as_deref(), 2)
                .unwrap();

        assert_eq!(first.entries.len(), 2);
        assert_eq!(first.next_cursor.as_deref(), Some("2"));
        assert_eq!(first.total, 3);
        assert_eq!(second.entries.len(), 1);
        assert_eq!(second.next_cursor, None);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_dashboard_exposes_configured_taxonomies_without_spaces() {
        let root = fixture_root("dashboard-generic-taxonomy");
        fs::create_dir_all(root.join(".forma/classification")).unwrap();
        fs::create_dir_all(root.join("docs")).unwrap();
        write_config(
            &root,
            r#"schemaVersion: 1
workspace:
  name: Generic Taxonomy
  canonicalLanguage: en
  supportedLanguages: [en]
  timezone: UTC
imports:
  - .forma/classification/*.md
"#,
        );
        fs::write(
            root.join(".forma/classification/topics.md"),
            "---\nschemaVersion: 1\nkind: taxonomy\nid: topics\ntitle: Topics\nmode: multiple\ndisplay:\n  order: 5\n  icon: shapes\n  color: \"#64748B\"\n---\n",
        )
        .unwrap();
        fs::write(
            root.join(".forma/classification/guides.md"),
            "---\nschemaVersion: 1\nkind: term\ntaxonomy: topics\ntitle: Guides\ndisplay:\n  icon: book-open\n  color: \"#4f7cac\"\ninclude:\n  - docs/**/*.md\n---\n",
        )
        .unwrap();
        fs::write(
            root.join("docs/getting-started.md"),
            "---\ntitle: Getting Started\nsummary: First guide.\n---\n\n# Getting Started\n",
        )
        .unwrap();

        let result = workspace_dashboard(&root).unwrap();
        let explorer = workspace_explorer(&root).unwrap();

        assert!(result.spaces.is_empty());
        assert_eq!(result.taxonomies.len(), 1);
        assert_eq!(result.taxonomies[0].id, "topics");
        assert_eq!(result.taxonomies[0].title, "Topics");
        assert_eq!(result.taxonomies[0].display.icon.as_deref(), Some("shapes"));
        assert_eq!(
            result.taxonomies[0].display.color.as_deref(),
            Some("#64748B")
        );
        assert_eq!(result.taxonomies[0].terms[0].id, "guides");
        assert_eq!(result.taxonomies[0].terms[0].title, "Guides");
        assert_eq!(
            result.taxonomies[0].terms[0].display.icon.as_deref(),
            Some("book-open")
        );
        assert_eq!(
            result.taxonomies[0].terms[0].display.color.as_deref(),
            Some("#4f7cac")
        );
        assert_eq!(result.taxonomies[0].terms[0].entry_count, 1);
        assert_eq!(
            result.taxonomies[0].terms[0].entries[0].path,
            "docs/getting-started.md"
        );
        assert_eq!(result.entries.len(), 1);
        assert_eq!(result.entries[0].space, None);
        assert_eq!(explorer.taxonomies[0].display, result.taxonomies[0].display);
        assert_eq!(
            explorer.taxonomies[0].terms[0].display,
            result.taxonomies[0].terms[0].display
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn dashboard_file_title_fallback_respects_the_space_title_field() {
        let root = fixture_root("dashboard-title-field-fallback");
        copy_starter_workspace(&root);
        let notes_config_path = root.join(".forma/spaces/notes.md");
        let notes_config = fs::read_to_string(&notes_config_path)
            .unwrap()
            .replace("titleField: fields.title", "titleField: fields.name");
        fs::write(notes_config_path, notes_config).unwrap();
        let entry_path = root.join("notes/custom-title.md");
        fs::write(
            &entry_path,
            "---\nkind: note\nname: \"  Convention title  \"\n---\n\nBody.\n",
        )
        .unwrap();

        let workspace = load_workspace(&root).unwrap();
        let file = workspace_file_from_path(&root, entry_path).unwrap();
        let summary = dashboard_entry_summary_from_file(
            &root,
            "notes",
            &file,
            workspace.config.spaces.get("notes"),
            &[],
        );

        assert_eq!(summary.title.as_deref(), Some("Convention title"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_dashboard_exposes_page_and_raw_paths_for_markdown_entries() {
        let root = fixture_root("dashboard-page-paths");
        copy_starter_workspace(&root);
        fs::create_dir_all(root.join("notes/nested")).unwrap();
        fs::write(
            root.join("notes/topic.md"),
            "---\nkind: note\ntitle: Topic\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Topic\n",
        )
        .unwrap();
        fs::write(
            root.join("notes/nested/index.md"),
            "---\nkind: note\ntitle: Nested Topic\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Nested Topic\n",
        )
        .unwrap();

        fs::write(root.join("notes/space %20 #中文!.md"), "# Encoded\n").unwrap();

        let result = workspace_dashboard(&root).unwrap();
        let topic = result
            .entries
            .iter()
            .find(|entry| entry.path == "notes/topic.md")
            .unwrap();
        let nested = result
            .entries
            .iter()
            .find(|entry| entry.path == "notes/nested/index.md")
            .unwrap();

        assert_eq!(topic.route_path, "/notes/topic.md");
        assert_eq!(topic.raw_path, "/-/raw/notes/topic.md");
        assert_eq!(nested.route_path, "/notes/nested/index.md");
        assert_eq!(nested.raw_path, "/-/raw/notes/nested/index.md");
        let encoded = result
            .entries
            .iter()
            .find(|entry| entry.path == "notes/space %20 #中文!.md")
            .unwrap();
        assert_eq!(
            encoded.route_path,
            "/notes/space%20%2520%20%23%E4%B8%AD%E6%96%87%21.md"
        );
        assert_eq!(
            encoded.raw_path,
            "/-/raw/notes/space%20%2520%20%23%E4%B8%AD%E6%96%87%21.md"
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_dashboard_exposes_language_variants_for_canonical_entries() {
        let root = fixture_root("dashboard-language-variants");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        write_config(
            &root,
            r#"schemaVersion: 1
workspace:
  name: Dashboard Language Variants
  canonicalLanguage: en
  supportedLanguages:
    - en
    - zh-Hans
  timezone: UTC
imports:
  - .forma/spaces/*.md
  - .forma/views/*.md
"#,
        );
        fs::write(
            root.join("notes/topic.md"),
            "---\nkind: note\ntitle: Topic\nsummary: Canonical summary\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Topic\n",
        )
        .unwrap();
        fs::write(
            root.join("notes/topic.zh-hans.md"),
            "---\nkind: note\ntitle: Topic ZH\nsummary: Variant summary\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Topic ZH\n",
        )
        .unwrap();

        let result = workspace_dashboard(&root).unwrap();
        let topic = result
            .entries
            .iter()
            .find(|entry| entry.path == "notes/topic.md")
            .unwrap();

        assert_eq!(topic.variants.len(), 1);
        assert_eq!(topic.variants[0].language, "zh-Hans");
        assert_eq!(topic.variants[0].path, "notes/topic.zh-hans.md");
        assert_eq!(topic.variants[0].route_path, "/notes/topic.zh-hans.md");
        assert_eq!(topic.variants[0].raw_path, "/-/raw/notes/topic.zh-hans.md");
        assert_eq!(topic.variants[0].title.as_deref(), Some("Topic ZH"));
        assert_eq!(
            topic.variants[0].summary.as_deref(),
            Some("Variant summary")
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_dashboard_exposes_configured_workspace_logo() {
        let root = fixture_root("dashboard-workspace-logo");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::create_dir_all(root.join("assets")).unwrap();
        write_config(
            &root,
            r#"schemaVersion: 1

workspace:
  name: "Logo Workspace"
  canonicalLanguage: "en"
  supportedLanguages:
    - "en"
  timezone: "UTC"
  logo:
    path: "assets/logo.svg"
    alt: "Logo Alt"
imports:
  - ".forma/spaces/*.md"
  - ".forma/views/*.md"
"#,
        );
        fs::write(root.join("assets/logo.svg"), "<svg></svg>").unwrap();

        let result = workspace_dashboard(&root).unwrap();
        let logo = result.workspace.logo.unwrap();

        assert_eq!(logo.url, "/-/raw/assets/logo.svg");
        assert_eq!(logo.alt, "Logo Alt");

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_dashboard_view_summary_uses_space_field() {
        let root = fixture_root("dashboard-view-space");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);

        let result = workspace_dashboard(&root).unwrap();
        let notes_view = result
            .views
            .iter()
            .find(|view| view.id == ".forma/views/notes")
            .unwrap();
        let value = serde_json::to_value(notes_view).unwrap();

        assert_eq!(value["space"], serde_json::json!("notes"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_dashboard_sorts_spaces_and_views_by_display_order() {
        let root = fixture_root("dashboard-display-order");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);

        for (path, order) in [
            (".forma/spaces/notes.md", 30),
            (".forma/spaces/tasks.md", 10),
            (".forma/spaces/members.md", 20),
        ] {
            let source = fs::read_to_string(root.join(path)).unwrap();
            fs::write(
                root.join(path),
                source.replace(
                    "display:\n  order:",
                    &format!("display:\n  order: {order}\n#"),
                ),
            )
            .unwrap();
        }
        fs::remove_dir_all(root.join(FIXTURE_VIEWS_DIR)).unwrap();
        fs::create_dir_all(root.join(FIXTURE_VIEWS_DIR)).unwrap();
        fs::write(
            root.join(format!("{FIXTURE_VIEWS_DIR}/alpha.md")),
            "---\nkind: view\nmode: table\ntitle: Alpha\ndisplay:\n  order: 20\nsource:\n  type: pages\n---\n\n# Alpha\n\n<!-- forma:content -->\n",
        )
        .unwrap();
        fs::write(
            root.join(format!("{FIXTURE_VIEWS_DIR}/beta.md")),
            "---\nkind: view\nmode: table\ntitle: Beta\nsource:\n  type: pages\n---\n\n# Beta\n\n<!-- forma:content -->\n",
        )
        .unwrap();
        fs::write(
            root.join(format!("{FIXTURE_VIEWS_DIR}/zeta.md")),
            "---\nkind: view\nmode: graph\ntitle: Zeta\ndisplay:\n  order: 10\nsource:\n  type: pages\n---\n\n# Zeta\n\n<!-- forma:content -->\n",
        )
        .unwrap();

        let result = workspace_dashboard(&root).unwrap();

        assert_eq!(
            result
                .spaces
                .iter()
                .map(|space| space.id.as_str())
                .collect::<Vec<_>>(),
            vec!["tasks", "members", "notes", "guidelines"]
        );
        assert_eq!(
            result
                .views
                .iter()
                .map(|view| view.id.as_str())
                .collect::<Vec<_>>(),
            vec![
                ".forma/views/zeta",
                ".forma/views/alpha",
                ".forma/views/beta"
            ]
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn files_list_returns_navigation_files_with_entry_and_view_classification() {
        let root = fixture_root("files-list");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        create_entry(
            &root,
            "notes",
            [(
                "title".to_string(),
                Value::String("Navigation Note".to_string()),
            )]
            .into(),
        )
        .unwrap();

        let result = list_files(&root).unwrap();

        assert_eq!(result.operation, "files.list");
        assert_eq!(result.status, OperationStatus::Passed);
        assert!(result.files.iter().any(|file| {
            file.path == "notes/navigation-note.md"
                && file.name == "navigation-note.md"
                && file.parent == "notes"
                && file.depth == 1
                && file.kind == WorkspaceFileKind::Content
                && file.features
                    == vec![
                        WorkspaceFileFeature::RenderMarkdown,
                        WorkspaceFileFeature::RenderSource,
                    ]
                && file.space.as_deref() == Some("notes")
                && file.title.as_deref() == Some("Navigation Note")
                && file
                    .frontmatter
                    .as_ref()
                    .and_then(|value| value.get("title"))
                    == Some(&Value::String("Navigation Note".to_string()))
        }));
        assert!(
            result
                .files
                .iter()
                .any(|file| { file.path == ".forma.md" && file.kind == WorkspaceFileKind::Config })
        );
        assert!(result.files.iter().any(|file| {
            file.path == ".forma/views/notes.md" && file.kind == WorkspaceFileKind::View
        }));
        assert!(result.files.iter().any(|file| {
            file.path == ".forma/spaces/templates/note.md"
                && file.kind == WorkspaceFileKind::Template
        }));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn create_entry_from_repository_starter_templates_uses_in_memory_index() {
        let root = fixture_root("repository-starter-create");
        copy_dir_all(
            repository_root().join("examples/getting-started-workspace"),
            &root,
        )
        .unwrap();

        let result = create_entry(
            &root,
            "tasks",
            [(
                "title".to_string(),
                Value::String("Review Starter Create".to_string()),
            )]
            .into(),
        )
        .unwrap();
        let source = fs::read_to_string(root.join("tasks/review-starter-create.md")).unwrap();
        let fields = FormaMarkdownDocument::parse(&source)
            .frontmatter
            .value
            .unwrap();
        assert_eq!(fields["title"].as_str(), Some("Review Starter Create"));
        assert!(fields.get("dueDate").is_none());
        assert!(source.contains("assignees: []"));

        assert_eq!(result.status, OperationStatus::Passed);
        assert!(result.diagnostics.is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn starter_templates_preserve_supplied_reference_lists() {
        let root = fixture_root("starter-reference-inputs");
        copy_dir_all(
            repository_root().join("examples/getting-started-workspace"),
            &root,
        )
        .unwrap();
        for group in ["tasks", "guidelines"] {
            let mut inputs = BTreeMap::from([
                (
                    "title".to_string(),
                    Value::String("Review \"draft\"".into()),
                ),
                (
                    "owners".into(),
                    Value::Sequence(vec![Value::String("members/mira-chen".into())]),
                ),
                (
                    "reviewers".into(),
                    Value::Sequence(vec![Value::String("members/sam-rivera".into())]),
                ),
            ]);
            if group == "tasks" {
                inputs.insert("assignees".into(), inputs["reviewers"].clone());
                inputs.insert(
                    "blockedBy".into(),
                    Value::Sequence(vec![Value::String("tasks/add-team-notes".into())]),
                );
            }
            let preview = create_preview(&root, group, inputs.clone()).unwrap();
            assert_eq!(preview.status, OperationStatus::Passed);
            let fields = preview.content.frontmatter.unwrap();
            for (name, value) in inputs {
                assert_eq!(fields[name.as_str()], value, "{group}.{name}");
            }
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn create_preview_resolves_create_plan_without_writing() {
        let root = fixture_root("create-preview-plan");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        let notes_config_path = root.join(".forma/spaces/notes.md");
        let notes_config = fs::read_to_string(&notes_config_path).unwrap();
        fs::write(
            &notes_config_path,
            notes_config.replace("directory: \"notes\"", "directory: \"preview/drafts\""),
        )
        .unwrap();

        let preview = create_preview(
            &root,
            "notes",
            [(
                "title".to_string(),
                Value::String("Preview Note".to_string()),
            )]
            .into(),
        )
        .unwrap();

        assert_eq!(preview.operation, "create.preview");
        assert_eq!(preview.status, OperationStatus::Passed);
        assert_eq!(preview.target.path, "preview/drafts/preview-note.md");
        assert!(!preview.target.conflict);
        assert!(preview.target.writable);
        assert_eq!(preview.inputs["title"].source, CreateInputSource::Explicit);
        assert_eq!(preview.inputs["slug"].source, CreateInputSource::Default);
        assert_eq!(
            preview.inputs["slug"].value,
            Value::String("preview-note".to_string())
        );
        assert!(preview.inputs["createdAt"].value.as_str().is_some());
        assert_eq!(
            FormaMarkdownDocument::parse(&preview.content.source)
                .frontmatter
                .value,
            preview.content.frontmatter
        );
        assert_eq!(
            preview
                .content
                .frontmatter
                .as_ref()
                .and_then(|value| value.get("title")),
            Some(&Value::String("Preview Note".to_string()))
        );
        assert!(preview.content.body.contains("# Preview Note"));
        assert!(!root.join("preview").exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn markdown_templates_render_typed_metadata_or_body_only_without_a_mode() {
        let root = fixture_root("markdown-template");
        copy_starter_workspace(&root);
        let template = root.join(".forma/spaces/templates/note.md");
        let title = "Review \"draft\"\n---\n{{ input.slug }}";
        let inputs = BTreeMap::from([
            ("title".into(), Value::String(title.into())),
            ("slug".into(), Value::String("review".into())),
        ]);
        let preview = create_preview(&root, "notes", inputs.clone()).unwrap();
        assert_eq!(preview.status, OperationStatus::Passed);
        assert_eq!(preview.content.frontmatter.unwrap()["title"], title);
        assert!(preview.content.body.contains(title));

        fs::write(&template, "# {{ input.title }}\r\n\r\n---\r\nBody\r\n").unwrap();
        let preview = create_preview(&root, "notes", inputs.clone()).unwrap();
        assert_eq!(preview.status, OperationStatus::Passed);
        assert!(preview.content.frontmatter.is_none());
        assert_eq!(
            preview.content.source,
            format!("# {title}\r\n\r\n---\r\nBody\r\n")
        );
        assert!(!root.join("notes/review.md").exists());
        let created = create_entry(&root, "notes", inputs).unwrap();
        assert_eq!(
            fs::read_to_string(root.join(created.created.path)).unwrap(),
            preview.content.source
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unknown_create_fields_block_preview_and_creation_at_the_config_source() {
        let root = fixture_root("unknown-create-field");
        copy_starter_workspace(&root);
        let path = ".forma/spaces/notes.md";
        let config = fs::read_to_string(root.join(path)).unwrap();
        for field in [
            "templateMode: structuredMarkdown",
            "templateMode: text",
            "templateMode: unknown",
            "templateMode: null",
            "templatMode: text",
        ] {
            fs::write(
                root.join(path),
                config.replace("create:\n", &format!("create:\n  {field}\n")),
            )
            .unwrap();
            let check = crate::check_workspace(&root);
            assert!(
                check
                    .diagnostics
                    .iter()
                    .any(|d| d.code == "config.parseFailed" && d.path.as_deref() == Some(path)),
                "{check:?}"
            );
            let inputs = BTreeMap::from([
                ("title".into(), Value::from("Review")),
                ("slug".into(), Value::from("review")),
            ]);
            for error in [
                create_preview(&root, "notes", inputs.clone()).unwrap_err(),
                create_entry(&root, "notes", inputs).unwrap_err(),
            ] {
                let diagnostic = super::operation_error_diagnostic(error);
                assert_eq!(diagnostic.code, "config.parseFailed");
                assert_eq!(diagnostic.path.as_deref(), Some(path));
                assert!(
                    diagnostic
                        .actual
                        .as_deref()
                        .unwrap()
                        .contains(field.split_once(':').unwrap().0)
                );
            }
            assert!(!root.join("notes/review.md").exists());
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn markdown_templates_preserve_leading_thematic_breaks() {
        let root = fixture_root("markdown-rule");
        copy_starter_workspace(&root);
        let template = root.join(".forma/spaces/templates/note.md");
        for (i, source) in [
            "---\r\nBody\r\n",
            "---\n\n# {{ input.title }}\n",
            "---\n{{ input.title }}\n",
            "---\nhttps://example.test/\n",
            "---\n- Note: {{ input.title }}\n",
            "---\n* Note: {{ input.title }}\n",
            "---\n+ Note: {{ input.title }}\n",
            "---\n1. Note: {{ input.title }}\n",
            "---\n2) Note: {{ input.title }}\n",
            "---\n# Heading\n\n> Note: {{ input.title }}\n",
            "---\r\n[ref]: https://example.test/\r\n",
            "---\n[ref]:\n  https://example.test/\n",
            "---\n`title: ok`\n",
            "---\nSee [Read: here](https://example.test/)\n",
            "---\n![Memo: info](pic.png)\n",
            "---\n_Note: details_\n",
            "---\n<span>Note: text</span>\n",
            "---\n    config: value\n",
            "---\n<div>Note: sample</div>\n",
        ]
        .into_iter()
        .enumerate()
        {
            fs::write(&template, source).unwrap();
            let inputs = BTreeMap::from([
                ("title".into(), Value::from("Body")),
                ("slug".into(), Value::from(format!("rule-{i}"))),
            ]);
            let preview = create_preview(&root, "notes", inputs.clone()).unwrap();
            assert_eq!(preview.status, OperationStatus::Passed);
            assert!(preview.content.frontmatter.is_none());
            assert_eq!(
                preview.content.body,
                source.replace("{{ input.title }}", "Body")
            );
            let created = create_entry(&root, "notes", inputs).unwrap();
            assert_eq!(
                fs::read_to_string(root.join(created.created.path)).unwrap(),
                preview.content.body
            );
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn body_input_cannot_turn_a_thematic_break_into_frontmatter() {
        let root = fixture_root("template-body-delimiter");
        copy_starter_workspace(&root);
        let path = ".forma/spaces/templates/note.md";
        fs::write(root.join(path), "---\n{{ input.title }}\n").unwrap();
        let inputs = BTreeMap::from([
            ("title".into(), Value::from("title: other\n---\n# Body")),
            ("slug".into(), Value::from("rule")),
        ]);
        for error in [
            create_preview(&root, "notes", inputs.clone()).unwrap_err(),
            create_entry(&root, "notes", inputs).unwrap_err(),
        ] {
            let diagnostic = super::operation_error_diagnostic(error);
            assert_eq!(diagnostic.code, "template.structuredInvalid");
            assert_eq!(diagnostic.path.as_deref(), Some(path));
        }
        assert!(!root.join("notes/rule.md").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn markdown_templates_reject_tagged_defaults_before_writing() {
        let root = fixture_root("tagged-default");
        copy_starter_workspace(&root);
        let config = root.join(".forma/spaces/notes.md");
        let original = fs::read_to_string(&config).unwrap();
        let template = ".forma/spaces/templates/note.md";
        fs::write(
            root.join(template),
            "---\ntitle: Example\nextra: '{{ input.summary }}'\n---\nBody",
        )
        .unwrap();
        for default in ["!private value", "[{nested: !private value}]"] {
            fs::write(
                &config,
                original.replace("default: \"\"", &format!("default: {default}")),
            )
            .unwrap();
            let check = crate::check_workspace(&root);
            assert!(
                check
                    .diagnostics
                    .iter()
                    .any(|d| d.code == "template.structuredInvalid"
                        && d.path.as_deref() == Some(template)),
                "{check:?}"
            );
            let inputs = BTreeMap::from([("title".into(), Value::from("Probe"))]);
            for error in [
                create_preview(&root, "notes", inputs.clone()).unwrap_err(),
                create_entry(&root, "notes", inputs).unwrap_err(),
            ] {
                let diagnostic = super::operation_error_diagnostic(error);
                assert_eq!(diagnostic.code, "template.structuredInvalid");
                assert_eq!(diagnostic.path.as_deref(), Some(template));
            }
            assert!(!root.join("notes/probe.md").exists());
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn check_template_declarations_per_group_without_blocking_other_creates() {
        let root = fixture_root("check-shared-template");
        copy_starter_workspace(&root);
        let path = ".forma/spaces/templates/note.md";
        let tasks = root.join(".forma/spaces/tasks.md");
        let original = fs::read_to_string(&tasks).unwrap();
        fs::write(
            &tasks,
            original
                .replace("templates/task.md", "templates/note.md")
                .replace("    createdAt:", "    taskCreatedAt:"),
        )
        .unwrap();
        fs::write(
            root.join(path),
            "---\ntitle: '{{ input.title }}'\n---\n# {{ input.createdAt }}\n",
        )
        .unwrap();
        let result = crate::check_workspace(&root);
        let errors: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|d| d.path.as_deref() == Some(path))
            .collect();
        assert_eq!(errors.len(), 1, "{result:?}");
        assert_eq!(errors[0].code, "placeholder.unresolved");
        assert!(errors[0].message.contains("tasks"));
        assert_eq!(
            errors[0].location,
            Some(crate::DiagnosticLocation::Body {
                line: Some(4),
                column: Some(3)
            })
        );
        assert!(load_workspace(&root).unwrap().diagnostics.is_empty());
        assert!(!root.join("notes/probe.md").exists());
        create_entry(
            &root,
            "notes",
            BTreeMap::from([("title".into(), Value::from("Probe"))]),
        )
        .unwrap();
        assert!(root.join("notes/probe.md").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn check_template_static_schema_and_placeholders_without_requiring_values() {
        let root = fixture_root("check-template-values");
        copy_starter_workspace(&root);
        let config = root.join(".forma/spaces/notes.md");
        let original = fs::read_to_string(&config).unwrap();
        let path = ".forma/spaces/templates/note.md";
        let check = || {
            crate::check_workspace(&root)
                .diagnostics
                .into_iter()
                .filter(|d| d.path.as_deref() == Some(path))
                .collect::<Vec<_>>()
        };
        fs::write(&config, original.replace("default: \"\"", "default: 42")).unwrap();
        let errors = check();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].code, "schema.type.invalid");
        assert!(errors[0].message.contains("create.inputs.summary.default"));
        assert_eq!(
            errors[0].location,
            Some(crate::DiagnosticLocation::Frontmatter {
                field: "summary".into(),
                index: None
            })
        );
        fs::write(
            &config,
            original.replace("default: \"\"", "required: false"),
        )
        .unwrap();
        fs::write(
            root.join(".forma/spaces/templates/unused.md"),
            "---\na: [\n---\n",
        )
        .unwrap();
        for template in [
            "---\n# Heading\n[link](https://example.com)\n{{ input.title }}",
            "---\ntitle: '{{ input.title }}'\nsummary: '{{ input.summary }}'\n---\n{{ runtime.values.currentDateTime }}",
            "---\n# {{ input.ignored }}\ntitle: 'prefix {{ input.summary }}'\n---\n{{ input.summary }}",
        ] {
            fs::write(root.join(path), template).unwrap();
            let result = crate::check_workspace(&root);
            assert_eq!(result.summary.errors, 0, "{result:?}");
        }
        fs::write(root.join(path), "---\ntitle: 42\nextra: ['{{ runtime.values.missing }}']\n---\n正文 {{ unknown.name }} {{ input.title").unwrap();
        let errors = check();
        assert_eq!(errors.len(), 4, "{errors:?}");
        assert!(errors.iter().any(|d| d.code == "schema.type.invalid"));
        assert!(errors.iter().any(|d| d.code == "placeholder.unclosed"));
        assert!(errors.iter().any(|d| d.location
            == Some(crate::DiagnosticLocation::Body {
                line: Some(5),
                column: Some(4)
            })));
        assert!(
            errors
                .iter()
                .any(|d| d.message.contains("runtime.values.missing"))
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn check_template_distinguishes_typed_defaults_from_text_and_dynamic_fields() {
        let root = fixture_root("check-template-defaults");
        copy_starter_workspace(&root);
        let config = root.join(".forma/spaces/notes.md");
        let original = fs::read_to_string(&config).unwrap();
        fs::write(&config, original.replace("default: \"\"", "default: [one, two]")
            .replace("  fields:\n", "  fields:\n    info:\n      type: object\n      fields:\n        tags:\n          required: true\n          type: list\n          items:\n            type: string\n    fixed:\n      type: const\n      value: [sample]\n")).unwrap();
        let path = ".forma/spaces/templates/note.md";
        let check = |template| {
            fs::write(root.join(path), template).unwrap();
            crate::check_workspace(&root).diagnostics
        };
        let valid = check(
            "---\ninfo:\n  tags: '{{ input.summary }}'\nfixed: ['{{ input.title }}']\n---\n{{ runtime.values.currentUserId }}",
        );
        assert!(valid.is_empty(), "{valid:?}");
        let errors = check("---\ninfo: {}\n---\n# {{ input.summary }}\n");
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert!(
            errors
                .iter()
                .any(|d| d.code == "schema.required" && d.message.contains("info.tags"))
        );
        assert!(errors.iter().any(|d| d.code == "placeholder.unresolved"
            && d.message.contains("create.inputs.summary.default")));
        let errors = check("---\ninfo:\n  tags: ['{{ input.title }}', 42]\n---\n");
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].message.contains("info.tags[1]"));
        fs::remove_dir_all(root).unwrap();
    }

    fn template_check_fixture(name: &str, fields: &str, inputs: &str) -> PathBuf {
        let root = fixture_root(name);
        fs::create_dir_all(root.join("config")).unwrap();
        write_config(
            &root,
            "schemaVersion: 1\nworkspace: {name: Test, canonicalLanguage: en, supportedLanguages: [en], timezone: UTC}\nimports: ['config/*.md']\nruntime:\n  values:\n    today: {kind: currentDate}\n",
        );
        fs::write(
            root.join("config/groups.md"),
            "---\nschemaVersion: 1\nkind: taxonomy\nid: groups\nprojection: contentGroups\n---\n",
        )
        .unwrap();
        fs::write(
            root.join("config/notes.md"),
            format!(
                "---
schemaVersion: 1
kind: term
taxonomy: groups
include: ['notes/**/*.md']
schema:
  type: object
  fields:
{fields}
create:
  directory: notes
  filename: test.md
  template: note.md
  inputs:
{inputs}
---
"
            ),
        )
        .unwrap();
        root
    }

    fn check_template_fields(root: &Path, fields: &str) -> Vec<Diagnostic> {
        fs::write(root.join("note.md"), format!("---\n{fields}\n---\n")).unwrap();
        crate::check_workspace(root).diagnostics
    }

    #[test]
    fn check_template_recognizes_text_interpolation_without_guessing_dynamic_values() {
        let root = template_check_fixture(
            "check-interpolation",
            "    count: {type: integer}
    flags: {type: list, items: {type: boolean}}
    fixed: {type: const, value: 42}
    label: {type: const, value: 'item-42'}
    day: {type: date}",
            "    n: {default: 42}
    title: {required: true}
    optional: {}",
        );
        let valid = check_template_fields(
            &root,
            "count: '{{ input.n }}'
flags: '{{ input.optional }}'
label: 'item-{{ input.title }}'
day: '2026-{{ input.title }}-01'",
        );
        assert!(valid.is_empty(), "{valid:?}");
        for (field, text, code) in [
            ("count", "prefix {{ input.n }}", "schema.type.invalid"),
            ("count", "{{ input.title }} units", "schema.type.invalid"),
            (
                "flags",
                "{{ input.title }}{{ input.n }}",
                "schema.type.invalid",
            ),
            ("fixed", "4{{ input.title }}", "schema.const.invalid"),
            ("count", "x{{ input.missing }}", "placeholder.unresolved"),
        ] {
            let errors = check_template_fields(&root, &format!("{field}: '{text}'"));
            assert_eq!(errors.len(), 1, "{text}: {errors:?}");
            assert_eq!(errors[0].code, code);
            assert_eq!(errors[0].path.as_deref(), Some("note.md"));
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn check_template_compares_composite_constants_only_with_known_values() {
        let root = template_check_fixture(
            "check-const-defaults",
            "    values: {type: const, value: [3]}
    meta: {type: const, value: {counts: [5], label: 'item-5'}}
    opaque: {type: const, value: ['{{ input.unused }}']}",
            "    n: {default: 5}
    data: {default: ['{{ input.unused }}']}
    dynamic: {required: true}
    optional: {}
    slug: {default: Sample, transform: slugify}
    derived: {default: '{{ input.n }}'}
    unknown: {default: '{{ input.dynamic }}'}",
        );
        for fields in [
            "values: ['{{ input.n }}']",
            "values: ['{{ input.derived }}']",
            "meta: {counts: ['{{ input.n }}'], label: 'other-{{ input.n }}'}",
            "meta: {counts: [3], label: 'item-{{ input.n }}'}",
        ] {
            let errors = check_template_fields(&root, fields);
            assert_eq!(errors.len(), 1, "{fields}: {errors:?}");
            assert_eq!(errors[0].code, "schema.const.invalid");
            assert!(errors[0].actual.is_none());
        }
        for fields in [
            "meta: {counts: ['{{ input.n }}'], label: 'item-{{ input.n }}'}",
            "opaque: '{{ input.data }}'",
            "meta: {counts: [3], label: '{{ input.optional }}'}",
            "values: ['{{ input.dynamic }}']",
            "values: ['{{ input.unknown }}']",
            "values: ['{{ input.slug }}']",
            "values: ['{{ runtime.values.today }}']",
        ] {
            let errors = check_template_fields(&root, fields);
            assert!(errors.is_empty(), "{fields}: {errors:?}");
        }
        let invalid = check_template_fields(&root, "values: ['{{ input.missing }}']");
        assert_eq!(invalid.len(), 1);
        assert_eq!(invalid[0].code, "placeholder.unresolved");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn check_template_compares_composite_consts_without_stripping_yaml_tags() {
        let root = template_check_fixture(
            "check-const-tags",
            "    list: {type: const, value: !special [abc]}
    object: {type: const, value: !special {name: abc}}
    nested: {type: const, value: [!special preabc]}",
            "    s: {default: abc}
    optional: {}",
        );
        for fields in [
            "list: ['{{ input.s }}']",
            "object: {name: '{{ input.s }}'}",
            "nested: ['pre{{ input.s }}']",
        ] {
            let errors = check_template_fields(&root, fields);
            assert_eq!(errors.len(), 1, "{fields}: {errors:?}");
            assert_eq!(errors[0].code, "schema.const.invalid");
            let preview = create_preview(&root, "notes", BTreeMap::new()).unwrap();
            assert_eq!(preview.diagnostics[0].code, errors[0].code);
        }
        assert!(check_template_fields(&root, "list: ['{{ input.optional }}']").is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn check_template_bounds_substitutions_across_a_composite_const() {
        let mut inputs = "    x0: {default: a}".to_owned();
        for i in 1..=20 {
            let previous = format!("{{{{ input.x{} }}}}", i - 1);
            inputs.push_str(&format!(
                "\n    x{i}:\n      default: '{previous}{previous}'"
            ));
        }
        let root = template_check_fixture(
            "check-const-expansion",
            "    meta: {type: const, value: {values: []}}
    other: {type: const, value: [1]}",
            &inputs,
        );
        // Each x20 contributes 1 MiB. Whole values and interpolated strings
        // share one 8 MiB allowance across the nested list and its sibling.
        let items = ["'{{ input.x20 }}'", "'item-{{ input.x20 }}'"].repeat(4);
        let at_limit = format!("meta: {{values: [{}]}}", items.join(", "));
        let errors = check_template_fields(&root, &at_limit);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].code, "schema.const.invalid");
        assert!(errors[0].actual.is_none());

        let over_limit = format!(
            "meta: {{values: [{}], extra: '{{{{ input.x20 }}}}'}}\nother: ['{{{{ input.x20 }}}}']",
            items.join(", ")
        );
        let errors = check_template_fields(&root, &over_limit);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].code, "schema.const.invalid");
        assert!(errors[0].message.contains("`other`"));
        assert!(errors[0].actual.is_none());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn check_template_nested_default_diagnostics_match_preview_and_creation() {
        let root = template_check_fixture(
            "check-nested-defaults",
            "    info:
      type: object
      fields:
        items:
          type: list
          items:
            type: object
            fields:
              inner: {type: string, required: true}
              tags: {type: list, items: {type: string}}",
            "    rows:
      default:
        - {inner: valid}
        - {inner: 42}
        - {tags: [ok, false]}",
        );
        let checked = check_template_fields(&root, "info:\n  items: '{{ input.rows }}'");
        let preview = create_preview(&root, "notes", BTreeMap::new()).unwrap();
        for diagnostics in [&checked, &preview.diagnostics] {
            assert_eq!(diagnostics.len(), 3, "{diagnostics:?}");
            for (code, field) in [
                ("schema.type.invalid", "info.items[1].inner"),
                ("schema.required", "info.items[2].inner"),
                ("schema.type.invalid", "info.items[2].tags[1]"),
            ] {
                assert!(
                    diagnostics.iter().any(|d| d.code == code
                        && d.message.contains(field)
                        && d.location
                            == Some(crate::DiagnosticLocation::Frontmatter {
                                field: field.into(),
                                index: None,
                            })),
                    "{field}: {diagnostics:?}"
                );
            }
        }
        assert!(
            checked
                .iter()
                .all(|d| d.actual.is_none() && d.message.contains("create.inputs.rows.default"))
        );
        let error = create_entry(&root, "notes", BTreeMap::new()).unwrap_err();
        assert_eq!(
            super::operation_error_diagnostic(error).location,
            preview.diagnostics[0].location
        );
        assert!(!root.join("notes/test.md").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn check_template_detects_default_cycles_without_following_data_or_runtime_values() {
        let root = template_check_fixture(
            "template-default-cycles",
            "    label: {type: string}",
            "    a: {default: 'prefix {{ input.external }} {{ input.b }}'}
    b: {default: '{{ input.c }}'}
    c: {default: '{{ input.a }}'}
    external: {required: true}
    self: {default: '{{ input.self }}'}
    opaque: {default: ['{{ input.opaque }}']}
    alias: {default: '{{ input.external }} {{ runtime.values.today }}'}
    reuse: {default: '{{ input.alias }}-{{ input.alias }}'}",
        );
        let errors = check_template_fields(&root, "label: '{{ input.alias }}'");
        assert_eq!(errors.len(), 2, "{errors:?}");
        for name in ["c", "self"] {
            assert!(
                errors.iter().any(|d| d.code == "placeholder.cycle"
                    && d.path.as_deref() == Some("config/notes.md")
                    && d.location
                        == Some(crate::DiagnosticLocation::Config {
                            field: format!("create.inputs.{name}.default"),
                        })),
                "{errors:?}"
            );
        }
        let inputs = BTreeMap::from([
            ("external".into(), Value::from("ok")),
            ("b".into(), Value::from("provided")),
            ("self".into(), Value::from("override")),
        ]);
        assert!(
            create_preview(&root, "notes", inputs)
                .unwrap()
                .target
                .writable
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn check_template_resolves_constants_and_chained_string_defaults_once() {
        let root = template_check_fixture(
            "template-known-values",
            "    count: {type: integer}
    label: {type: const, value: 'n=42'}
    tags: {type: list, items: {type: string}}
    text: {type: string}",
            "    alias: {default: '{{ input.numeric }}'}
    numeric: {default: '{{ runtime.values.number }}'}
    composite: {default: 'n={{ input.alias }}'}
    dynamic: {default: '{{ runtime.values.today }}'}
    external: {required: true}
    unknown: {default: '{{ input.external }}'}",
        );
        let path = root.join(".forma.md");
        let config = fs::read_to_string(&path).unwrap();
        fs::write(
            &path,
            config.replace(
                "    today:",
                "    number: {kind: const, value: 42}
    labels: {kind: const, value: ['{{ input.opaque }}', private-marker]}
    today:",
            ),
        )
        .unwrap();
        let valid = check_template_fields(
            &root,
            "count: '{{ runtime.values.number }}'
label: '{{ input.composite }}'
tags: '{{ runtime.values.labels }}'
text: '{{ input.alias }}'",
        );
        assert!(valid.is_empty(), "{valid:?}");
        let inputs = BTreeMap::from([("external".into(), Value::from("ok"))]);
        let preview = create_preview(&root, "notes", inputs.clone()).unwrap();
        assert_eq!(preview.status, OperationStatus::Passed);
        let fields = preview.content.frontmatter.unwrap();
        assert_eq!(fields["text"], "42");
        assert_eq!(fields["tags"][0], "{{ input.opaque }}");
        let errors = check_template_fields(
            &root,
            "count: '{{ input.alias }}'
text: '{{ runtime.values.labels }}'",
        );
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert!(
            errors
                .iter()
                .all(|d| d.code == "schema.type.invalid" && d.actual.is_none())
        );
        assert!(
            errors
                .iter()
                .any(|d| d.message.contains("runtime.values.labels"))
        );
        assert!(
            errors
                .iter()
                .any(|d| d.message.contains("create.inputs.alias.default"))
        );
        assert!(!format!("{errors:?}").contains("private-marker"));
        assert_eq!(
            create_preview(&root, "notes", inputs).unwrap().status,
            OperationStatus::Failed
        );
        let valid = check_template_fields(
            &root,
            "count: '{{ input.unknown }}'\ntext: '{{ input.dynamic }}'",
        );
        assert!(valid.is_empty(), "{valid:?}");
        fs::write(root.join("note.md"), "Labels: {{ runtime.values.labels }}").unwrap();
        let errors = crate::check_workspace(&root).diagnostics;
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].code, "placeholder.unresolved");
        assert!(errors[0].message.contains("runtime.values.labels"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn check_template_validates_transform_declarations_without_resolving_providers() {
        let root = template_check_fixture(
            "template-transform-inputs",
            "    label: {type: string}",
            "    label: {required: true, transform: unsupported}
    names: {default: [private-default], transform: slugify}
    source: {required: true}
    derived: {default: '{{ input.source }}', transform: slugify}
    valid: {default: 42, transform: slugify}",
        );
        let path = root.join(".forma.md");
        let config = fs::read_to_string(&path).unwrap();
        fs::write(
            &path,
            config.replace(
                "    today:",
                "    bad: {kind: const, value: [private-const], transform: slugify}
    unused: {kind: const, value: [unused], transform: slugify}
    dynamic: {kind: gitConfig, key: forma.test, transform: bogus}
    today:",
            ),
        )
        .unwrap();
        let errors = check_template_fields(
            &root,
            "label: '{{ input.label }}'
bad: '{{ runtime.values.bad }}'
user: '{{ runtime.values.dynamic }}'
valid: '{{ input.valid }}'
derived: '{{ input.derived }}'",
        );
        assert_eq!(errors.len(), 4, "{errors:?}");
        for (field, code) in [
            ("create.inputs.label.transform", "transform.failed"),
            ("create.inputs.names.transform", "transform.invalidInput"),
        ] {
            assert!(
                errors.iter().any(|d| d.code == code
                    && d.path.as_deref() == Some("config/notes.md")
                    && d.location
                        == Some(crate::DiagnosticLocation::Config {
                            field: field.into()
                        })),
                "{errors:?}"
            );
        }
        assert!(errors.iter().any(|d| d.code == "transform.failed"
            && d.message.contains("runtime.values.dynamic.transform")));
        assert!(errors.iter().any(|d| d.code == "transform.invalidInput"
            && d.message.contains("runtime.values.bad.transform")));
        assert!(!format!("{errors:?}").contains("private-"));
        assert!(load_workspace(&root).unwrap().diagnostics.is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn check_template_rejects_only_provable_body_frontmatter() {
        let root = template_check_fixture(
            "template-body-frontmatter",
            "    title: {type: string}",
            "    separator: {default: '---'}
    alias: {default: '{{ input.separator }}'}
    heading: {required: true}
    full: {default: \"---\\ntitle: Hidden\\n---\\nBody\"}",
        );
        let path = root.join(".forma.md");
        let config = fs::read_to_string(&path).unwrap();
        fs::write(
            &path,
            config.replace(
                "    today:",
                "    marker: {kind: const, value: '---'}\n    today:",
            ),
        )
        .unwrap();
        let inputs = BTreeMap::from([("heading".into(), Value::from("Probe"))]);
        for template in [
            "{{ input.separator }}\ntitle: Example\n---\n# Document",
            "{{ input.full }}",
            "{{ input.alias }}\r\ntitle: {{ input.heading }}\r\n---\r\n# {{ input.heading }}",
            "{{ runtime.values.marker }}\nanything\n{{ input.separator }}\n{{ runtime.values.today }}",
            "---\n# Hello\n{{ input.separator }}",
        ] {
            fs::write(root.join("note.md"), template).unwrap();
            let errors = crate::check_workspace(&root).diagnostics;
            assert_eq!(errors.len(), 1, "{template} {errors:?}");
            assert_eq!(errors[0].code, "template.structuredInvalid");
            assert_eq!(errors[0].path.as_deref(), Some("note.md"));
            assert_eq!(
                errors[0].location,
                Some(crate::DiagnosticLocation::Body {
                    line: Some(1),
                    column: Some(1)
                })
            );
            let error = create_preview(&root, "notes", inputs.clone()).unwrap_err();
            assert_eq!(
                super::operation_error_diagnostic(error).code,
                errors[0].code
            );
            assert!(create_entry(&root, "notes", inputs.clone()).is_err());
            assert!(!root.join("notes/test.md").exists());
        }
        for template in [
            "{{ input.heading }}\ntitle: Example\n---\n",
            "{{ input.separator }}\n# Heading\n---{{ input.heading }}",
            "{{ input.separator }}\n# Heading\n  ---\n",
            "{{ input.separator }}\n# Heading\n{{ input.heading }}---\n",
            "---\ntitle: '{{ input.heading }}'\n---\n{{ input.full }}",
            "***\n{{ input.full }}",
        ] {
            fs::write(root.join("note.md"), template).unwrap();
            let errors = crate::check_workspace(&root).diagnostics;
            assert!(errors.is_empty(), "{template} {errors:?}");
            assert!(
                create_preview(&root, "notes", inputs.clone())
                    .unwrap()
                    .target
                    .writable
            );
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn check_template_preserves_provable_delimiters_in_partial_defaults() {
        let root = template_check_fixture(
            "template-partial-defaults",
            "    title: {type: string}
    data: {type: const, value: [expected]}",
            r#"    heading: {required: true}
    wrapper: {default: "---\ntitle: {{ input.heading }}\n---\nBody"}
    alias: {default: '{{ input.wrapper }}'}
    start: {default: "---\r\ntitle: {{ input.heading }}"}
    end: {default: "{{ input.heading }}\r\n---  \r\n"}
    maybe: {default: "---{{ input.heading }}\ntext\n---"}
    suffix: {default: "---\ntext\n{{ input.heading }}---"}
    slug: {default: '{{ input.wrapper }}', transform: slugify}"#,
        );
        let inputs = BTreeMap::from([("heading".into(), Value::from("Probe"))]);
        for template in [
            "{{ input.wrapper }}",
            "{{ input.alias }}",
            "{{ input.start }}\r\n---\r\n",
            "---\r\n{{ input.end }}",
            "{{ input.start }}\r\n{{ input.end }}",
        ] {
            fs::write(root.join("note.md"), template).unwrap();
            let errors = crate::check_workspace(&root).diagnostics;
            assert_eq!(errors.len(), 1, "{template}: {errors:?}");
            assert_eq!(errors[0].code, "template.structuredInvalid");
            assert!(errors[0].actual.is_none());
            let error = create_preview(&root, "notes", inputs.clone()).unwrap_err();
            assert_eq!(
                super::operation_error_diagnostic(error).code,
                errors[0].code
            );
            assert!(create_entry(&root, "notes", inputs.clone()).is_err());
            assert!(!root.join("notes/test.md").exists());
        }
        let mut overridden = inputs.clone();
        overridden.insert("wrapper".into(), Value::from("Safe body"));
        fs::write(root.join("note.md"), "{{ input.alias }}").unwrap();
        assert!(
            create_preview(&root, "notes", overridden)
                .unwrap()
                .target
                .writable
        );

        for template in [
            "{{ input.maybe }}",
            "{{ input.suffix }}",
            "{{ input.slug }}",
            "***\n{{ input.alias }}",
            "---\ntitle: Document\n---\n{{ input.alias }}",
        ] {
            fs::write(root.join("note.md"), template).unwrap();
            let errors = crate::check_workspace(&root).diagnostics;
            assert!(errors.is_empty(), "{template}: {errors:?}");
            assert!(
                create_preview(&root, "notes", inputs.clone())
                    .unwrap()
                    .target
                    .writable
            );
        }
        // Partially known text must never become a literal for schema comparisons.
        let errors =
            check_template_fields(&root, "data: ['{{ input.alias }}', 'x{{ input.start }}']");
        assert!(errors.is_empty(), "{errors:?}");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn check_template_config_references_and_unreadable_files() {
        let root = fixture_root("check-template-config");
        copy_starter_workspace(&root);
        let source = ".forma/spaces/notes.md";
        let config = root.join(source);
        let original = fs::read_to_string(&config).unwrap();
        fs::write(
            &config,
            original
                .replace("input.slug", "input.missing")
                .replace("input.title", "runtime.values.missing")
                .replace(
                    "directory: \"notes\"",
                    "directory: \"notes/{{ input.folder }}\"",
                ),
        )
        .unwrap();
        let path = ".forma/spaces/templates/note.md";
        fs::write(root.join(path), [0xff]).unwrap();
        let result = crate::check_workspace(&root);
        for field in [
            "create.filename",
            "create.directory",
            "create.inputs.slug.default",
        ] {
            assert!(
                result
                    .diagnostics
                    .iter()
                    .any(|d| d.code == "placeholder.unresolved"
                        && d.path.as_deref() == Some(source)
                        && d.location
                            == Some(crate::DiagnosticLocation::Config {
                                field: field.into()
                            })),
                "{result:?}"
            );
        }
        assert!(
            result
                .diagnostics
                .iter()
                .any(|d| d.code == "template.unreadable" && d.path.as_deref() == Some(path))
        );
        fs::remove_file(root.join(path)).unwrap();
        let result = crate::check_workspace(&root);
        assert!(
            result
                .diagnostics
                .iter()
                .any(|d| d.code == "config.templateMissing")
        );
        assert!(
            !result
                .diagnostics
                .iter()
                .any(|d| d.code == "template.unreadable")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn markdown_templates_reject_invalid_metadata_before_writing() {
        let root = fixture_root("invalid-markdown-template");
        copy_starter_workspace(&root);
        let path = ".forma/spaces/templates/note.md";
        for template in [
            "---\ntitle: [\n---\nBody",
            "---\ntitle: '{{ input.title }}'\nBody",
            "---\r\n# metadata\r\ntitle: [\r\n",
            "---\n? title\n: Test\n",
            "---\r\n# metadata\r\n? title\r\n: '{{ input.title }}'\r\n",
            "---\n{\"title\":\"test\"}\n",
            "---\n- '{{ input.title }}'\n---\nBody",
            "---\n'{{ input.title }}': bad\n---\n",
            "---\n!tag title: value\n---\n",
            "---\ntitle: !tag value\n---\n",
            "---\nitems: [!tag value]\n---\n",
            "---\n!tag {title: Sample}\n---\n",
            "---\ntitle: {{ input.title }}\n---\n",
        ] {
            fs::write(root.join(path), template).unwrap();
            let check = crate::check_workspace(&root);
            assert!(
                check
                    .diagnostics
                    .iter()
                    .any(|d| d.code == "template.structuredInvalid"
                        && d.path.as_deref() == Some(path)),
                "{check:?}"
            );
            let inputs = BTreeMap::from([("title".into(), Value::String("Review".into()))]);
            for error in [
                create_preview(&root, "notes", inputs.clone()).unwrap_err(),
                create_entry(&root, "notes", inputs).unwrap_err(),
            ] {
                let diagnostic = super::operation_error_diagnostic(error);
                assert_eq!(diagnostic.code, "template.structuredInvalid", "{template}");
                assert_eq!(diagnostic.path.as_deref(), Some(path));
            }
            assert!(!root.join("notes/review.md").exists());
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn create_preview_reports_the_configuration_diagnostic_that_blocks_it() {
        let root = fixture_root("create-blocked-by-config");
        copy_starter_workspace(&root);
        fs::create_dir_all(root.join(".forma/local")).unwrap();
        fs::write(
            root.join(".forma/local/duplicate-types.md"),
            "---\nschemaVersion: 1\ntypes:\n  member:\n    kind: entryRef\n    source: .forma/spaces/members\n---\n\n# Duplicate Types\n",
        )
        .unwrap();

        let error = create_preview(
            &root,
            "notes",
            [("title".to_string(), Value::String("Blocked".to_string()))].into(),
        )
        .unwrap_err();

        let OperationError::Blocked(diagnostic) = error else {
            panic!("expected the blocking configuration diagnostic to be reported");
        };
        assert_eq!(diagnostic.code, "config.type.duplicate");
        assert_eq!(
            diagnostic.path.as_deref(),
            Some(".forma/local/duplicate-types.md")
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn create_preview_reports_conflicts_and_matches_create_source() {
        let root = fixture_root("create-preview-conflict");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        let notes_config_path = root.join(".forma/spaces/notes.md");
        let notes_config = fs::read_to_string(&notes_config_path).unwrap();
        fs::write(
            &notes_config_path,
            notes_config.replace(
                "default: \"{{ runtime.values.currentDateTime }}\"",
                "default: \"fixed-time\"",
            ),
        )
        .unwrap();
        let inputs = [(
            "title".to_string(),
            Value::String("Preview Parity".to_string()),
        )]
        .into();

        let preview = create_preview(&root, "notes", inputs).unwrap();
        let created = create_entry(
            &root,
            "notes",
            [(
                "title".to_string(),
                Value::String("Preview Parity".to_string()),
            )]
            .into(),
        )
        .unwrap();
        let written = fs::read_to_string(root.join(&created.created.path)).unwrap();
        assert_eq!(preview.target.path, created.created.path);
        assert_eq!(preview.content.source, written);

        let conflict = create_preview(
            &root,
            "notes",
            [(
                "title".to_string(),
                Value::String("Preview Parity".to_string()),
            )]
            .into(),
        )
        .unwrap();
        assert_eq!(conflict.status, OperationStatus::Warning);
        assert!(conflict.target.conflict);
        assert!(!conflict.target.writable);
        assert!(
            conflict
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "create.pathConflict")
        );
        assert_eq!(
            fs::read_to_string(root.join(&created.created.path)).unwrap(),
            written
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn create_rejects_the_same_schema_error_reported_by_preview() {
        let root = fixture_root("create-preview-schema");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join(".forma/spaces/templates/note.md"),
            "---\ntitle: \"{{ input.title }}\"\ncreatedAt:\n  - invalid\n---\n\n# {{ input.title }}\n",
        )
        .unwrap();
        let inputs = BTreeMap::from([(
            "title".to_string(),
            Value::String("Schema Preview".to_string()),
        )]);

        let preview = create_preview(&root, "notes", inputs.clone()).unwrap();
        assert_eq!(preview.status, OperationStatus::Failed);
        assert!(preview.target.writable);
        assert!(
            preview
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "schema.type.invalid")
        );
        assert!(!root.join("notes/schema-preview.md").exists());

        let error = create_entry(&root, "notes", inputs).unwrap_err();
        assert_eq!(
            super::operation_error_diagnostic(error),
            preview.diagnostics[0]
        );
        assert!(!root.join("notes/schema-preview.md").exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn create_preview_rejects_symlinked_output_parent_without_writing() {
        use std::os::unix::fs::symlink;

        let root = fixture_root("create-preview-output-symlink");
        let outside = fixture_root("create-preview-output-symlink-outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        copy_starter_workspace(&root);
        fs::remove_dir_all(root.join("notes")).unwrap();
        symlink(&outside, root.join("notes")).unwrap();

        let error = create_preview(
            &root,
            "notes",
            [(
                "title".to_string(),
                Value::String("Unsafe Preview".to_string()),
            )]
            .into(),
        )
        .unwrap_err();

        assert!(matches!(
            error,
            OperationError::Boundary(WorkspaceBoundaryError::Symlink { .. })
        ));
        assert!(!outside.join("unsafe-preview.md").exists());

        fs::remove_dir_all(root).unwrap();
        fs::remove_dir_all(outside).unwrap();
    }

    #[test]
    fn create_entry_uses_starter_templates() {
        let root = fixture_root("create-starter-templates");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);

        create_entry(
            &root,
            "notes",
            [(
                "title".to_string(),
                Value::String("Created Note".to_string()),
            )]
            .into(),
        )
        .unwrap();
        create_entry(
            &root,
            "tasks",
            [(
                "title".to_string(),
                Value::String("Created Task".to_string()),
            )]
            .into(),
        )
        .unwrap();
        create_entry(
            &root,
            "members",
            [(
                "name".to_string(),
                Value::String("Created Member".to_string()),
            )]
            .into(),
        )
        .unwrap();

        let task = fs::read_to_string(root.join("tasks/created-task.md")).unwrap();
        assert!(root.join("notes/created-note.md").is_file());
        assert!(root.join("members/created-member.md").is_file());
        let fields = FormaMarkdownDocument::parse(&task)
            .frontmatter
            .value
            .unwrap();
        assert_eq!(fields["priority"].as_str(), Some("medium"));
        assert!(fields.get("dueDate").is_none());
        assert!(root.join(".forma/views/tasks.md").is_file());
        assert!(root.join(".forma/spaces/templates/guideline.md").is_file());
        assert!(root.join("tasks").is_dir());
        assert!(root.join("members").is_dir());
        assert!(root.join("guidelines").is_dir());
        assert!(!root.join("todos").exists());
        assert!(!root.join("users").exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn create_entry_renders_directory_and_filename_templates_with_same_inputs() {
        let root = fixture_root("create-directory-template");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join(".forma/spaces/notes.md"),
            r#"---
schemaVersion: 1
kind: term
taxonomy: spaces
title: Notes
include:
  - notes/**/*.md
create:
  directory: "notes/{{ input.collection }}"
  filename: "{{ input.slug }}.md"
  template: .forma/spaces/templates/note.md
  inputs:
    title:
      required: true
    collection:
      required: true
      transform: slugify
    summary:
      default: ""
    slug:
      default: "{{ input.title }}"
      transform: slugify
    createdAt:
      default: "{{ runtime.values.currentDateTime }}"
    updatedAt:
      default: "{{ runtime.values.currentDateTime }}"
conventions:
  titleField: fields.title
  summaryField: fields.summary
---

# Notes
"#,
        )
        .unwrap();

        let result = create_entry(
            &root,
            "notes",
            [
                (
                    "title".to_string(),
                    Value::String("Directory Template".to_string()),
                ),
                (
                    "collection".to_string(),
                    Value::String("Research Notes".to_string()),
                ),
            ]
            .into(),
        )
        .unwrap();

        assert_eq!(
            result.created.path,
            "notes/research-notes/directory-template.md"
        );
        assert!(
            root.join("notes/research-notes/directory-template.md")
                .is_file()
        );
        assert!(!root.join("notes/{{ input.collection }}").exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn create_entry_rejects_unresolved_directory_template() {
        let root = fixture_root("create-directory-template-unresolved");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join(".forma/spaces/notes.md"),
            r#"---
schemaVersion: 1
kind: term
taxonomy: spaces
title: Notes
include:
  - notes/**/*.md
create:
  directory: "notes/{{ input.collection }}"
  filename: "{{ input.slug }}.md"
  template: .forma/spaces/templates/note.md
  inputs:
    title:
      required: true
    summary:
      default: ""
    slug:
      default: "{{ input.title }}"
      transform: slugify
    createdAt:
      default: "{{ runtime.values.currentDateTime }}"
    updatedAt:
      default: "{{ runtime.values.currentDateTime }}"
conventions:
  titleField: fields.title
  summaryField: fields.summary
---

# Notes
"#,
        )
        .unwrap();

        let error = create_entry(
            &root,
            "notes",
            [(
                "title".to_string(),
                Value::String("Directory Template".to_string()),
            )]
            .into(),
        )
        .unwrap_err();

        assert!(matches!(
            error,
            OperationError::InvalidInput(field) if field == "directory"
        ));
        assert!(!root.join("notes/{{ input.collection }}").exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn create_entry_rejects_template_symlinks() {
        use std::os::unix::fs::symlink;

        let root = fixture_root("create-template-symlink");
        let outside = fixture_root("create-template-symlink-outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        copy_starter_workspace(&root);
        let template = root.join(".forma/spaces/templates/note.md");
        fs::remove_file(&template).unwrap();
        fs::write(outside.join("note.md"), "# Outside template\n").unwrap();
        symlink(outside.join("note.md"), &template).unwrap();

        let error = create_entry(
            &root,
            "notes",
            [(
                "title".to_string(),
                Value::String("Unsafe Template".to_string()),
            )]
            .into(),
        )
        .unwrap_err();

        let OperationError::Blocked(diagnostic) = error else {
            panic!("expected the blocking diagnostic to be reported");
        };
        assert!(matches!(diagnostic.severity, DiagnosticSeverity::Error));
        assert_eq!(
            diagnostic.code, "config.pathBoundary",
            "the rejection must be the symlink boundary, not any unrelated workspace error"
        );
        assert!(!root.join("notes/unsafe-template.md").exists());

        fs::remove_dir_all(root).unwrap();
        fs::remove_dir_all(outside).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn create_entry_rejects_symlinked_output_parent() {
        use std::os::unix::fs::symlink;

        let root = fixture_root("create-output-symlink");
        let outside = fixture_root("create-output-symlink-outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        copy_starter_workspace(&root);
        fs::remove_dir_all(root.join("notes")).unwrap();
        symlink(&outside, root.join("notes")).unwrap();

        let error = create_entry(
            &root,
            "notes",
            [(
                "title".to_string(),
                Value::String("Unsafe Output".to_string()),
            )]
            .into(),
        )
        .unwrap_err();

        assert!(matches!(
            error,
            OperationError::Boundary(WorkspaceBoundaryError::Symlink { .. })
        ));
        assert!(!outside.join("unsafe-output.md").exists());

        fs::remove_dir_all(root).unwrap();
        fs::remove_dir_all(outside).unwrap();
    }

    #[test]
    fn files_list_returns_workspace_files_with_neutral_kinds() {
        let root = fixture_root("workspace-file-kinds");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        create_entry(
            &root,
            "notes",
            [(
                "title".to_string(),
                Value::String("Neutral File Model".to_string()),
            )]
            .into(),
        )
        .unwrap();

        let result = list_files(&root).unwrap();

        let knowledge = result
            .files
            .iter()
            .find(|file| file.path == "notes/neutral-file-model.md")
            .unwrap();
        assert_eq!(knowledge.kind, WorkspaceFileKind::Content);
        let knowledge_json = serde_json::to_value(knowledge).unwrap();
        assert_eq!(knowledge_json["kind"], serde_json::json!("content"));
        assert_eq!(knowledge.space.as_deref(), Some("notes"));
        assert_eq!(knowledge.title.as_deref(), Some("Neutral File Model"));

        assert!(
            result
                .files
                .iter()
                .any(|file| { file.path == ".forma.md" && file.kind == WorkspaceFileKind::Config })
        );
        assert!(result.files.iter().any(|file| {
            file.path == ".forma/views/notes.md" && file.kind == WorkspaceFileKind::View
        }));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn files_list_reports_media_type_and_resource_preview_features() {
        let root = fixture_root("workspace-file-media-types");
        fs::create_dir_all(root.join("assets")).unwrap();
        copy_starter_workspace(&root);
        let notes_config = root.join(".forma/spaces/notes.md");
        let source = fs::read_to_string(&notes_config).unwrap();
        fs::write(
            &notes_config,
            source.replace(
                "include:\n  - \"notes/**/*.md\"",
                "include:\n  - \"notes/**/*.md\"\n  - \"assets/**/*\"",
            ),
        )
        .unwrap();
        fs::write(root.join("assets/logo.png"), b"\x89PNG\r\n\x1a\n").unwrap();
        fs::write(root.join("assets/clip.mp3"), b"ID3").unwrap();
        fs::write(root.join("assets/demo.mp4"), b"\0\0\0\x18ftypmp42").unwrap();
        fs::write(root.join("assets/data.json"), br#"{"ok":true}"#).unwrap();

        let result = list_files(&root).unwrap();

        let logo = result
            .files
            .iter()
            .find(|file| file.path == "assets/logo.png")
            .unwrap();
        assert_eq!(logo.kind, WorkspaceFileKind::Resource);
        assert_eq!(logo.media_type, "image/png");
        assert_eq!(logo.features, vec![WorkspaceFileFeature::PreviewMedia]);
        let logo_json = serde_json::to_value(logo).unwrap();
        assert_eq!(logo_json["kind"], serde_json::json!("resource"));
        assert_eq!(logo_json["mediaType"], serde_json::json!("image/png"));
        assert_eq!(logo_json["features"], serde_json::json!(["preview.media"]));

        let clip = result
            .files
            .iter()
            .find(|file| file.path == "assets/clip.mp3")
            .unwrap();
        assert_eq!(clip.media_type, "audio/mpeg");
        assert_eq!(clip.features, vec![WorkspaceFileFeature::PreviewMedia]);

        let demo = result
            .files
            .iter()
            .find(|file| file.path == "assets/demo.mp4")
            .unwrap();
        assert_eq!(demo.media_type, "video/mp4");
        assert_eq!(demo.features, vec![WorkspaceFileFeature::PreviewMedia]);

        let data = result
            .files
            .iter()
            .find(|file| file.path == "assets/data.json")
            .unwrap();
        assert_eq!(data.kind, WorkspaceFileKind::Resource);
        assert_eq!(data.media_type, "application/json");
        assert_eq!(data.features, vec![WorkspaceFileFeature::RenderSource]);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn files_list_classifies_templates_from_space_configuration() {
        let root = fixture_root("files-list-configured-template");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join(".forma/spaces/notes.md"),
            "---\nschemaVersion: 1\nkind: term\ntaxonomy: spaces\ntitle: Notes\ninclude:\n  - notes/**/*.md\ncreate:\n  directory: notes\n  filename: \"{{ input.slug }}.md\"\n  template: templates/note.md\n  inputs:\n    title:\n      required: true\nconventions:\n  titleField: fields.title\n  summaryField: fields.summary\n---\n\n# Notes\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("templates")).unwrap();
        fs::write(
            root.join("templates/note.md"),
            "---\ntitle: Template\n---\n",
        )
        .unwrap();

        let result = list_files(&root).unwrap();

        let template = result
            .files
            .iter()
            .find(|file| file.path == "templates/note.md")
            .unwrap();
        assert_eq!(template.kind, WorkspaceFileKind::Template);

        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn files_list_does_not_follow_template_or_logo_symlinks() {
        use std::os::unix::fs::symlink;

        let root = fixture_root("files-list-symlink-known-paths");
        let outside = fixture_root("files-list-symlink-known-paths-outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        copy_starter_workspace(&root);

        fs::create_dir_all(root.join("assets")).unwrap();
        fs::write(outside.join("logo.svg"), "<svg></svg>").unwrap();
        let logo = root.join("assets/logo.svg");
        if fs::symlink_metadata(&logo).is_ok() {
            fs::remove_file(&logo).unwrap();
        }
        symlink(outside.join("logo.svg"), &logo).unwrap();

        let template = root.join(".forma/spaces/templates/note.md");
        fs::remove_file(&template).unwrap();
        fs::write(
            outside.join("note.md"),
            "---\ntitle: Outside Template\n---\n",
        )
        .unwrap();
        symlink(outside.join("note.md"), &template).unwrap();

        let result = list_files(&root).unwrap();

        assert!(
            result
                .files
                .iter()
                .all(|file| file.path != "assets/logo.svg"
                    && file.path != ".forma/spaces/templates/note.md")
        );

        fs::remove_dir_all(root).unwrap();
        fs::remove_dir_all(outside).unwrap();
    }

    #[test]
    fn files_list_includes_explicit_config_sources_regardless_of_directory_name() {
        let root = fixture_root("files-list-forma-local-import");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::create_dir_all(root.join(".forma/local")).unwrap();
        fs::write(
            root.join(".forma/local/profile.md"),
            "---\nspaces: {}\n---\n",
        )
        .unwrap();

        let result = list_files(&root).unwrap();

        let imported_config = result
            .files
            .iter()
            .find(|file| file.path == ".forma/local/profile.md")
            .expect("explicitly imported config source should be listed");
        assert_eq!(imported_config.kind, WorkspaceFileKind::Markdown);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn files_list_ignores_files_outside_configured_includes() {
        let root = fixture_root("files-list-gitignore-not-special");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(root.join(".gitignore"), "private/\n").unwrap();
        fs::create_dir_all(root.join("private")).unwrap();
        fs::write(root.join("private/secret.md"), "# Secret\n").unwrap();

        let result = list_files(&root).unwrap();

        assert!(
            result
                .files
                .iter()
                .all(|file| file.path != "private/secret.md")
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn raw_workspace_path_policy_excludes_config_entry_path() {
        assert!(!is_raw_workspace_path_allowed(".forma.md"));
        assert!(is_raw_workspace_path_allowed(".forma/local/profile.md"));
        assert!(is_raw_workspace_path_allowed(".forma/assets/logo.svg"));
        assert!(is_raw_workspace_path_allowed("notes/public.md"));
    }

    #[test]
    fn public_workspace_paths_exclude_config_sources_not_forma_directory_names() {
        let root = fixture_root("public-forma-assets");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::create_dir_all(root.join(".forma/assets")).unwrap();
        fs::create_dir_all(root.join(".forma/local")).unwrap();
        fs::write(root.join(".forma/assets/logo.svg"), "<svg></svg>").unwrap();
        fs::write(
            root.join(".forma/local/profile.md"),
            "---\nworkspace:\n  timezone: Europe/Paris\n---\n",
        )
        .unwrap();

        assert!(is_public_workspace_path_allowed(
            &root,
            ".forma/assets/logo.svg"
        ));
        assert!(!is_public_workspace_path_allowed(&root, ".forma.md"));
        assert!(!is_public_workspace_path_allowed(
            &root,
            ".forma/views/notes.md"
        ));
        assert!(!is_public_workspace_path_allowed(
            &root,
            ".forma/local/profile.md"
        ));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn public_workspace_paths_fail_closed_when_config_cannot_be_loaded() {
        let root = fixture_root("public-path-invalid-config");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::create_dir_all(root.join(".forma/assets")).unwrap();
        fs::write(root.join(".forma/assets/logo.svg"), "<svg></svg>").unwrap();
        fs::write(root.join(".forma.md"), "---\nworkspace: [\n---\n").unwrap();

        assert!(!is_public_workspace_path_allowed(
            &root,
            ".forma/assets/logo.svg"
        ));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn public_workspace_paths_fail_closed_when_import_inventory_is_incomplete() {
        let root = fixture_root("public-path-invalid-import");
        copy_starter_workspace(&root);
        let config_path = root.join(".forma.md");
        let original = fs::read_to_string(&config_path).unwrap();
        assert!(original.contains("imports:\n"));
        fs::write(
            &config_path,
            original.replace("imports:\n", "imports:\n  - 'profiles/[invalid.md'\n"),
        )
        .unwrap();
        assert!(super::config_source_paths(&root).is_err());
        assert!(!is_public_workspace_path_allowed(&root, "notes/public.md"));

        fs::write(config_path, original).unwrap();
        assert!(is_public_workspace_path_allowed(&root, "notes/public.md"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn file_references_returns_outgoing_references_and_backlinks() {
        let root = fixture_root("references-list");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("notes/alpha.md"),
            "---\nkind: note\ntitle: Alpha\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Alpha\n\nSee [[notes/beta|Beta]] and [External Guide](https://example.com/guide). Repeat [[notes/beta|Beta again]].\n",
        )
        .unwrap();
        fs::write(
            root.join("notes/beta.md"),
            "---\nkind: note\ntitle: Beta\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Beta\n",
        )
        .unwrap();
        fs::write(
            root.join("notes/gamma.md"),
            "---\nkind: note\ntitle: Gamma\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Gamma\n\nBack to [[notes/alpha]].\n",
        )
        .unwrap();

        let result = list_file_references(&root, "notes/alpha.md").unwrap();

        assert_eq!(result.operation, "file.references");
        assert_eq!(result.status, OperationStatus::Passed);
        assert_eq!(result.file.path, "notes/alpha.md");
        assert_eq!(result.file.title.as_deref(), Some("Alpha"));
        assert_eq!(result.outgoing.len(), 2);
        assert_eq!(
            result
                .outgoing
                .iter()
                .map(|reference| reference.target_path.as_str())
                .collect::<Vec<_>>(),
            vec!["notes/beta.md", "https://example.com/guide"]
        );
        let beta = result
            .outgoing
            .iter()
            .find(|reference| reference.target_path == "notes/beta.md")
            .unwrap();
        assert_eq!(beta.source_path, "notes/alpha.md");
        assert_eq!(beta.target_title.as_deref(), Some("Beta"));
        assert_eq!(beta.intent, ReferenceIntent::Link);
        let external = result
            .outgoing
            .iter()
            .find(|reference| reference.target_path == "https://example.com/guide")
            .unwrap();
        assert_eq!(external.source_path, "notes/alpha.md");
        assert_eq!(external.target_title.as_deref(), Some("External Guide"));
        assert_eq!(external.intent, ReferenceIntent::Link);
        assert_eq!(result.backlinks.len(), 1);
        assert_eq!(result.backlinks[0].source_path, "notes/gamma.md");
        assert_eq!(result.backlinks[0].source_title.as_deref(), Some("Gamma"));
        assert_eq!(result.backlinks[0].target_path, "notes/alpha.md");

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn file_references_reports_only_selected_document_diagnostics() {
        let root = fixture_root("references-scoped-diagnostics");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("notes/source.md"),
            "---\nkind: note\ntitle: Source\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Source\n",
        )
        .unwrap();
        fs::write(
            root.join("notes/broken.md"),
            "---\nkind: note\nsummary: Missing title\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Broken\n",
        )
        .unwrap();

        let result = list_file_references(&root, "notes/source.md").unwrap();

        assert_eq!(result.status, OperationStatus::Passed);
        assert!(result.diagnostics.is_empty());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn file_references_returns_empty_relationships_for_isolated_entries() {
        let root = fixture_root("references-empty");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("notes/solo.md"),
            "---\nkind: note\ntitle: Solo\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Solo\n",
        )
        .unwrap();

        let result = list_file_references(&root, "notes/solo.md").unwrap();

        assert_eq!(result.operation, "file.references");
        assert_eq!(result.status, OperationStatus::Passed);
        assert!(result.outgoing.is_empty());
        assert!(result.backlinks.is_empty());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn file_references_rejects_missing_entries() {
        let root = fixture_root("references-missing");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);

        assert!(matches!(
            list_file_references(&root, "notes/missing.md"),
            Err(OperationError::EntryNotFound)
        ));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reference_resolve_handles_relative_paths_and_heading_fragments() {
        let root = fixture_root("reference-resolve");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("notes/source.md"),
            "---\nkind: note\ntitle: Source\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Source\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("notes/guides")).unwrap();
        fs::write(
            root.join("notes/guides/target.md"),
            "---\nkind: note\ntitle: Target\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Target\n\n## Getting Started\n",
        )
        .unwrap();

        let result = resolve_reference(
            &root,
            "notes/source.md",
            "guides/target.md#Getting Started",
            ReferenceIntent::Link,
            None,
        )
        .unwrap();

        assert_eq!(result.status, OperationStatus::Passed);
        let target = result.target.unwrap();
        assert_eq!(target.path, "notes/guides/target.md");
        assert_eq!(target.fragment.as_deref(), Some("Getting Started"));
        assert!(target.fragment_location.is_some());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn root_relative_markdown_resolves_from_the_workspace_in_index_and_operations() {
        let root = fixture_root("root-relative-markdown-reference");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::create_dir_all(root.join("notes/notes")).unwrap();
        for path in [
            "notes/target.md",
            "notes/notes/target.md",
            "notes/notes/only-nested.md",
        ] {
            fs::write(root.join(path), "# Target\n").unwrap();
        }
        let source =
            "# Source\n\n[Root](/notes/target.md)\n\n[Missing root](/notes/only-nested.md)\n";
        fs::write(root.join("notes/source.md"), source).unwrap();

        let snapshot = WorkspaceSnapshot::load(&root).unwrap();
        let entry = snapshot
            .discovery()
            .index
            .entries
            .iter()
            .find(|entry| entry.path == "notes/source.md")
            .unwrap();
        assert_eq!(entry.refs.len(), 1);
        assert_eq!(entry.refs[0].target_path, "notes/target.md");

        let analysis = snapshot.analyze_document("notes/source.md", source);
        for (reference, expected) in analysis
            .references
            .iter()
            .zip([Some("notes/target.md"), None])
        {
            let resolved = snapshot
                .resolve_document_reference("notes/source.md", reference)
                .unwrap();
            assert_eq!(
                resolved.target.as_ref().map(|target| target.path.as_str()),
                expected
            );
        }
        let resolved = snapshot
            .resolve_reference(
                "notes/source.md",
                "/notes/target.md",
                ReferenceIntent::Link,
                None,
            )
            .unwrap();
        assert_eq!(resolved.target.unwrap().path, "notes/target.md");

        let site = crate::build_static_site_snapshot_with_root_path(&root, "/preview").unwrap();
        let entry = site
            .entries
            .iter()
            .find(|entry| entry.path == "notes/source.md")
            .unwrap();
        assert!(entry.markdown.contains("[Root](/preview/notes/target.md)"));
        assert!(
            entry
                .markdown
                .contains("[Missing root](/notes/only-nested.md)")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn document_reference_resolve_preserves_markdown_filename_syntax() {
        let root = fixture_root("document-reference-filename-syntax");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        for name in [
            "!bang.md",
            "pipe|name.md",
            "hash#.md",
            "query?.md",
            "literal%21.md",
            "target.md",
        ] {
            fs::write(root.join("notes").join(name), "# Target\n\n## Bang title\n").unwrap();
        }
        let source = "# Source\n\n[Bang](!bang.md#bang-title)\n[Encoded bang](%21bang.md#bang-title)\n[Pipe](./pipe|name.md#bang-title)\n[Encoded pipe](./pipe%7Cname.md#bang-title)\n[Hash](./hash%23.md#bang-title)\n[Query](./query%3F.md?download=1#bang-title)\n[Percent](./literal%2521.md#bang-title)\n[[target#Bang title|Alias]]\n![[target#Bang title]]\n";
        fs::write(root.join("notes/source.md"), source).unwrap();
        let snapshot = WorkspaceSnapshot::load(&root).unwrap();
        let analysis = snapshot.analyze_document("notes/source.md", source);
        let expected_paths = [
            "!bang.md",
            "!bang.md",
            "pipe|name.md",
            "pipe|name.md",
            "hash#.md",
            "query?.md",
            "literal%21.md",
            "target.md",
            "target.md",
        ];
        assert_eq!(analysis.references.len(), expected_paths.len());
        for (reference, path) in analysis.references.iter().zip(expected_paths) {
            let result = snapshot
                .resolve_document_reference("notes/source.md", reference)
                .unwrap();
            assert_eq!(
                result.status,
                OperationStatus::Passed,
                "{}: {:?}",
                reference.raw_target,
                result.diagnostics
            );
            let target = result.target.unwrap();
            assert_eq!(target.path, format!("notes/{path}"));
            assert!(
                target.fragment_location.is_some(),
                "{}",
                reference.raw_target
            );
        }
        for raw in [
            "[[target#Bang title|Alias]]",
            "![[target#Bang title|Alias]]",
        ] {
            let result = snapshot
                .resolve_reference("notes/source.md", raw, ReferenceIntent::Link, None)
                .unwrap();
            assert_eq!(result.status, OperationStatus::Passed);
            assert_eq!(result.target.unwrap().path, "notes/target.md");
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reference_resolve_reports_ambiguity_without_guessing() {
        let root = fixture_root("reference-resolve-ambiguous");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("notes/source.md"),
            "---\nkind: note\ntitle: Source\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Source\n",
        )
        .unwrap();
        for directory in ["notes/a", "notes/b"] {
            fs::create_dir_all(root.join(directory)).unwrap();
            fs::write(
                root.join(directory).join("same.md"),
                format!("---\nkind: note\ntitle: {directory}\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Same\n"),
            )
            .unwrap();
        }

        let result = resolve_reference(
            &root,
            "notes/source.md",
            "same",
            ReferenceIntent::Reference,
            None,
        )
        .unwrap();

        assert_eq!(result.status, OperationStatus::Failed);
        assert!(result.target.is_none());
        assert_eq!(result.candidates.len(), 2);
        assert_eq!(result.diagnostics[0].code, "reference.ambiguous");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reference_resolve_uses_schema_informed_semantic_references() {
        let root = fixture_root("reference-resolve-semantic");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("members/tiscs.md"),
            "---\nname: Tiscs\ndescription: \"\"\nresponsibilities: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\nupdatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Tiscs\n",
        )
        .unwrap();
        fs::write(
            root.join("notes/tiscs.md"),
            "---\ntitle: Tiscs Note\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\nupdatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Tiscs Note\n",
        )
        .unwrap();
        fs::write(
            root.join("tasks/source.md"),
            "---\ntitle: Source\nsummary: \"\"\nstatus: todo\npriority: medium\nowners: []\nassignees: [tiscs]\nreviewers: []\nblockedBy: []\ndueDate: \"\"\n---\n\n# Source\n",
        )
        .unwrap();

        let result = resolve_reference(
            &root,
            "tasks/source.md",
            "tiscs",
            ReferenceIntent::Reference,
            None,
        )
        .unwrap();

        assert_eq!(result.status, OperationStatus::Passed);
        assert_eq!(
            result.target.map(|target| target.path),
            Some("members/tiscs.md".to_string())
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_session_reuses_snapshot_and_resolves_unsaved_frontmatter_references() {
        let root = fixture_root("workspace-session-unsaved");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("members/sam-rivera.md"),
            "---\nname: Sam Rivera\ndescription: \"\"\n---\n\n# Sam Rivera\n",
        )
        .unwrap();
        fs::write(
            root.join("notes/sam-rivera.md"),
            "---\ntitle: Sam Note\nsummary: \"\"\n---\n\n# Sam Note\n",
        )
        .unwrap();

        let mut session = WorkspaceSession::load(&root).unwrap();
        let analysis = session
            .set_document(
                "tasks/unsaved.md",
                "---\ntitle: Unsaved\nsummary: \"\"\nowners:\n  - Sam Rivera\n---\n\n# Unsaved\n"
                    .to_string(),
            )
            .unwrap();
        let reference = analysis.references.first().unwrap();
        let result = session
            .resolve_document_reference("tasks/unsaved.md", reference)
            .unwrap();
        for _ in 0..20 {
            assert!(
                session
                    .resolve_document_reference("tasks/unsaved.md", reference)
                    .unwrap()
                    .target
                    .is_some()
            );
        }

        assert_eq!(session.snapshot_build_count(), 1);
        assert_eq!(session.document_analysis_count(), 1);
        assert_eq!(reference.target, "sam-rivera");
        assert_eq!(reference.target_space.as_deref(), Some("members"));
        assert_eq!(
            result.target.map(|target| target.path),
            Some("members/sam-rivera.md".to_string())
        );

        session.rebuild_snapshot().unwrap();
        assert_eq!(session.snapshot_build_count(), 2);
        assert_eq!(session.document_analysis_count(), 2);
        assert_eq!(
            session
                .document_analysis("tasks/unsaved.md")
                .unwrap()
                .references
                .len(),
            1
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_session_aggregates_editor_diagnostics_with_reference_spans() {
        let root = fixture_root("workspace-session-document-diagnostics");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("members/sam-rivera.md"),
            "---\nname: Sam Rivera\ndescription: \"\"\n---\n\n# Sam Rivera\n",
        )
        .unwrap();
        for directory in ["notes/a", "notes/b"] {
            fs::create_dir_all(root.join(directory)).unwrap();
            fs::write(
                root.join(directory).join("same.md"),
                format!("---\ntitle: {directory}\nsummary: \"\"\n---\n\n# Same\n"),
            )
            .unwrap();
        }

        let source = "---\ntitle: Unsaved\nsummary: \"\"\n---\n\n[[missing]]\n[[same]]\n[[members/sam-rivera#Missing heading]]\n[Native missing](missing.md)\n";
        let mut session = WorkspaceSession::load(&root).unwrap();
        session
            .set_document("tasks/unsaved.md", source.to_string())
            .unwrap();
        let analyses = session.document_analysis_count();
        let diagnostics = session.document_diagnostics("tasks/unsaved.md").unwrap();
        let reference_diagnostics = diagnostics
            .iter()
            .filter(|item| item.diagnostic.code.starts_with("reference."))
            .collect::<Vec<_>>();

        assert_eq!(reference_diagnostics.len(), 3);
        assert_eq!(
            reference_diagnostics
                .iter()
                .map(|item| item.diagnostic.code.as_str())
                .collect::<Vec<_>>(),
            vec![
                "reference.unresolved",
                "reference.ambiguous",
                "reference.fragmentUnresolved",
            ]
        );
        assert_eq!(
            reference_diagnostics
                .iter()
                .map(|item| {
                    let span = item.span.unwrap();
                    &source[span.start_byte..span.end_byte]
                })
                .collect::<Vec<_>>(),
            vec!["missing", "same", "#Missing heading"]
        );
        assert_eq!(session.document_analysis_count(), analyses);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_session_completes_wikilink_targets_and_overlay_fragments() {
        let root = fixture_root("workspace-session-document-completion");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("members/sam-rivera.md"),
            "---\nname: Sam Rivera\ndescription: \"\"\n---\n\n# Sam Rivera\n\n## Saved Heading\n",
        )
        .unwrap();
        fs::write(
            root.join(".forma/views/completion-view.md"),
            "---\nschemaVersion: 1\nkind: view\nmode: list\ntitle: Completion View\nsource:\n  type: pages\n---\n\n## View Heading\n",
        )
        .unwrap();

        let mut session = WorkspaceSession::load(&root).unwrap();
        let source = "---\ntitle: Unsaved\nsummary: \"\"\n---\n\n😀 [[Sam";
        session
            .set_document("tasks/unsaved.md", source.to_string())
            .unwrap();
        let builds = session.snapshot_build_count();
        let analyses = session.document_analysis_count();
        let completion = session
            .complete_document("tasks/unsaved.md", source.len())
            .unwrap()
            .unwrap();
        assert_eq!(
            &source[completion.replace_span.start_byte..completion.replace_span.end_byte],
            "Sam"
        );
        assert!(completion.candidates.iter().any(|candidate| {
            candidate.label == "Sam Rivera" && candidate.insert_text == "members/sam-rivera"
        }));

        session
            .set_document(
                "members/sam-rivera.md",
                "---\nname: Sam Rivera\ndescription: \"\"\n---\n\n# Sam Rivera\n\n## 未保存目标 😀\n\nBlock. ^risk-id\n"
                    .to_string(),
            )
            .unwrap();
        let fragment_source =
            "---\ntitle: Unsaved\nsummary: \"\"\n---\n\n[[members/sam-rivera#未保存";
        session
            .set_document("tasks/unsaved.md", fragment_source.to_string())
            .unwrap();
        let heading = session
            .complete_document("tasks/unsaved.md", fragment_source.len())
            .unwrap()
            .unwrap();
        assert!(heading.candidates.iter().any(|candidate| {
            candidate.insert_text == "未保存目标 😀"
                && candidate.kind == crate::DocumentCompletionKind::Heading
        }));

        let block_source = "---\ntitle: Unsaved\nsummary: \"\"\n---\n\n[[members/sam-rivera#^ri";
        session
            .set_document("tasks/unsaved.md", block_source.to_string())
            .unwrap();
        let block = session
            .complete_document("tasks/unsaved.md", block_source.len())
            .unwrap()
            .unwrap();
        assert!(block.candidates.iter().any(|candidate| {
            candidate.insert_text == "^risk-id"
                && candidate.kind == crate::DocumentCompletionKind::Block
        }));
        let view_fragment_source =
            "---\ntitle: Unsaved\nsummary: \"\"\n---\n\n[[.forma/views/completion-view#View";
        session
            .set_document("tasks/unsaved.md", view_fragment_source.to_string())
            .unwrap();
        let view_fragment = session
            .complete_document("tasks/unsaved.md", view_fragment_source.len())
            .unwrap()
            .unwrap();
        assert!(
            view_fragment
                .candidates
                .iter()
                .any(|candidate| candidate.insert_text == "View Heading")
        );
        assert_eq!(session.snapshot_build_count(), builds);
        assert_eq!(session.document_analysis_count(), analyses + 4);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_session_completes_schema_declared_entry_ref_yaml_shapes() {
        let root = fixture_root("workspace-session-entry-ref-completion");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        let task_space_path = root.join(".forma/spaces/tasks.md");
        let task_space = fs::read_to_string(&task_space_path).unwrap();
        fs::write(
            &task_space_path,
            task_space.replacen(
                "    owners:\n",
                "    owner:\n      type: member\n    owners:\n",
                1,
            ),
        )
        .unwrap();
        for (name, slug) in [("Sam Rivera", "sam-rivera"), ("Mira Chen", "mira-chen")] {
            fs::write(
                root.join(format!("members/{slug}.md")),
                format!("---\nname: {name}\ndescription: \"\"\n---\n\n# {name}\n"),
            )
            .unwrap();
        }
        fs::write(
            root.join("tasks/other-task.md"),
            "---\ntitle: Other Task\nsummary: \"\"\n---\n\n# Other Task\n",
        )
        .unwrap();

        let mut session = WorkspaceSession::load(&root).unwrap();
        for (source, expected_query, expected_target) in [
            (
                "---\ntitle: Test\nsummary: \"\"\nowner: \"Sam\n---\n",
                "Sam",
                "members/sam-rivera",
            ),
            (
                "---\ntitle: Test\nsummary: \"\"\nowners:\n  - Mir\n---\n",
                "Mir",
                "members/mira-chen",
            ),
            (
                "---\ntitle: Test\nsummary: \"\"\nowners: [Sam, Mir\n---\n",
                "Mir",
                "members/mira-chen",
            ),
        ] {
            let cursor = source.find("\n---\n").unwrap();
            session
                .set_document("tasks/completion.md", source.to_string())
                .unwrap();
            let completion = session
                .complete_document("tasks/completion.md", cursor)
                .unwrap()
                .unwrap();
            assert_eq!(
                &source[completion.replace_span.start_byte..completion.replace_span.end_byte],
                expected_query
            );
            assert!(
                completion
                    .candidates
                    .iter()
                    .any(|candidate| candidate.insert_text == expected_target)
            );
            assert!(
                completion
                    .candidates
                    .iter()
                    .all(|candidate| candidate.insert_text.starts_with("members/"))
            );
        }

        let ordinary = "---\ntitle: Test\nsummary: Sam\n---\n";
        session
            .set_document("tasks/completion.md", ordinary.to_string())
            .unwrap();
        assert!(
            session
                .complete_document("tasks/completion.md", ordinary.find("\n---\n").unwrap())
                .unwrap()
                .is_none()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_session_finds_exact_reference_occurrences_with_open_document_overlays() {
        let root = fixture_root("workspace-session-reference-occurrences");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("members/sam-rivera.md"),
            "---\nname: Sam Rivera\ndescription: \"\"\n---\n\n# Sam Rivera\n",
        )
        .unwrap();
        fs::write(
            root.join("tasks/source-a.md"),
            "---\ntitle: Source A\nsummary: \"\"\nowners:\n  - members/sam-rivera\n---\n\n[[members/sam-rivera]]\n[Native](../members/sam-rivera.md)\n",
        )
        .unwrap();
        let source_b = "---\ntitle: Source B\nsummary: \"\"\nowners:\n  - members/sam-rivera\n---\n\n![[members/sam-rivera#Sam Rivera]]\n";
        fs::write(root.join("tasks/source-b.md"), source_b).unwrap();
        let view_source = "---\nschemaVersion: 1\nkind: view\nmode: list\ntitle: Reference View\nsource:\n  type: pages\n---\n\n[[members/sam-rivera]]\n";
        fs::write(root.join(".forma/views/reference-view.md"), view_source).unwrap();

        let mut session = WorkspaceSession::load(&root).unwrap();
        let overlay = "---\ntitle: Source A\nsummary: \"\"\nowners: []\n---\n\n[[members/sam-rivera]] and [[members/sam-rivera#Sam Rivera]].\n[Native](../members/sam-rivera.md)\n";
        session
            .set_document("tasks/source-a.md", overlay.to_string())
            .unwrap();
        let builds = session.snapshot_build_count();
        let cursor = overlay.find("members/sam-rivera").unwrap() + 3;
        let occurrences = session
            .references_for_document_position("tasks/source-a.md", cursor)
            .unwrap();

        assert_eq!(occurrences.len(), 5);
        assert_eq!(
            occurrences
                .iter()
                .filter(|occurrence| occurrence.source_path == "tasks/source-a.md")
                .count(),
            2
        );
        assert_eq!(
            occurrences
                .iter()
                .filter(|occurrence| occurrence.source_path == "tasks/source-b.md")
                .count(),
            2
        );
        assert_eq!(
            occurrences
                .iter()
                .filter(|occurrence| occurrence.source_path == ".forma/views/reference-view.md")
                .count(),
            1
        );
        for occurrence in &occurrences {
            let source = if occurrence.source_path == "tasks/source-a.md" {
                overlay
            } else if occurrence.source_path == ".forma/views/reference-view.md" {
                view_source
            } else {
                source_b
            };
            assert!(
                source[occurrence.span.start_byte..occurrence.span.end_byte]
                    .contains("members/sam-rivera")
            );
            assert_eq!(occurrence.target_path, "members/sam-rivera.md");
            assert_eq!(
                occurrence.resolution,
                crate::ReferenceOccurrenceResolution::Resolved
            );
        }
        assert_eq!(session.snapshot_build_count(), builds);

        let adjacent = "---\ntitle: Source A\nsummary: \"\"\nowners: []\n---\n\n[[members/sam-rivera]][[tasks/source-b]]\n";
        session
            .set_document("tasks/source-a.md", adjacent.to_string())
            .unwrap();
        let boundary_cursor = adjacent.find("[[tasks/source-b]]").unwrap();
        let adjacent_occurrences = session
            .references_for_document_position("tasks/source-a.md", boundary_cursor)
            .unwrap();
        assert_eq!(adjacent_occurrences.len(), 1);
        assert_eq!(adjacent_occurrences[0].target_path, "tasks/source-b.md");

        let native_cursor = overlay.find("../members/sam-rivera.md").unwrap() + 5;
        session
            .set_document("tasks/source-a.md", overlay.to_string())
            .unwrap();
        assert!(
            session
                .references_for_document_position("tasks/source-a.md", native_cursor)
                .unwrap()
                .is_empty()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_session_supports_mdx_completion_and_reference_occurrences() {
        let root = fixture_root("workspace-session-mdx-navigation");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        for relative in [".forma/spaces/tasks.md", ".forma/spaces/members.md"] {
            let path = root.join(relative);
            let source = fs::read_to_string(&path).unwrap();
            fs::write(&path, source.replace("/**/*.md\"", "/**/*\"")).unwrap();
        }
        fs::write(
            root.join("members/sam-rivera.mdx"),
            "---\nname: Sam Rivera\ndescription: \"\"\n---\n\n# Sam Rivera\n",
        )
        .unwrap();
        let saved = "---\ntitle: MDX Source\nsummary: \"\"\nowners:\n  - members/sam-rivera.mdx\n---\n\n[[members/sam-rivera]]\n";
        fs::write(root.join("tasks/source.mdx"), saved).unwrap();

        let mut session = WorkspaceSession::load(&root).unwrap();
        let cursor = saved.rfind("members/sam-rivera").unwrap() + 4;
        let saved_occurrences = session
            .references_for_document_position("tasks/source.mdx", cursor)
            .unwrap();
        assert_eq!(saved_occurrences.len(), 2);
        assert!(saved_occurrences.iter().all(|occurrence| {
            occurrence.source_path == "tasks/source.mdx"
                && occurrence.target_path == "members/sam-rivera.mdx"
        }));

        let completion_source =
            "---\ntitle: MDX Completion\nsummary: \"\"\nowners:\n  - Sam\n---\n";
        session
            .set_document("tasks/completion.mdx", completion_source.to_string())
            .unwrap();
        let completion = session
            .complete_document(
                "tasks/completion.mdx",
                completion_source.find("\n---\n").unwrap(),
            )
            .unwrap()
            .unwrap();
        assert!(
            completion
                .candidates
                .iter()
                .any(|candidate| candidate.insert_text == "members/sam-rivera")
        );

        let overlay =
            "---\ntitle: MDX Source\nsummary: \"\"\nowners: []\n---\n\n[[members/sam-rivera]]\n";
        session
            .set_document("tasks/source.mdx", overlay.to_string())
            .unwrap();
        let overlay_cursor = overlay.find("members/sam-rivera").unwrap() + 4;
        let overlay_occurrences = session
            .references_for_document_position("tasks/source.mdx", overlay_cursor)
            .unwrap();
        assert_eq!(overlay_occurrences.len(), 1);
        assert_eq!(overlay_occurrences[0].source_path, "tasks/source.mdx");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_session_keeps_last_valid_snapshot_when_configuration_reload_fails() {
        let root = fixture_root("workspace-session-invalid-configuration-refresh");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("members/sam-rivera.md"),
            "---\nname: Sam Rivera\ndescription: \"\"\n---\n\n# Sam Rivera\n",
        )
        .unwrap();

        let mut session = WorkspaceSession::load(&root).unwrap();
        let analysis = session
            .set_document(
                "tasks/unsaved.md",
                "---\ntitle: Unsaved\nsummary: \"\"\n---\n\nSee [[members/sam-rivera#Sam Rivera]].\n"
                    .to_string(),
            )
            .unwrap();
        let reference = analysis.references.first().unwrap().clone();
        let initial_resolution = session
            .resolve_document_reference("tasks/unsaved.md", &reference)
            .unwrap();
        let initial_target = initial_resolution.target.as_ref().unwrap();

        assert_eq!(
            session
                .snapshot()
                .document_kind("tasks/unsaved.md")
                .unwrap(),
            ManagedDocumentKind::Content
        );
        assert_eq!(initial_target.path, "members/sam-rivera.md");
        assert!(initial_target.fragment_location.is_some());
        assert_eq!(session.snapshot_build_count(), 1);
        assert_eq!(session.document_analysis_count(), 1);

        fs::write(root.join(".forma.md"), "---\nconfigSources: [\n---\n").unwrap();

        assert!(session.rebuild_snapshot().is_err());
        assert_eq!(session.snapshot_build_count(), 1);
        assert_eq!(session.document_analysis_count(), 1);
        assert_eq!(
            session
                .snapshot()
                .document_kind("tasks/unsaved.md")
                .unwrap(),
            ManagedDocumentKind::Content
        );
        assert_eq!(
            session.document_analysis("tasks/unsaved.md").unwrap(),
            analysis
        );

        let resolution_after_failed_reload = session
            .resolve_document_reference("tasks/unsaved.md", &reference)
            .unwrap();
        let target_after_failed_reload = resolution_after_failed_reload.target.as_ref().unwrap();
        assert_eq!(target_after_failed_reload.path, initial_target.path);
        assert_eq!(
            target_after_failed_reload.fragment_location,
            initial_target.fragment_location
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_snapshot_classifies_taxonomy_neutral_managed_documents() {
        let root = fixture_root("workspace-managed-documents");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        let config_path = root.join(".forma.md");
        let config = fs::read_to_string(&config_path).unwrap();
        fs::write(
            &config_path,
            config.replace(
                "  - \".forma/views/*.md\"\n",
                "  - \".forma/views/*.md\"\n  - \".forma/categories/*.md\"\n",
            ),
        )
        .unwrap();
        fs::create_dir_all(root.join(".forma/categories")).unwrap();
        fs::write(
            root.join(".forma/categories/index.md"),
            "---\nschemaVersion: 1\nkind: taxonomy\nid: topics\ntitle: Topics\nmode: multiple\n---\n",
        )
        .unwrap();
        fs::write(
            root.join(".forma/categories/guides.md"),
            "---\nschemaVersion: 1\nkind: term\ntaxonomy: topics\ntitle: Guides\ninclude:\n  - topics/**/*.md\n---\n",
        )
        .unwrap();
        fs::write(
            root.join(".forma/categories/orphan.md"),
            "---\nschemaVersion: 1\nkind: term\ntaxonomy: missing\ntitle: Orphan\ninclude:\n  - orphan/**/*.md\n---\n",
        )
        .unwrap();

        let snapshot = WorkspaceSnapshot::load(&root).unwrap();

        assert_eq!(
            snapshot.document_kind("topics/guide.md").unwrap(),
            ManagedDocumentKind::Content
        );
        assert_eq!(
            snapshot.document_kind(".forma/views/tasks.md").unwrap(),
            ManagedDocumentKind::View
        );
        assert_eq!(
            snapshot
                .document_kind(".forma/categories/guides.md")
                .unwrap(),
            ManagedDocumentKind::Control
        );
        assert_eq!(
            snapshot
                .document_kind(".forma/categories/future.md")
                .unwrap(),
            ManagedDocumentKind::Control
        );
        assert_eq!(
            snapshot
                .document_kind(".forma/spaces/templates/task.md")
                .unwrap(),
            ManagedDocumentKind::Control
        );
        assert_eq!(
            snapshot.document_kind("orphan/page.md").unwrap(),
            ManagedDocumentKind::Unmanaged
        );
        assert_eq!(
            snapshot.document_kind("topics/logo.png").unwrap(),
            ManagedDocumentKind::Unmanaged
        );
        assert_eq!(
            snapshot.document_kind("README.md").unwrap(),
            ManagedDocumentKind::Unmanaged
        );
        let watch_patterns = snapshot.watch_patterns();
        assert!(watch_patterns.contains(&".forma.md".to_string()));
        assert!(watch_patterns.contains(&".forma/categories/*.md".to_string()));
        assert!(watch_patterns.contains(&".forma/spaces/templates/task.md".to_string()));
        assert!(watch_patterns.contains(&"topics/**/*.md".to_string()));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_session_resolves_explicit_paths_for_generic_taxonomy_documents() {
        let root = fixture_root("workspace-generic-taxonomy-path-reference");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        let config_path = root.join(".forma.md");
        let config = fs::read_to_string(&config_path).unwrap();
        fs::write(
            &config_path,
            config.replace(
                "  - \".forma/views/*.md\"\n",
                "  - \".forma/views/*.md\"\n  - \".forma/categories/*.md\"\n",
            ),
        )
        .unwrap();
        fs::create_dir_all(root.join(".forma/categories")).unwrap();
        fs::write(
            root.join(".forma/categories/index.md"),
            "---\nschemaVersion: 1\nkind: taxonomy\nid: topics\ntitle: Topics\nmode: multiple\n---\n",
        )
        .unwrap();
        fs::write(
            root.join(".forma/categories/guides.md"),
            "---\nschemaVersion: 1\nkind: term\ntaxonomy: topics\ntitle: Guides\ninclude:\n  - topics/**/*.md\n---\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("topics")).unwrap();
        fs::write(
            root.join("topics/target.md"),
            "# Target\n\n## Target heading\n",
        )
        .unwrap();

        let session = WorkspaceSession::load(&root).unwrap();
        let analysis = session.snapshot().analyze_document(
            "topics/source.md",
            "[[topics/target#Target heading]]\n[[target]]\n[[topics/target#Missing]]\n",
        );

        let resolved = session
            .resolve_managed_path_reference("topics/source.md", &analysis.references[0])
            .unwrap()
            .unwrap();
        assert_eq!(resolved.path, "topics/target.md");
        assert_eq!(
            resolved.fragment_location,
            Some(super::ReferenceFragmentLocation {
                line: 3,
                column: 1,
                end_line: 3,
                end_column: 18,
            })
        );
        assert!(
            session
                .resolve_managed_path_reference("topics/source.md", &analysis.references[1])
                .unwrap()
                .is_none()
        );
        assert!(
            session
                .resolve_managed_path_reference("topics/source.md", &analysis.references[2])
                .unwrap()
                .is_none()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_session_uses_unsaved_target_for_fragment_navigation() {
        let root = fixture_root("workspace-session-fragment-overlay");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("members/sam-rivera.md"),
            "---\nname: Sam Rivera\ndescription: \"\"\n---\n\n# Sam Rivera\n",
        )
        .unwrap();

        let mut session = WorkspaceSession::load(&root).unwrap();
        session
            .set_document(
                "members/sam-rivera.md",
                "---\nname: Sam Rivera\n---\n\n# Sam Rivera\n\n## Unsaved Heading\n".to_string(),
            )
            .unwrap();
        let analysis = session
            .set_document(
                "tasks/unsaved-source.md",
                "---\ntitle: Unsaved\nsummary: \"\"\nowners: []\n---\n\nSee [[members/sam-rivera#Unsaved Heading]].\n"
                    .to_string(),
            )
            .unwrap();
        let reference = analysis.references.first().unwrap();
        let result = session
            .resolve_document_reference("tasks/unsaved-source.md", reference)
            .unwrap();
        assert_eq!(result.status, OperationStatus::Passed);
        let target = result.target.unwrap();

        assert_eq!(target.path, "members/sam-rivera.md");
        assert_eq!(
            target.fragment_location,
            Some(super::ReferenceFragmentLocation {
                line: 7,
                column: 1,
                end_line: 7,
                end_column: 19,
            })
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reference_resolve_preserves_case_and_rejects_source_path_escape() {
        let root = fixture_root("reference-resolve-path-safety");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("notes/source.md"),
            "---\nkind: note\ntitle: Source\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Source\n",
        )
        .unwrap();
        fs::write(
            root.join("notes/Target.md"),
            "---\nkind: note\ntitle: Target\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Target\n",
        )
        .unwrap();

        let case_mismatch = resolve_reference(
            &root,
            "notes/source.md",
            "target",
            ReferenceIntent::Link,
            None,
        )
        .unwrap();
        assert_eq!(case_mismatch.status, OperationStatus::Failed);
        assert!(case_mismatch.target.is_none());
        assert!(matches!(
            resolve_reference(
                &root,
                "../outside.md",
                "target",
                ReferenceIntent::Link,
                None,
            ),
            Err(OperationError::InvalidPath(_))
        ));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_health_reports_broken_references_and_orphan_pages() {
        let root = fixture_root("workspace-health-broken");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("notes/linked.md"),
            "---\nkind: note\ntitle: Linked\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Linked\n\nMissing [[notes/missing]].\n",
        )
        .unwrap();
        fs::write(
            root.join("notes/orphan.md"),
            "---\nkind: note\ntitle: Orphan\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Orphan\n",
        )
        .unwrap();

        let result = workspace_health(&root).unwrap();

        assert_eq!(result.operation, "workspace.health");
        assert_eq!(result.status, OperationStatus::Warning);
        assert_eq!(result.workspace.root, ".");
        assert_eq!(
            result.workspace.name,
            "Choral Forma Getting Started Workspace"
        );
        assert!(result.findings.iter().any(|finding| {
            finding.category == WorkspaceHealthCategory::BrokenReference
                && finding.path == "notes/linked.md"
        }));
        assert!(!result.findings.iter().any(|finding| {
            finding.category == WorkspaceHealthCategory::NoOutgoingReferences
                && finding.path == "notes/linked.md"
        }));
        assert!(!result.findings.iter().any(|finding| {
            finding.category == WorkspaceHealthCategory::NoBacklinks
                && finding.path == "notes/linked.md"
        }));
        assert!(result.findings.iter().any(|finding| {
            finding.category == WorkspaceHealthCategory::NoBacklinks
                && finding.path == "notes/orphan.md"
        }));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_health_reports_self_links_as_isolated() {
        let root = fixture_root("workspace-health-self-link");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("notes/self.md"),
            "---\nkind: note\ntitle: Self\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Self\n\nSee [[notes/self]].\n",
        )
        .unwrap();

        let result = workspace_health(&root).unwrap();

        assert_eq!(result.status, OperationStatus::Warning);
        assert!(result.findings.iter().any(|finding| {
            finding.category == WorkspaceHealthCategory::NoOutgoingReferences
                && finding.path == "notes/self.md"
        }));
        assert!(result.findings.iter().any(|finding| {
            finding.category == WorkspaceHealthCategory::NoBacklinks
                && finding.path == "notes/self.md"
        }));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_health_excludes_protocol_relative_links_from_internal_outgoing_references() {
        let root = fixture_root("workspace-health-protocol-relative");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("notes/external.md"),
            "---\nkind: note\ntitle: External\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n[Remote](//example.com/docs)\n",
        )
        .unwrap();
        fs::write(
            root.join("notes/internal.md"),
            "---\nkind: note\ntitle: Internal\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n[Remote](//example.com/docs) and [another note](external.md).\n",
        )
        .unwrap();

        let result = workspace_health(&root).unwrap();
        fs::remove_dir_all(root).unwrap();

        let has_no_internal_outgoing = |path| {
            result.findings.iter().any(|finding| {
                finding.category == WorkspaceHealthCategory::NoOutgoingReferences
                    && finding.path == path
            })
        };
        assert!(has_no_internal_outgoing("notes/external.md"));
        assert!(!has_no_internal_outgoing("notes/internal.md"));
        assert!(!result.findings.iter().any(|finding| {
            finding.category == WorkspaceHealthCategory::BrokenReference
                && matches!(
                    finding.path.as_str(),
                    "notes/external.md" | "notes/internal.md"
                )
        }));
    }

    #[test]
    fn workspace_health_reports_config_diagnostic_for_missing_workspace_root() {
        let root = fixture_root("workspace-health-missing-forma");
        fs::create_dir_all(&root).unwrap();

        let result = workspace_health(&root).unwrap();

        assert_eq!(result.operation, "workspace.health");
        assert_eq!(result.status, OperationStatus::Failed);
        assert_eq!(result.workspace.root, ".");
        assert_eq!(result.workspace.name, "Unknown Workspace");
        assert_eq!(result.findings.len(), 1);
        assert_eq!(
            result.findings[0].category,
            WorkspaceHealthCategory::ConfigDiagnostic
        );
        assert_eq!(result.findings[0].path, ".forma.md");
        assert_eq!(result.summary.errors, 1);
        assert_eq!(result.summary.warnings, 0);
        assert_eq!(result.diagnostics.len(), 1);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_health_passes_for_clean_workspace() {
        let root = fixture_root("workspace-health-clean");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("notes/alpha.md"),
            "---\nkind: note\ntitle: Alpha\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Alpha\n\nSee [[notes/beta]].\n",
        )
        .unwrap();
        fs::write(
            root.join("notes/beta.md"),
            "---\nkind: note\ntitle: Beta\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Beta\n\nSee [[notes/alpha]].\n",
        )
        .unwrap();

        let result = workspace_health(&root).unwrap();

        assert_eq!(result.operation, "workspace.health");
        assert_eq!(result.status, OperationStatus::Passed);
        assert!(result.findings.is_empty());
        assert!(result.diagnostics.is_empty());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_health_preserves_transform_failed_diagnostics_without_isolation_findings() {
        let entries = vec![IndexEntry {
            path: "notes/linked.md".to_string(),
            space: "notes".to_string(),
            taxonomies: Default::default(),
            kind: Some("note".to_string()),
            title: Some("Linked".to_string()),
            omit_leading_title: false,
            summary: None,
            variants: Vec::new(),
            refs: Vec::new(),
        }];
        let diagnostics = vec![
            Diagnostic::error(
                "entryRef.transformFailed",
                "Reference input transform failed.",
            )
            .with_path("notes/linked.md")
            .with_actual("unknown transform `badTransform`"),
        ];

        let result = build_workspace_health_result("Synthetic Workspace", &entries, &diagnostics);

        assert_eq!(result.status, OperationStatus::Failed);
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "entryRef.transformFailed")
        );
        assert!(!result.findings.iter().any(|finding| {
            finding.category == WorkspaceHealthCategory::ConfigDiagnostic
                && finding.path == "notes/linked.md"
        }));
        assert!(!result.findings.iter().any(|finding| {
            finding.category == WorkspaceHealthCategory::NoOutgoingReferences
                && finding.path == "notes/linked.md"
        }));
        assert!(!result.findings.iter().any(|finding| {
            finding.category == WorkspaceHealthCategory::NoBacklinks
                && finding.path == "notes/linked.md"
        }));
    }

    #[test]
    fn workspace_health_ignores_markdown_outside_configured_includes() {
        let root = fixture_root("workspace-health-unclassified-diagnostic");
        fs::create_dir_all(root.join("assets")).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("assets/missing.png.md"),
            "---\nkind: resourceDescription\ntitle: Missing Image\n---\n\n# Missing Image\n",
        )
        .unwrap();

        let result = workspace_health(&root).unwrap();

        assert_eq!(result.status, OperationStatus::Passed);
        assert!(
            result
                .diagnostics
                .iter()
                .all(|diagnostic| diagnostic.code != "resource.description.missingTarget")
        );
        assert!(!result.findings.iter().any(|finding| {
            finding.category == WorkspaceHealthCategory::ConfigDiagnostic
                && finding.path == "assets/missing.png.md"
        }));
        assert_eq!(result.summary.errors, 0);

        fs::remove_dir_all(root).unwrap();
    }

    fn repository_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("crate should live under repository crates directory")
            .to_path_buf()
    }

    fn copy_dir_all(source: impl AsRef<Path>, target: impl AsRef<Path>) -> std::io::Result<()> {
        fs::create_dir_all(target.as_ref())?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            let file_type = entry.file_type()?;
            let target_path = target.as_ref().join(entry.file_name());
            if file_type.is_dir() {
                copy_dir_all(entry.path(), target_path)?;
            } else {
                fs::copy(entry.path(), target_path)?;
            }
        }
        Ok(())
    }

    fn fixture_root(name: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("forma-operations-{name}-{unique}"))
    }
    #[test]
    fn resolves_readable_heading_aliases_using_semantic_heading_spans() {
        let source = "---\ntitle: Example\n---\n\n# Title\n\n#### Deep *heading*\n\n```md\n# Not a heading\n```\n";
        let location =
            super::resolve_fragment_location_in_source(source, "forma-heading-deep-heading", None)
                .unwrap();
        assert_eq!(location.line, 7);
        assert!(
            super::resolve_fragment_location_in_source(source, "forma-heading-not-a-heading", None)
                .is_none()
        );
    }
    #[test]
    fn readable_alias_resolution_preserves_legacy_namespace_targets_and_encoding() {
        let source = "## Forma heading foo\n\n## Foo\n\n## 中文\n";
        assert_eq!(
            super::resolve_fragment_location_in_source(source, "forma-heading-foo", None)
                .unwrap()
                .line,
            1
        );
        assert_eq!(
            super::resolve_fragment_location_in_source(
                source,
                "forma-heading-%E4%B8%AD%E6%96%87",
                None
            )
            .unwrap()
            .line,
            5
        );
    }
}
