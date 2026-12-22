use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;

pub const SCHEMA_VERSION: u16 = 1;

/// Returns the core version visible to RPC adapters.
pub fn core_version() -> &'static str {
    forma_core::version()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Operation {
    #[serde(rename = "check")]
    Check,
    #[serde(rename = "config.inspect")]
    ConfigInspect,
    #[serde(rename = "config.summary")]
    ConfigSummary,
    #[serde(rename = "files.list")]
    FilesList,
    #[serde(rename = "workspace.dashboard")]
    WorkspaceDashboard,
    #[serde(rename = "workspace.explorer")]
    WorkspaceExplorer,
    #[serde(rename = "workspace.explorerEntries")]
    WorkspaceExplorerEntries,
    #[serde(rename = "workspace.explain")]
    WorkspaceExplain,
    #[serde(rename = "inspect")]
    Inspect,
    #[serde(rename = "list")]
    List,
    #[serde(rename = "create")]
    Create,
    #[serde(rename = "create.preview")]
    CreatePreview,
    #[serde(rename = "init")]
    Init,
    #[serde(rename = "view.render")]
    ViewRender,
    #[serde(rename = "file.render")]
    FileRender,
    #[serde(rename = "file.references")]
    FileReferences,
    #[serde(rename = "reference.resolve")]
    ReferenceResolve,
    #[serde(rename = "workspace.health")]
    WorkspaceHealth,
    #[serde(rename = "skills.list")]
    SkillsList,
    #[serde(rename = "skills.get")]
    SkillsGet,
    #[serde(rename = "docs.list")]
    DocsList,
    #[serde(rename = "docs.get")]
    DocsGet,
    #[serde(rename = "tools.list")]
    ToolsList,
    #[serde(rename = "tools.describe")]
    ToolsDescribe,
    #[serde(rename = "tools.schema.validate")]
    ToolsSchemaValidate,
}

impl Operation {
    pub fn method(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::ConfigInspect => "config.inspect",
            Self::ConfigSummary => "config.summary",
            Self::FilesList => "files.list",
            Self::WorkspaceDashboard => "workspace.dashboard",
            Self::WorkspaceExplorer => "workspace.explorer",
            Self::WorkspaceExplorerEntries => "workspace.explorerEntries",
            Self::WorkspaceExplain => "workspace.explain",
            Self::Inspect => "inspect",
            Self::List => "list",
            Self::Create => "create",
            Self::CreatePreview => "create.preview",
            Self::Init => "init",
            Self::ViewRender => "view.render",
            Self::FileRender => "file.render",
            Self::FileReferences => "file.references",
            Self::ReferenceResolve => "reference.resolve",
            Self::WorkspaceHealth => "workspace.health",
            Self::SkillsList => "skills.list",
            Self::SkillsGet => "skills.get",
            Self::DocsList => "docs.list",
            Self::DocsGet => "docs.get",
            Self::ToolsList => "tools.list",
            Self::ToolsDescribe => "tools.describe",
            Self::ToolsSchemaValidate => "tools.schema.validate",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum OperationRequest {
    Check(CheckRequest),
    ConfigInspect(ConfigInspectRequest),
    ConfigSummary(ConfigSummaryRequest),
    FilesList(FilesListRequest),
    WorkspaceDashboard(WorkspaceDashboardRequest),
    WorkspaceExplorer(WorkspaceExplorerRequest),
    WorkspaceExplorerEntries(WorkspaceExplorerEntriesRequest),
    WorkspaceExplain(WorkspaceExplainRequest),
    Inspect(InspectRequest),
    List(ListRequest),
    Create(CreateRequest),
    CreatePreview(CreatePreviewRequest),
    Init(InitRequest),
    ViewRender(ViewRenderRequest),
    FileRender(FileRenderRequest),
    FileReferences(FileReferencesRequest),
    ReferenceResolve(ReferenceResolveRequest),
    WorkspaceHealth(WorkspaceHealthRequest),
    SkillsList(SkillsListRequest),
    SkillsGet(SkillsGetRequest),
    DocsList(DocsListRequest),
    DocsGet(DocsGetRequest),
    ToolsList(ToolsListRequest),
    ToolsDescribe(ToolsDescribeRequest),
    ToolsSchemaValidate(ToolsSchemaValidateRequest),
}

impl OperationRequest {
    pub fn route_read(&self) -> Option<Operation> {
        match self {
            Self::WorkspaceDashboard(_) => Some(Operation::WorkspaceDashboard),
            Self::WorkspaceHealth(_) => Some(Operation::WorkspaceHealth),
            Self::FileRender(request) if request.format != "source" => Some(Operation::FileRender),
            Self::FileReferences(_) => Some(Operation::FileReferences),
            Self::ViewRender(_) => Some(Operation::ViewRender),
            _ => None,
        }
    }

    pub fn expected_route_generation(&self) -> Option<&str> {
        match self {
            Self::WorkspaceHealth(request) => request.expected_route_generation.as_deref(),
            Self::FileRender(request) => request.expected_route_generation.as_deref(),
            Self::FileReferences(request) => request.expected_route_generation.as_deref(),
            Self::ViewRender(request) => request.expected_route_generation.as_deref(),
            _ => None,
        }
    }

    pub fn dispatch_route_read(
        self,
        snapshot: &forma_core::WorkspaceSnapshot,
    ) -> Result<OperationResult, OperationError> {
        let operation = self.route_read().ok_or(OperationError::InvalidParams)?;
        let result = match self {
            Self::WorkspaceDashboard(_) => snapshot.dashboard().map(OperationResult::from),
            Self::WorkspaceHealth(_) => Ok(snapshot.health().into()),
            Self::FileRender(request) => {
                forma_core::render::render_snapshot_file(snapshot, &request.path, &request.format)
                    .map(OperationResult::from)
            }
            Self::FileReferences(request) => snapshot
                .file_references(&request.path)
                .map(OperationResult::from),
            Self::ViewRender(request) => {
                forma_core::render::render_snapshot_view(snapshot, &request.view, request.params)
                    .map(OperationResult::from)
            }
            _ => return Err(OperationError::InvalidParams),
        };
        Ok(result.unwrap_or_else(|error| core_error_result(operation, error)))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct CheckRequest {}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct ConfigInspectRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct ConfigSummaryRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default)]
    pub sources: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct FilesListRequest {}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceDashboardRequest {}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceExplorerRequest {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceExplorerEntriesRequest {
    pub taxonomy_id: String,
    pub term_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceExplainRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct InspectRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct ListRequest {
    pub space: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct CreateRequest {
    pub space: String,
    #[serde(default)]
    pub inputs: BTreeMap<String, serde_yml::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct CreatePreviewRequest {
    pub space: String,
    #[serde(default)]
    pub inputs: BTreeMap<String, serde_yml::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct InitRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub timezone: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct ViewRenderRequest {
    pub view: String,
    #[serde(default)]
    pub params: BTreeMap<String, serde_yml::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_route_generation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct FileRenderRequest {
    pub path: String,
    #[serde(default = "default_render_format")]
    pub format: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_route_generation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct FileReferencesRequest {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_route_generation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceResolveRequest {
    pub source_path: String,
    pub target: String,
    pub intent: forma_core::ReferenceIntent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fragment: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceHealthRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_route_generation: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct SkillsListRequest {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct SkillsGetRequest {
    pub id: String,
    #[serde(default)]
    pub full: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct DocsListRequest {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct DocsGetRequest {
    pub id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct ToolsListRequest {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct ToolsDescribeRequest {
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct ToolsSchemaValidateRequest {
    pub path: String,
    pub schema: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationResult {
    pub schema_version: u16,
    pub operation: String,
    pub status: forma_core::OperationStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<forma_core::DiagnosticSummary>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<forma_core::Diagnostic>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(flatten)]
    pub data: BTreeMap<String, Value>,
}

impl OperationResult {
    pub fn to_json_string(&self) -> String {
        serde_json::to_string(self).expect("operation results should serialize")
    }

    pub fn failed(operation: Operation, diagnostic: forma_core::Diagnostic) -> Self {
        let diagnostics = vec![diagnostic];
        let summary = forma_core::DiagnosticSummary::from_diagnostics(&diagnostics);
        Self {
            schema_version: SCHEMA_VERSION,
            operation: operation.method().to_string(),
            status: summary.status(),
            summary: Some(summary),
            diagnostics,
            path: None,
            data: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Error)]
pub enum OperationError {
    #[error("invalid params")]
    InvalidParams,
    #[error("operation failed")]
    Failed,
}

#[derive(Debug, Clone)]
pub struct Dispatcher {
    root: PathBuf,
}

impl Default for Dispatcher {
    fn default() -> Self {
        Self::new(".")
    }
}

impl Dispatcher {
    pub fn new(root: impl AsRef<Path>) -> Self {
        Self {
            root: root.as_ref().to_path_buf(),
        }
    }

    pub fn dispatch(&self, request: OperationRequest) -> Result<OperationResult, OperationError> {
        if request.expected_route_generation().is_some() {
            return Err(OperationError::InvalidParams);
        }
        let root = &self.root;
        match request {
            OperationRequest::Check(_) => {
                Ok(OperationResult::from(forma_core::check_workspace(root)))
            }
            OperationRequest::ConfigInspect(request) => {
                forma_core::inspect_config(root, request.path.as_deref())
                    .map(OperationResult::from)
                    .or_else(|error| Ok(core_error_result(Operation::ConfigInspect, error)))
            }
            OperationRequest::ConfigSummary(request) => {
                forma_core::summarize_config(root, request.group.as_deref(), request.sources)
                    .map(OperationResult::from)
                    .or_else(|error| Ok(core_error_result(Operation::ConfigSummary, error)))
            }
            OperationRequest::FilesList(_) => forma_core::list_files(root)
                .map(OperationResult::from)
                .or_else(|error| Ok(core_error_result(Operation::FilesList, error))),
            OperationRequest::WorkspaceDashboard(_) => forma_core::workspace_dashboard(root)
                .map(OperationResult::from)
                .or_else(|error| Ok(core_error_result(Operation::WorkspaceDashboard, error))),
            OperationRequest::WorkspaceExplorer(_) => forma_core::workspace_explorer(root)
                .map(OperationResult::from)
                .or_else(|error| Ok(core_error_result(Operation::WorkspaceExplorer, error))),
            OperationRequest::WorkspaceExplorerEntries(request) => {
                forma_core::workspace_explorer_entries(
                    root,
                    &request.taxonomy_id,
                    &request.term_id,
                    request.cursor.as_deref(),
                    request.limit.unwrap_or(100),
                )
                .map(OperationResult::from)
                .or_else(|error| {
                    Ok(core_error_result(
                        Operation::WorkspaceExplorerEntries,
                        error,
                    ))
                })
            }
            OperationRequest::WorkspaceExplain(request) => {
                match (request.path, request.space, request.entry) {
                    (Some(path), None, None) => forma_core::explain_workspace_path(root, &path)
                        .map(OperationResult::from)
                        .or_else(|error| Ok(core_error_result(Operation::WorkspaceExplain, error))),
                    (None, Some(space), Some(entry)) => {
                        forma_core::explain_workspace_entry(root, &space, &entry)
                            .map(OperationResult::from)
                            .or_else(|error| {
                                Ok(core_error_result(Operation::WorkspaceExplain, error))
                            })
                    }
                    _ => Err(OperationError::InvalidParams),
                }
            }
            OperationRequest::Inspect(request) => {
                match (request.path, request.space, request.entry) {
                    (Some(path), None, None) => forma_core::inspect_entry_by_path(root, &path)
                        .map(OperationResult::from)
                        .or_else(|error| Ok(core_error_result(Operation::Inspect, error))),
                    (None, Some(space), Some(entry)) => {
                        forma_core::inspect_entry_by_space(root, &space, &entry)
                            .map(OperationResult::from)
                            .or_else(|error| Ok(core_error_result(Operation::Inspect, error)))
                    }
                    _ => Err(OperationError::InvalidParams),
                }
            }
            OperationRequest::List(request) => forma_core::list_space(root, &request.space)
                .map(OperationResult::from)
                .or_else(|error| Ok(core_error_result(Operation::List, error))),
            OperationRequest::Create(request) => {
                forma_core::create_entry(root, &request.space, request.inputs)
                    .map(OperationResult::from)
                    .or_else(|error| Ok(core_error_result(Operation::Create, error)))
            }
            OperationRequest::CreatePreview(request) => {
                forma_core::create_preview(root, &request.space, request.inputs)
                    .map(OperationResult::from)
                    .or_else(|error| Ok(core_error_result(Operation::CreatePreview, error)))
            }
            OperationRequest::Init(request) => forma_core::init_workspace(
                root,
                request
                    .name
                    .as_deref()
                    .unwrap_or("Untitled Forma Workspace"),
                request.language.as_deref().unwrap_or("en"),
                request.timezone.as_deref().unwrap_or("UTC"),
            )
            .map(OperationResult::from)
            .or_else(|error| Ok(core_error_result(Operation::Init, error))),
            OperationRequest::ViewRender(request) => {
                forma_core::render_view(root, &request.view, request.params)
                    .map(OperationResult::from)
                    .or_else(|error| Ok(core_error_result(Operation::ViewRender, error)))
            }
            OperationRequest::FileRender(request) => {
                forma_core::render_file(root, &request.path, &request.format)
                    .map(OperationResult::from)
                    .or_else(|error| Ok(core_error_result(Operation::FileRender, error)))
            }
            OperationRequest::FileReferences(request) => {
                forma_core::list_file_references(root, &request.path)
                    .map(OperationResult::from)
                    .or_else(|error| Ok(core_error_result(Operation::FileReferences, error)))
            }
            OperationRequest::ReferenceResolve(request) => forma_core::resolve_reference(
                root,
                &request.source_path,
                &request.target,
                request.intent,
                request.fragment,
            )
            .map(OperationResult::from)
            .or_else(|error| Ok(core_error_result(Operation::ReferenceResolve, error))),
            OperationRequest::WorkspaceHealth(_) => forma_core::operations::workspace_health(root)
                .map(OperationResult::from)
                .or_else(|error| Ok(core_error_result(Operation::WorkspaceHealth, error))),
            OperationRequest::SkillsList(_) => forma_core::skills_list(root)
                .map(OperationResult::from)
                .or_else(|error| Ok(core_error_result(Operation::SkillsList, error))),
            OperationRequest::SkillsGet(request) => {
                forma_core::skills_get(root, &request.id, request.full)
                    .map(OperationResult::from)
                    .or_else(|error| Ok(core_error_result(Operation::SkillsGet, error)))
            }
            OperationRequest::DocsList(_) => forma_core::docs_list()
                .map(OperationResult::from)
                .or_else(|error| Ok(core_error_result(Operation::DocsList, error))),
            OperationRequest::DocsGet(request) => forma_core::docs_get(&request.id)
                .map(OperationResult::from)
                .or_else(|error| Ok(core_error_result(Operation::DocsGet, error))),
            OperationRequest::ToolsList(_) => Ok(OperationResult::from(forma_core::list_tools())),
            OperationRequest::ToolsDescribe(request) => Ok(OperationResult::from(
                forma_core::describe_tool(&request.id),
            )),
            OperationRequest::ToolsSchemaValidate(request) => forma_core::validate_structured_data(
                root,
                &request.path,
                &request.schema,
                request.format.as_deref(),
            )
            .map(OperationResult::from)
            .or_else(|error| Ok(core_error_result(Operation::ToolsSchemaValidate, error))),
        }
    }

    pub fn handle_json_rpc(&self, body: &[u8]) -> Value {
        self.handle_json_rpc_using(body, |operation| self.dispatch(operation))
    }

    pub fn handle_json_rpc_using(
        &self,
        body: &[u8],
        dispatch: impl FnOnce(OperationRequest) -> Result<OperationResult, OperationError>,
    ) -> Value {
        let value = match serde_json::from_slice::<Value>(body) {
            Ok(value) => value,
            Err(_) => {
                return json_rpc_error(
                    Value::Null,
                    JsonRpcErrorCode::ParseError,
                    "Parse error.",
                    "parse.error",
                );
            }
        };

        let request = match JsonRpcRequest::from_value(value) {
            Ok(request) => request,
            Err(error) => return error.into_response(),
        };

        let id = request.id.clone();
        let operation = match operation_from_method(&request.method, request.params) {
            Ok(operation) => operation,
            Err(error) => return error.with_id(id).into_response(),
        };

        match dispatch(operation) {
            Ok(result) => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": result,
            }),
            Err(OperationError::InvalidParams) => JsonRpcFailure::new(
                id,
                JsonRpcErrorCode::InvalidParams,
                "Invalid params.",
                "params.invalid",
            )
            .into_response(),
            Err(OperationError::Failed) => JsonRpcFailure::new(
                id,
                JsonRpcErrorCode::InternalError,
                "Internal error.",
                "operation.failed",
            )
            .into_response(),
        }
    }

    pub fn handle_json_rpc_text(&self, body: &[u8]) -> String {
        self.handle_json_rpc(body).to_string()
    }
}

fn core_error_result(operation: Operation, error: forma_core::OperationError) -> OperationResult {
    OperationResult::failed(operation, forma_core::operation_error_diagnostic(error))
}

#[derive(Debug, Clone)]
struct JsonRpcRequest {
    id: Value,
    method: String,
    params: Option<Value>,
}

impl JsonRpcRequest {
    fn from_value(value: Value) -> Result<Self, JsonRpcFailure> {
        let Value::Object(mut object) = value else {
            let code = if value.is_array() {
                "request.batchUnsupported"
            } else {
                "request.objectRequired"
            };
            return Err(JsonRpcFailure::new(
                Value::Null,
                JsonRpcErrorCode::InvalidRequest,
                "Invalid Request.",
                code,
            ));
        };

        let id = match object.remove("id") {
            Some(id) => id,
            None => {
                return Err(JsonRpcFailure::new(
                    Value::Null,
                    JsonRpcErrorCode::InvalidRequest,
                    "Invalid Request.",
                    "request.idRequired",
                ));
            }
        };

        match object.remove("jsonrpc") {
            Some(Value::String(version)) if version == "2.0" => {}
            _ => {
                return Err(JsonRpcFailure::new(
                    id,
                    JsonRpcErrorCode::InvalidRequest,
                    "Invalid Request.",
                    "request.jsonrpcRequired",
                ));
            }
        }

        let method = match object.remove("method") {
            Some(Value::String(method)) if !method.is_empty() => method,
            _ => {
                return Err(JsonRpcFailure::new(
                    id,
                    JsonRpcErrorCode::InvalidRequest,
                    "Invalid Request.",
                    "request.methodRequired",
                ));
            }
        };

        Ok(Self {
            id,
            method,
            params: object.remove("params"),
        })
    }
}

fn operation_from_method(
    method: &str,
    params: Option<Value>,
) -> Result<OperationRequest, JsonRpcFailure> {
    let params = match params {
        Some(Value::Object(params)) => Value::Object(params),
        Some(_) => {
            return Err(JsonRpcFailure::without_id(
                JsonRpcErrorCode::InvalidParams,
                "Invalid params.",
                "params.invalid",
            ));
        }
        None => json!({}),
    };

    match method {
        "check" => serde_json::from_value::<CheckRequest>(params)
            .map(OperationRequest::Check)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "inspect" => serde_json::from_value::<InspectRequest>(params)
            .map(OperationRequest::Inspect)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "list" => serde_json::from_value::<ListRequest>(params)
            .map(OperationRequest::List)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "create" => serde_json::from_value::<CreateRequest>(params)
            .map(OperationRequest::Create)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "create.preview" => serde_json::from_value::<CreatePreviewRequest>(params)
            .map(OperationRequest::CreatePreview)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "init" => serde_json::from_value::<InitRequest>(params)
            .map(OperationRequest::Init)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "view.render" => serde_json::from_value::<ViewRenderRequest>(params)
            .map(OperationRequest::ViewRender)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "file.render" => serde_json::from_value::<FileRenderRequest>(params)
            .map(OperationRequest::FileRender)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "file.references" => serde_json::from_value::<FileReferencesRequest>(params)
            .map(OperationRequest::FileReferences)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "reference.resolve" => serde_json::from_value::<ReferenceResolveRequest>(params)
            .map(OperationRequest::ReferenceResolve)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "config.inspect" => match serde_json::from_value::<ConfigInspectRequest>(params) {
            Ok(request) => {
                if let Some(path) = request.path.as_deref()
                    && forma_core::WorkspacePath::parse_cli(path).is_err()
                {
                    return Err(JsonRpcFailure::without_id(
                        JsonRpcErrorCode::InvalidParams,
                        "Invalid params.",
                        "params.invalid",
                    ));
                }
                Ok(OperationRequest::ConfigInspect(request))
            }
            Err(_) => Err(JsonRpcFailure::without_id(
                JsonRpcErrorCode::InvalidParams,
                "Invalid params.",
                "params.invalid",
            )),
        },
        "config.summary" => serde_json::from_value::<ConfigSummaryRequest>(params)
            .map(OperationRequest::ConfigSummary)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "files.list" => serde_json::from_value::<FilesListRequest>(params)
            .map(OperationRequest::FilesList)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "workspace.health" => serde_json::from_value::<WorkspaceHealthRequest>(params)
            .map(OperationRequest::WorkspaceHealth)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "skills.list" => serde_json::from_value::<SkillsListRequest>(params)
            .map(OperationRequest::SkillsList)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "skills.get" => serde_json::from_value::<SkillsGetRequest>(params)
            .map(OperationRequest::SkillsGet)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "docs.list" => serde_json::from_value::<DocsListRequest>(params)
            .map(OperationRequest::DocsList)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "docs.get" => serde_json::from_value::<DocsGetRequest>(params)
            .map(OperationRequest::DocsGet)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "tools.list" => serde_json::from_value::<ToolsListRequest>(params)
            .map(OperationRequest::ToolsList)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "tools.describe" => serde_json::from_value::<ToolsDescribeRequest>(params)
            .map(OperationRequest::ToolsDescribe)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "tools.schema.validate" => serde_json::from_value::<ToolsSchemaValidateRequest>(params)
            .map(OperationRequest::ToolsSchemaValidate)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "workspace.dashboard" => serde_json::from_value::<WorkspaceDashboardRequest>(params)
            .map(OperationRequest::WorkspaceDashboard)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "workspace.explorer" => serde_json::from_value::<WorkspaceExplorerRequest>(params)
            .map(OperationRequest::WorkspaceExplorer)
            .map_err(|_| {
                JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )
            }),
        "workspace.explorerEntries" => {
            serde_json::from_value::<WorkspaceExplorerEntriesRequest>(params)
                .map(OperationRequest::WorkspaceExplorerEntries)
                .map_err(|_| {
                    JsonRpcFailure::without_id(
                        JsonRpcErrorCode::InvalidParams,
                        "Invalid params.",
                        "params.invalid",
                    )
                })
        }
        "workspace.explain" => {
            let request =
                serde_json::from_value::<WorkspaceExplainRequest>(params).map_err(|_| {
                    JsonRpcFailure::without_id(
                        JsonRpcErrorCode::InvalidParams,
                        "Invalid params.",
                        "params.invalid",
                    )
                })?;
            match (&request.path, &request.space, &request.entry) {
                (Some(path), None, None) if forma_core::WorkspacePath::parse_cli(path).is_ok() => {
                    Ok(OperationRequest::WorkspaceExplain(request))
                }
                (None, Some(_), Some(_)) => Ok(OperationRequest::WorkspaceExplain(request)),
                _ => Err(JsonRpcFailure::without_id(
                    JsonRpcErrorCode::InvalidParams,
                    "Invalid params.",
                    "params.invalid",
                )),
            }
        }
        _ => Err(JsonRpcFailure::without_id(
            JsonRpcErrorCode::MethodNotFound,
            "Method not found.",
            "method.notFound",
        )),
    }
}

impl From<forma_core::CheckResult> for OperationResult {
    fn from(result: forma_core::CheckResult) -> Self {
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data: BTreeMap::new(),
        }
    }
}

impl From<forma_core::ToolsListResult> for OperationResult {
    fn from(result: forma_core::ToolsListResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert("tools".to_string(), json!(result.tools));
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::ToolsDescribeResult> for OperationResult {
    fn from(result: forma_core::ToolsDescribeResult) -> Self {
        let mut data = BTreeMap::new();
        if let Some(tool) = result.tool {
            data.insert("tool".to_string(), json!(tool));
        }
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::SchemaValidateResult> for OperationResult {
    fn from(result: forma_core::SchemaValidateResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert("schema".to_string(), json!(result.schema));
        data.insert("format".to_string(), json!(result.format));
        data.insert("documents".to_string(), json!(result.documents));
        data.insert("validDocuments".to_string(), json!(result.valid_documents));
        data.insert("valid".to_string(), json!(result.valid));
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: Some(result.path),
            data,
        }
    }
}

impl From<forma_core::SkillsListResult> for OperationResult {
    fn from(result: forma_core::SkillsListResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert("workspace".to_string(), json!(result.workspace));
        data.insert("skills".to_string(), json!(result.skills));
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::SkillsGetResult> for OperationResult {
    fn from(result: forma_core::SkillsGetResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert("workspace".to_string(), json!(result.workspace));
        if let Some(skill) = result.skill {
            data.insert("skill".to_string(), json!(skill));
        }
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::DocsListResult> for OperationResult {
    fn from(result: forma_core::DocsListResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert("docs".to_string(), json!(result.docs));
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::DocsGetResult> for OperationResult {
    fn from(result: forma_core::DocsGetResult) -> Self {
        let mut data = BTreeMap::new();
        if let Some(doc) = result.doc {
            data.insert("doc".to_string(), json!(doc));
        }
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::CreateResult> for OperationResult {
    fn from(result: forma_core::CreateResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert("workspace".to_string(), json!(result.workspace));
        data.insert("created".to_string(), json!(result.created));
        data.insert("inputs".to_string(), json!(result.inputs));
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::CreatePreviewResult> for OperationResult {
    fn from(result: forma_core::CreatePreviewResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert("workspace".to_string(), json!(result.workspace));
        data.insert("target".to_string(), json!(result.target));
        data.insert("inputs".to_string(), json!(result.inputs));
        data.insert("content".to_string(), json!(result.content));
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::InitResult> for OperationResult {
    fn from(result: forma_core::InitResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert("workspace".to_string(), json!(result.workspace));
        data.insert("writtenPaths".to_string(), json!(result.written_paths));
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::InspectResult> for OperationResult {
    fn from(result: forma_core::InspectResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert("workspace".to_string(), json!(result.workspace));
        data.insert("entry".to_string(), json!(result.entry));
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::ListResult> for OperationResult {
    fn from(result: forma_core::ListResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert("workspace".to_string(), json!(result.workspace));
        data.insert("space".to_string(), json!(result.space));
        data.insert("entries".to_string(), json!(result.entries));
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::ConfigInspectResult> for OperationResult {
    fn from(result: forma_core::ConfigInspectResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert("workspace".to_string(), json!(result.workspace));
        data.insert("config".to_string(), json!(result.config));
        data.insert("sources".to_string(), json!(result.sources));
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::ConfigSummaryResult> for OperationResult {
    fn from(result: forma_core::ConfigSummaryResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert("workspace".to_string(), json!(result.workspace));
        data.insert("overview".to_string(), json!(result.overview));
        data.insert("contentGroups".to_string(), json!(result.content_groups));
        data.insert("taxonomies".to_string(), json!(result.taxonomies));
        data.insert("semanticTypes".to_string(), json!(result.semantic_types));
        data.insert("views".to_string(), json!(result.views));
        data.insert("guidelines".to_string(), json!(result.guidelines));
        data.insert("runtimeValues".to_string(), json!(result.runtime_values));
        if let Some(sources) = result.guideline_sources {
            data.insert("guidelineSources".to_string(), json!(sources));
        }
        if let Some(sources) = result.sources {
            data.insert("sources".to_string(), json!(sources));
        }
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::FilesListResult> for OperationResult {
    fn from(result: forma_core::FilesListResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert("workspace".to_string(), json!(result.workspace));
        data.insert("files".to_string(), json!(result.files));
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::WorkspaceDashboardResult> for OperationResult {
    fn from(result: forma_core::WorkspaceDashboardResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert(
            "routeProjectionVersion".to_string(),
            json!(result.route_projection_version),
        );
        data.insert(
            "canonicalLanguage".to_string(),
            json!(result.canonical_language),
        );
        data.insert("workspace".to_string(), json!(result.workspace));
        data.insert("home".to_string(), json!(result.home));
        data.insert("directories".to_string(), json!(result.directories));
        data.insert("taxonomies".to_string(), json!(result.taxonomies));
        data.insert("spaces".to_string(), json!(result.spaces));
        data.insert("entries".to_string(), json!(result.entries));
        data.insert("views".to_string(), json!(result.views));
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::WorkspaceExplorerResult> for OperationResult {
    fn from(result: forma_core::WorkspaceExplorerResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert("workspace".to_string(), json!(result.workspace));
        data.insert("taxonomies".to_string(), json!(result.taxonomies));
        data.insert("views".to_string(), json!(result.views));
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::WorkspaceExplorerEntriesResult> for OperationResult {
    fn from(result: forma_core::WorkspaceExplorerEntriesResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert("workspace".to_string(), json!(result.workspace));
        data.insert("taxonomyId".to_string(), json!(result.taxonomy_id));
        data.insert("termId".to_string(), json!(result.term_id));
        data.insert("entries".to_string(), json!(result.entries));
        if let Some(next_cursor) = result.next_cursor {
            data.insert("nextCursor".to_string(), json!(next_cursor));
        }
        data.insert("total".to_string(), json!(result.total));
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::WorkspaceExplainResult> for OperationResult {
    fn from(result: forma_core::WorkspaceExplainResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert("workspace".to_string(), json!(result.workspace));
        data.insert("target".to_string(), json!(result.target));
        data.insert("contentGroups".to_string(), json!(result.content_groups));
        data.insert("taxonomies".to_string(), json!(result.taxonomies));
        data.insert("effective".to_string(), json!(result.effective));
        data.insert("provenance".to_string(), json!(result.provenance));
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::ViewRenderResult> for OperationResult {
    fn from(result: forma_core::ViewRenderResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert("workspace".to_string(), json!(result.workspace));
        if let Some(view) = result.view {
            data.insert("view".to_string(), json!(view));
        }
        if let Some(render) = result.render {
            data.insert("render".to_string(), json!(render));
        }
        if let Some(document) = result.document {
            data.insert("document".to_string(), json!(document));
        }
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::FileRenderResult> for OperationResult {
    fn from(result: forma_core::FileRenderResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert("workspace".to_string(), json!(result.workspace));
        data.insert("file".to_string(), json!(result.file));
        data.insert("render".to_string(), json!(result.render));
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::FileReferencesResult> for OperationResult {
    fn from(result: forma_core::FileReferencesResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert("workspace".to_string(), json!(result.workspace));
        data.insert("file".to_string(), json!(result.file));
        data.insert("outgoing".to_string(), json!(result.outgoing));
        data.insert("backlinks".to_string(), json!(result.backlinks));
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::ReferenceResolveResult> for OperationResult {
    fn from(result: forma_core::ReferenceResolveResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert("workspace".to_string(), json!(result.workspace));
        data.insert("sourcePath".to_string(), json!(result.source_path));
        data.insert("rawTarget".to_string(), json!(result.raw_target));
        data.insert("intent".to_string(), json!(result.intent));
        if let Some(target) = result.target {
            data.insert("target".to_string(), json!(target));
        }
        if !result.candidates.is_empty() {
            data.insert("candidates".to_string(), json!(result.candidates));
        }
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

impl From<forma_core::operations::WorkspaceHealthResult> for OperationResult {
    fn from(result: forma_core::operations::WorkspaceHealthResult) -> Self {
        let mut data = BTreeMap::new();
        data.insert("workspace".to_string(), json!(result.workspace));
        data.insert("findings".to_string(), json!(result.findings));
        Self {
            schema_version: result.schema_version,
            operation: result.operation,
            status: result.status,
            summary: Some(result.summary),
            diagnostics: result.diagnostics,
            path: None,
            data,
        }
    }
}

fn default_render_format() -> String {
    "html".to_string()
}

#[derive(Debug, Clone)]
struct JsonRpcFailure {
    id: Value,
    code: JsonRpcErrorCode,
    message: &'static str,
    data_code: &'static str,
}

impl JsonRpcFailure {
    fn new(
        id: Value,
        code: JsonRpcErrorCode,
        message: &'static str,
        data_code: &'static str,
    ) -> Self {
        Self {
            id,
            code,
            message,
            data_code,
        }
    }

    fn without_id(code: JsonRpcErrorCode, message: &'static str, data_code: &'static str) -> Self {
        Self::new(Value::Null, code, message, data_code)
    }

    fn with_id(mut self, id: Value) -> Self {
        self.id = id;
        self
    }

    fn into_response(self) -> Value {
        json_rpc_error(self.id, self.code, self.message, self.data_code)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i64)]
pub enum JsonRpcErrorCode {
    ParseError = -32700,
    InvalidRequest = -32600,
    MethodNotFound = -32601,
    InvalidParams = -32602,
    InternalError = -32603,
}

fn json_rpc_error(
    id: Value,
    code: JsonRpcErrorCode,
    message: &'static str,
    data_code: &'static str,
) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code as i64,
            "message": message,
            "data": {
                "code": data_code,
                "details": [],
            },
        },
    })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::time::{SystemTime, UNIX_EPOCH};

    use serde_json::json;

    use super::{Dispatcher, JsonRpcErrorCode};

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

    fn write_config(root: &Path, yaml: &str) {
        fs::write(
            root.join(".forma.md"),
            format!("---\n{}---\n\n# Forma Workspace\n", yaml),
        )
        .unwrap();
    }

    #[test]
    fn json_rpc_rejects_parse_errors() {
        let response = Dispatcher::default().handle_json_rpc(b"{");

        assert!(response.get("result").is_none());
        assert_eq!(response["jsonrpc"], "2.0");
        assert_eq!(response["id"], serde_json::Value::Null);
        assert_eq!(
            response["error"]["code"],
            JsonRpcErrorCode::ParseError as i64
        );
        assert_eq!(response["error"]["data"]["code"], "parse.error");
    }

    #[test]
    fn json_rpc_rejects_invalid_requests() {
        let response = Dispatcher::default()
            .handle_json_rpc(br#"[{"jsonrpc":"2.0","id":1,"method":"check","params":{}}]"#);

        assert_eq!(response["id"], serde_json::Value::Null);
        assert_eq!(
            response["error"]["code"],
            JsonRpcErrorCode::InvalidRequest as i64
        );
        assert_eq!(
            response["error"]["data"]["code"],
            "request.batchUnsupported"
        );
    }

    #[test]
    fn json_rpc_rejects_notifications() {
        let response = Dispatcher::default()
            .handle_json_rpc(br#"{"jsonrpc":"2.0","method":"check","params":{}}"#);

        assert_eq!(response["id"], serde_json::Value::Null);
        assert_eq!(
            response["error"]["code"],
            JsonRpcErrorCode::InvalidRequest as i64
        );
        assert_eq!(response["error"]["data"]["code"], "request.idRequired");
    }

    #[test]
    fn json_rpc_rejects_missing_jsonrpc() {
        let response =
            Dispatcher::default().handle_json_rpc(br#"{"id":"1","method":"check","params":{}}"#);

        assert_eq!(response["id"], "1");
        assert_eq!(
            response["error"]["code"],
            JsonRpcErrorCode::InvalidRequest as i64
        );
        assert_eq!(response["error"]["data"]["code"], "request.jsonrpcRequired");
    }

    #[test]
    fn json_rpc_rejects_missing_method() {
        let response =
            Dispatcher::default().handle_json_rpc(br#"{"jsonrpc":"2.0","id":"1","params":{}}"#);

        assert_eq!(response["id"], "1");
        assert_eq!(
            response["error"]["code"],
            JsonRpcErrorCode::InvalidRequest as i64
        );
        assert_eq!(response["error"]["data"]["code"], "request.methodRequired");
    }

    #[test]
    fn json_rpc_reports_method_not_found() {
        let response = Dispatcher::default().handle_json_rpc(
            br#"{"jsonrpc":"2.0","id":"1","method":"missing.operation","params":{}}"#,
        );

        assert_eq!(response["id"], "1");
        assert_eq!(
            response["error"]["code"],
            JsonRpcErrorCode::MethodNotFound as i64
        );
        assert_eq!(response["error"]["data"]["code"], "method.notFound");
    }

    #[test]
    fn json_rpc_reports_invalid_params() {
        let response = Dispatcher::default()
            .handle_json_rpc(br#"{"jsonrpc":"2.0","id":"1","method":"check","params":[]}"#);

        assert_eq!(response["id"], "1");
        assert_eq!(
            response["error"]["code"],
            JsonRpcErrorCode::InvalidParams as i64
        );
        assert_eq!(response["error"]["data"]["code"], "params.invalid");
    }

    #[test]
    fn json_rpc_rejects_unknown_params() {
        let response = Dispatcher::default().handle_json_rpc(
            br#"{"jsonrpc":"2.0","id":"1","method":"check","params":{"unexpected":true}}"#,
        );

        assert_eq!(response["id"], "1");
        assert_eq!(
            response["error"]["code"],
            JsonRpcErrorCode::InvalidParams as i64
        );
        assert_eq!(response["error"]["data"]["code"], "params.invalid");
    }

    #[test]
    fn json_rpc_dispatches_successfully() {
        let response = Dispatcher::default()
            .handle_json_rpc(br#"{"jsonrpc":"2.0","id":"1","method":"check","params":{}}"#);

        assert!(response.get("error").is_none());
        assert_eq!(response["jsonrpc"], "2.0");
        assert_eq!(response["id"], "1");
        assert_eq!(response["result"]["schemaVersion"], 1);
        assert_eq!(response["result"]["operation"], "check");
        assert_eq!(response["result"]["status"], "failed");
        assert_eq!(
            response["result"]["summary"],
            json!({"errors":2,"warnings":0,"infos":0})
        );
        assert!(
            response["result"]["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .any(|diagnostic| diagnostic["code"] == "route.preflightIncomplete")
        );
    }

    #[test]
    fn json_rpc_dispatches_config_summary_with_opt_in_sources() {
        let root = fixture_root("config-summary-rpc");
        copy_starter_workspace(&root);
        let config_path = root.join(".forma.md");
        let config = fs::read_to_string(&config_path).unwrap();
        fs::write(
            config_path,
            config.replacen(
                "schemaVersion: 1",
                "schemaVersion: 1\nguidelines: ['guidelines/*.md']",
                1,
            ),
        )
        .unwrap();
        fs::create_dir_all(root.join("guidelines")).unwrap();
        fs::write(root.join("guidelines/task-selection.md"), "# Selection\n").unwrap();
        fs::write(
            root.join("guidelines/workspace-operations.md"),
            "# Operations\n",
        )
        .unwrap();

        let response = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"1","method":"config.summary","params":{"group":"tasks","sources":true}}"#,
        );

        assert_eq!(response["result"]["operation"], "config.summary");
        assert_eq!(response["result"]["contentGroups"][0]["id"], "tasks");
        assert_eq!(response["result"]["overview"]["contentGroups"], 1);
        assert!(response["result"]["sources"].is_array());
        assert!(response["result"]["guidelineSources"].is_array());
        let source = response["result"]["guidelineSources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|source| source["pattern"] == "guidelines/*.md")
            .unwrap();
        assert_eq!(
            source["paths"],
            json!([
                "guidelines/task-selection.md",
                "guidelines/workspace-operations.md"
            ])
        );
        assert_eq!(response["result"]["guidelines"], source["paths"]);
        assert!(response["result"]["config"].is_null());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn json_rpc_config_summary_omits_sources_by_default_and_reports_missing_group() {
        let root = fixture_root("config-summary-rpc-defaults");
        copy_starter_workspace(&root);

        let response = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"1","method":"config.summary","params":{}}"#,
        );
        assert!(response["result"].get("sources").is_none());
        assert!(response["result"].get("guidelineSources").is_none());

        let missing = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"2","method":"config.summary","params":{"group":"missing"}}"#,
        );
        assert_eq!(missing["result"]["status"], "failed");
        assert_eq!(
            missing["result"]["diagnostics"][0]["code"],
            "contentGroup.notFound"
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn json_rpc_config_summary_rejects_unknown_params() {
        let response = Dispatcher::default().handle_json_rpc(
            br#"{"jsonrpc":"2.0","id":"1","method":"config.summary","params":{"unexpected":true}}"#,
        );

        assert_eq!(
            response["error"]["code"],
            JsonRpcErrorCode::InvalidParams as i64
        );
        assert_eq!(response["error"]["data"]["code"], "params.invalid");
    }

    #[test]
    fn json_rpc_dispatches_init() {
        let root = fixture_root("init-rpc");
        fs::create_dir_all(&root).unwrap();

        let response = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"1","method":"init","params":{"name":"Acme Content"}}"#,
        );

        assert_eq!(response["result"]["operation"], "init");
        assert_eq!(response["result"]["status"], "passed");
        assert_eq!(response["result"]["workspace"]["name"], "Acme Content");
        assert!(root.join(".forma.md").is_file());
        assert!(root.join(".agents/skills/forma-cli/SKILL.md").is_file());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn json_rpc_dispatches_create_preview_without_writing() {
        let root = fixture_root("create-preview-rpc");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);

        let response = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"preview","method":"create.preview","params":{"space":"notes","inputs":{"title":"RPC Preview"}}}"#,
        );

        assert_eq!(response["result"]["operation"], "create.preview");
        assert_eq!(response["result"]["target"]["path"], "notes/rpc-preview.md");
        assert_eq!(response["result"]["target"]["writable"], true);
        assert_eq!(
            response["result"]["content"]["frontmatter"]["title"],
            "RPC Preview"
        );
        assert!(!root.join("notes/rpc-preview.md").exists());

        let unknown = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"unknown","method":"create.preview","params":{"space":"notes","unexpected":true}}"#,
        );
        assert_eq!(
            unknown["error"]["code"],
            JsonRpcErrorCode::InvalidParams as i64
        );
        assert_eq!(unknown["error"]["data"]["code"], "params.invalid");

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rpc_create_rejects_the_same_schema_error_as_preview() {
        let root = fixture_root("rpc-create-invalid-input-type");
        copy_starter_workspace(&root);
        let call = |method: &str| {
            let request = json!({
                "jsonrpc":"2.0", "id":1, "method":method,
                "params":{"space":"notes","inputs":{"title":"Probe","summary":42}}
            });
            handle_json_rpc(&root, request.to_string().as_bytes())["result"].clone()
        };
        let preview = call("create.preview");
        assert_eq!(preview["status"], "failed");
        assert_eq!(preview["content"]["frontmatter"]["summary"], 42);
        assert_eq!(preview["diagnostics"][0]["code"], "schema.type.invalid");
        let create = call("create");
        assert_eq!(create["status"], "failed");
        assert_eq!(create["diagnostics"], preview["diagnostics"]);
        assert!(!root.join("notes/probe.md").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rpc_create_and_preview_share_markdown_rendering_and_template_errors() {
        let root = fixture_root("rpc-markdown-template");
        copy_starter_workspace(&root);
        let path = ".forma/spaces/templates/note.md";
        let title = "Review \"draft\"\n---\n{{ input.slug }}";
        let call = |method: &str, slug: &str| {
            let request = json!({
                "jsonrpc":"2.0","id":1,"method":method,
                "params":{"space":"notes","inputs":{"title":title,"slug":slug}}
            });
            handle_json_rpc(&root, request.to_string().as_bytes())["result"].clone()
        };
        fs::write(
            root.join(path),
            "---\ntitle: '{{ input.title }}'\n---\n# {{ input.title }}\n",
        )
        .unwrap();
        let preview = call("create.preview", "review");
        assert_eq!(preview["content"]["frontmatter"]["title"], title);
        assert!(!root.join("notes/review.md").exists());
        assert_eq!(call("create", "review")["status"], "passed");
        assert_eq!(
            preview["content"]["source"],
            fs::read_to_string(root.join("notes/review.md")).unwrap()
        );

        fs::write(root.join(path), "---\ntitle: [\n---\nBody").unwrap();
        let check = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"check","method":"check","params":{}}"#,
        );
        assert_eq!(check["result"]["status"], "failed", "{check:?}");
        assert!(
            check["result"]["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["code"] == "template.structuredInvalid" && d["path"] == path)
        );
        for method in ["create.preview", "create"] {
            let result = call(method, "invalid");
            assert_eq!(result["status"], "failed");
            assert_eq!(
                result["diagnostics"][0]["code"],
                "template.structuredInvalid"
            );
            assert_eq!(result["diagnostics"][0]["path"], path);
        }
        assert!(!root.join("notes/invalid.md").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rpc_check_surfaces_preflight_without_blocking_other_operations() {
        let root = fixture_root("rpc-preflight");
        copy_starter_workspace(&root);
        fs::write(
            root.join(".forma/views/broken.md"),
            "---\nschemaVersion: 1\nkind: view\nmode: llist\n---\n",
        )
        .unwrap();
        let response = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":1,"method":"check","params":{}}"#,
        );
        assert_eq!(response["result"]["status"], "failed");
        assert!(
            response["result"]["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["code"] == "view.modeInvalid" && d["path"] == ".forma/views/broken.md")
        );
        let preview = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":2,"method":"create.preview","params":{"space":"notes","inputs":{"title":"Probe"}}}"#,
        );
        assert_eq!(preview["result"]["status"], "passed", "{preview:?}");
        assert!(!root.join("notes/probe.md").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn json_rpc_rejects_legacy_file_methods() {
        let root = fixture_root("legacy-file-methods");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);

        for method in ["entry.render", "references.list"] {
            let body = format!(
                r#"{{"jsonrpc":"2.0","id":"1","method":"{method}","params":{{"path":"notes/source.md"}}}}"#
            );
            let response = Dispatcher::new(&root).handle_json_rpc(body.as_bytes());

            assert_eq!(response["id"], "1");
            assert_eq!(
                response["error"]["code"],
                JsonRpcErrorCode::MethodNotFound as i64
            );
            assert_eq!(response["error"]["data"]["code"], "method.notFound");
        }

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn json_rpc_dispatches_file_render() {
        let root = fixture_root("file-render-rpc");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("notes/source.md"),
            "---\nkind: note\ntitle: Source\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Source\n",
        )
        .unwrap();

        let response = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"1","method":"file.render","params":{"path":"notes/source.md","format":"html"}}"#,
        );
        assert_eq!(response["result"]["operation"], "file.render");
        assert_eq!(response["result"]["file"]["path"], "notes/source.md");

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn json_rpc_dispatches_file_references() {
        let root = fixture_root("file-references-rpc");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("notes/source.md"),
            "---\nkind: note\ntitle: Source\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Source\n",
        )
        .unwrap();

        let response = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"1","method":"file.references","params":{"path":"notes/source.md"}}"#,
        );
        assert_eq!(response["result"]["operation"], "file.references");
        assert_eq!(response["result"]["file"]["path"], "notes/source.md");

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn json_rpc_dispatches_reference_resolve() {
        let root = fixture_root("reference-resolve-rpc");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("notes/source.md"),
            "---\nkind: note\ntitle: Source\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Source\n",
        )
        .unwrap();
        fs::write(
            root.join("notes/target.md"),
            "---\nkind: note\ntitle: Target\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Target\n\n## Details\n",
        )
        .unwrap();

        let response = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"1","method":"reference.resolve","params":{"sourcePath":"notes/source.md","target":"target#Details","intent":"link"}}"#,
        );

        assert_eq!(response["result"]["operation"], "reference.resolve");
        assert_eq!(response["result"]["status"], "passed");
        assert_eq!(response["result"]["target"]["path"], "notes/target.md");
        assert_eq!(response["result"]["target"]["fragment"], "Details");
        assert!(response["result"]["target"]["fragmentLocation"]["line"].is_number());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn json_rpc_view_render_includes_editor_document_source_mapping() {
        let root = fixture_root("view-document-rpc");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join(".forma/views/editor-list.md"),
            "---\nkind: view\nmode: list\ntitle: Editor List\nsource:\n  type: pages\n---\n\n# Editor List\n\nBefore.\n\n<!-- forma:content -->\n\nAfter.\n",
        )
        .unwrap();

        let response = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"1","method":"view.render","params":{"view":".forma/views/editor-list"}}"#,
        );

        assert_eq!(response["result"]["operation"], "view.render");
        assert!(
            response["result"]["document"]["bodySource"]
                .as_str()
                .unwrap()
                .contains("After.")
        );
        assert_eq!(
            response["result"]["document"]["mounts"][0]["kind"],
            "content"
        );
        assert!(response["result"]["document"]["mounts"][0]["startOffset"].is_number());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn json_rpc_dispatches_workspace_dashboard() {
        let root = fixture_root("workspace-dashboard-rpc");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("notes/source.md"),
            "---\nkind: note\ntitle: Source\nsummary: Dashboard source\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Source\n",
        )
        .unwrap();

        let response = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"1","method":"workspace.dashboard","params":{}}"#,
        );

        assert_eq!(response["result"]["operation"], "workspace.dashboard");
        assert_eq!(
            response["result"]["workspace"]["name"],
            "Choral Forma Getting Started Workspace"
        );
        assert!(response["result"]["spaces"].as_array().unwrap().len() >= 3);
        assert_eq!(response["result"]["entries"][0]["path"], "notes/source.md");
        assert!(response["result"]["views"].as_array().unwrap().len() >= 3);
        assert!(
            response["result"]["views"]
                .as_array()
                .unwrap()
                .iter()
                .any(|view| view["kind"] == "table")
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn json_rpc_dispatches_compact_and_paginated_workspace_explorer_operations() {
        let root = fixture_root("workspace-explorer-rpc");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("notes/source.md"),
            "---\nkind: note\ntitle: Source\nsummary: Explorer source\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n",
        )
        .unwrap();

        let explorer = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"1","method":"workspace.explorer","params":{}}"#,
        );
        assert_eq!(explorer["result"]["operation"], "workspace.explorer");
        assert!(explorer["result"].get("entries").is_none());
        assert!(
            explorer["result"]["taxonomies"][0]["terms"][0]
                .get("entries")
                .is_none()
        );

        let entries = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"2","method":"workspace.explorerEntries","params":{"taxonomyId":"spaces","termId":"notes","limit":1}}"#,
        );
        assert_eq!(entries["result"]["operation"], "workspace.explorerEntries");
        assert_eq!(entries["result"]["entries"][0]["path"], "notes/source.md");
        assert_eq!(entries["result"]["total"], 1);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn json_rpc_dispatches_workspace_explain_by_path_and_entry_locator() {
        let root = fixture_root("workspace-explain-rpc");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("notes/explained.md"),
            "---\nkind: note\ntitle: Explained\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n",
        )
        .unwrap();

        let by_path = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"1","method":"workspace.explain","params":{"path":"notes/explained.md"}}"#,
        );
        assert_eq!(by_path["result"]["operation"], "workspace.explain");
        assert_eq!(by_path["result"]["target"]["path"], "notes/explained.md");
        assert_eq!(by_path["result"]["target"]["kind"], "content");
        assert_eq!(by_path["result"]["contentGroups"][0]["id"], "notes");
        assert_eq!(by_path["result"]["contentGroups"][0]["selected"], true);

        let by_entry = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"2","method":"workspace.explain","params":{"space":"notes","entry":"explained"}}"#,
        );
        assert_eq!(by_entry["result"]["target"], by_path["result"]["target"]);

        let missing_path = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"3","method":"workspace.explain","params":{"path":"notes/missing.md"}}"#,
        );
        assert_eq!(missing_path["result"]["target"]["exists"], false);
        assert_eq!(missing_path["result"]["target"]["kind"], "content");

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn json_rpc_workspace_explain_rejects_invalid_and_unknown_params() {
        for body in [
            br#"{"jsonrpc":"2.0","id":"1","method":"workspace.explain","params":{}}"#.as_slice(),
            br#"{"jsonrpc":"2.0","id":"2","method":"workspace.explain","params":{"path":"notes/a.md","space":"notes","entry":"a"}}"#.as_slice(),
            br#"{"jsonrpc":"2.0","id":"3","method":"workspace.explain","params":{"path":"../outside.md"}}"#.as_slice(),
            br#"{"jsonrpc":"2.0","id":"4","method":"workspace.explain","params":{"path":"notes/a.md","unexpected":true}}"#.as_slice(),
        ] {
            let response = Dispatcher::default().handle_json_rpc(body);
            assert_eq!(
                response["error"]["code"],
                JsonRpcErrorCode::InvalidParams as i64
            );
            assert_eq!(response["error"]["data"]["code"], "params.invalid");
        }
    }

    #[test]
    fn json_rpc_workspace_explorer_preserves_generic_taxonomy_presentation() {
        let root = fixture_root("workspace-explorer-presentation-rpc");
        fs::create_dir_all(root.join(".forma/classification")).unwrap();
        fs::create_dir_all(root.join("docs")).unwrap();
        write_config(
            &root,
            r#"schemaVersion: 1
workspace:
  name: Explorer Presentation
  canonicalLanguage: en
  supportedLanguages: [en]
  timezone: UTC
imports:
  - .forma/classification/*.md
"#,
        );
        fs::write(
            root.join(".forma/classification/areas.md"),
            "---\nschemaVersion: 1\nkind: taxonomy\nid: areas\ntitle: Areas\nmode: multiple\ndisplay:\n  order: 5\n  icon: shapes\n  color: \"#64748B\"\n---\n",
        )
        .unwrap();
        fs::write(
            root.join(".forma/classification/research.md"),
            "---\nschemaVersion: 1\nkind: term\ntaxonomy: areas\ntitle: Research\ndisplay:\n  icon: flask-conical\n  color: \"#4F7CAC\"\ninclude:\n  - docs/**/*.md\n---\n",
        )
        .unwrap();
        fs::write(
            root.join("docs/experiment.md"),
            "---\ntitle: Experiment\n---\n\n# Experiment\n",
        )
        .unwrap();

        let response = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"1","method":"workspace.explorer","params":{}}"#,
        );

        assert_eq!(response["result"]["operation"], "workspace.explorer");
        assert_eq!(response["result"]["taxonomies"][0]["id"], "areas");
        assert_eq!(
            response["result"]["taxonomies"][0]["display"],
            json!({"order": 5, "icon": "shapes", "color": "#64748B"})
        );
        assert_eq!(
            response["result"]["taxonomies"][0]["terms"][0]["display"],
            json!({"icon": "flask-conical", "color": "#4F7CAC"})
        );
        assert_eq!(
            response["result"]["taxonomies"][0]["terms"][0]["entryCount"],
            1
        );
        assert!(response["result"].get("spaces").is_none());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn json_rpc_dispatches_workspace_health() {
        let root = fixture_root("workspace-health-rpc");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);
        fs::write(
            root.join("notes/source.md"),
            "---\nkind: note\ntitle: Source\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Source\n\nMissing [[notes/missing]].\n",
        )
        .unwrap();

        let response = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"1","method":"workspace.health","params":{}}"#,
        );

        assert_eq!(response["result"]["operation"], "workspace.health");
        assert_eq!(
            response["result"]["workspace"]["name"],
            "Choral Forma Getting Started Workspace"
        );
        assert_eq!(response["result"]["status"], "warning");
        assert_eq!(
            response["result"]["findings"][0]["category"],
            "brokenReference"
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn json_rpc_dispatches_skills_list_and_get() {
        let root = fixture_root("skills-rpc");
        fs::create_dir_all(root.join("knowledge/guidelines")).unwrap();
        write_config(
            &root,
            "schemaVersion: 1\nworkspace:\n  name: Skills RPC\n  canonicalLanguage: en\n  supportedLanguages: [en]\n  timezone: UTC\nguidelines:\n  - knowledge/guidelines/authoring.md\n",
        );
        fs::write(
            root.join("knowledge/guidelines/authoring.md"),
            "---\nskill:\n  id: markdown-authoring\n  title: Agent Markdown Authoring\n  description: Use for Markdown edits.\n---\n\n# Authoring\n\n## Purpose\n\nHuman-facing background.\n\n## Agent Skill\n\nFollow the workflow.\n\n## Reference\n\nFull reference material.\n",
        )
        .unwrap();

        let list = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"1","method":"skills.list","params":{}}"#,
        );
        assert_eq!(list["result"]["operation"], "skills.list");
        assert_eq!(list["result"]["skills"][0]["id"], "forma-cli-core");
        assert!(
            list["result"]["skills"]
                .as_array()
                .unwrap()
                .iter()
                .any(|skill| skill["id"] == "markdown-authoring")
        );

        let get = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"2","method":"skills.get","params":{"id":"markdown-authoring"}}"#,
        );
        assert_eq!(get["result"]["operation"], "skills.get");
        assert!(
            get["result"]["skill"]["content"]
                .as_str()
                .unwrap()
                .contains("Follow the workflow.")
        );
        assert!(
            !get["result"]["skill"]["content"]
                .as_str()
                .unwrap()
                .contains("Human-facing background.")
        );

        let full_get = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"3","method":"skills.get","params":{"id":"markdown-authoring","full":true}}"#,
        );
        assert!(
            full_get["result"]["skill"]["content"]
                .as_str()
                .unwrap()
                .contains("Human-facing background.")
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn json_rpc_dispatches_embedded_docs_without_workspace_config() {
        let root = fixture_root("docs-rpc");
        fs::create_dir_all(&root).unwrap();

        let list = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"1","method":"docs.list","params":{}}"#,
        );
        assert_eq!(list["result"]["operation"], "docs.list");
        assert!(
            list["result"]["docs"]
                .as_array()
                .unwrap()
                .iter()
                .any(|doc| doc["id"] == "agents.workspace-troubleshooting")
        );

        let get = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"2","method":"docs.get","params":{"id":"cli.docs"}}"#,
        );
        assert_eq!(get["result"]["operation"], "docs.get");
        assert_eq!(get["result"]["doc"]["id"], "cli.docs");

        let missing = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"3","method":"docs.get","params":{"id":"missing.topic"}}"#,
        );
        assert_eq!(missing["result"]["status"], "failed");
        assert_eq!(missing["result"]["diagnostics"][0]["code"], "docs.notFound");

        fs::write(root.join(".forma.md"), "---\nschemaVersion: [\n---\n").unwrap();
        let malformed = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"4","method":"docs.get","params":{"id":"cli.docs"}}"#,
        );
        assert_eq!(malformed["result"]["status"], "passed");
        assert_eq!(malformed["result"]["doc"]["id"], "cli.docs");

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn json_rpc_lists_and_describes_built_in_tools() {
        let root = fixture_root("tools-registry-rpc");
        fs::create_dir_all(&root).unwrap();

        let list = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"1","method":"tools.list","params":{}}"#,
        );
        assert_eq!(list["result"]["operation"], "tools.list");
        assert_eq!(list["result"]["tools"][0]["id"], "schema.validate");

        let describe = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"2","method":"tools.describe","params":{"id":"schema.validate"}}"#,
        );
        assert_eq!(describe["result"]["operation"], "tools.describe");
        assert_eq!(describe["result"]["tool"]["readOnly"], true);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn json_rpc_validates_structured_data_with_schema_diagnostics() {
        let root = fixture_root("tools-schema-rpc");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("entry.json"), r#"{"name":4}"#).unwrap();
        fs::write(
            root.join("schema.json"),
            r#"{"type":"object","properties":{"name":{"type":"string"}}}"#,
        )
        .unwrap();

        let response = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"1","method":"tools.schema.validate","params":{"path":"entry.json","schema":"schema.json"}}"#,
        );
        assert_eq!(response["result"]["operation"], "tools.schema.validate");
        assert_eq!(response["result"]["status"], "failed");
        assert_eq!(
            response["result"]["diagnostics"][0]["instancePath"],
            "/name"
        );
        assert_eq!(response["result"]["diagnostics"][0]["keyword"], "type");

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn json_rpc_rejects_task_specific_legacy_methods() {
        let root = fixture_root("legacy-task-methods-rpc");
        fs::create_dir_all(&root).unwrap();

        for (id, method, params) in [
            ("1", "tasks.list", "{}"),
            ("2", "tasks.inspect", r#"{"pathOrId":"ship-cli"}"#),
            ("3", "board.show", "{}"),
        ] {
            let request =
                format!(r#"{{"jsonrpc":"2.0","id":"{id}","method":"{method}","params":{params}}}"#);
            let response = handle_json_rpc(&root, request.as_bytes());
            assert_eq!(response["error"]["code"], -32601);
            assert_eq!(response["error"]["message"], "Method not found.");
            assert_eq!(response["id"], id);
        }

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn json_rpc_file_render_invalid_format_reports_neutral_input_diagnostic() {
        let root = fixture_root("file-render-invalid-format");
        fs::create_dir_all(&root).unwrap();
        copy_starter_workspace(&root);

        let response = handle_json_rpc(
            &root,
            br#"{"jsonrpc":"2.0","id":"1","method":"file.render","params":{"path":"notes/missing.md","format":"pdf"}}"#,
        );

        assert_eq!(response["result"]["operation"], "file.render");
        assert_eq!(
            response["result"]["diagnostics"][0]["code"],
            "operation.inputInvalid"
        );
        assert_eq!(
            response["result"]["diagnostics"][0]["message"],
            "Operation input is invalid."
        );
        assert_ne!(
            response["result"]["diagnostics"][0]["code"],
            "create.inputInvalid"
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn operation_names_are_json_facing_method_names() {
        assert_eq!(
            serde_json::to_value(super::Operation::Check).unwrap(),
            "check"
        );
        assert_eq!(
            serde_json::to_value(super::Operation::ConfigInspect).unwrap(),
            "config.inspect"
        );
        assert_eq!(
            serde_json::to_value(super::Operation::ConfigSummary).unwrap(),
            "config.summary"
        );
        assert_eq!(
            serde_json::to_value(super::Operation::FilesList).unwrap(),
            "files.list"
        );
        assert_eq!(
            serde_json::to_value(super::Operation::WorkspaceDashboard).unwrap(),
            "workspace.dashboard"
        );
        assert_eq!(
            serde_json::to_value(super::Operation::WorkspaceExplain).unwrap(),
            "workspace.explain"
        );
        assert_eq!(
            serde_json::to_value(super::Operation::Inspect).unwrap(),
            "inspect"
        );
        assert_eq!(
            serde_json::to_value(super::Operation::List).unwrap(),
            "list"
        );
        assert_eq!(
            serde_json::to_value(super::Operation::Create).unwrap(),
            "create"
        );
        assert_eq!(
            serde_json::to_value(super::Operation::CreatePreview).unwrap(),
            "create.preview"
        );
        assert_eq!(
            serde_json::to_value(super::Operation::ViewRender).unwrap(),
            "view.render"
        );
        assert_eq!(
            serde_json::to_value(super::Operation::FileRender).unwrap(),
            "file.render"
        );
        assert_eq!(
            serde_json::to_value(super::Operation::FileReferences).unwrap(),
            "file.references"
        );
        assert_eq!(
            serde_json::to_value(super::Operation::ReferenceResolve).unwrap(),
            "reference.resolve"
        );
        assert_eq!(
            serde_json::to_value(super::Operation::WorkspaceHealth).unwrap(),
            "workspace.health"
        );
        assert_eq!(
            serde_json::to_value(super::Operation::ToolsList).unwrap(),
            "tools.list"
        );
        assert_eq!(
            serde_json::to_value(super::Operation::ToolsDescribe).unwrap(),
            "tools.describe"
        );
        assert_eq!(
            serde_json::to_value(super::Operation::ToolsSchemaValidate).unwrap(),
            "tools.schema.validate"
        );
    }

    fn fixture_root(name: &str) -> std::path::PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("forma-rpc-{name}-{unique}"))
    }

    fn handle_json_rpc(root: &std::path::Path, body: &[u8]) -> serde_json::Value {
        Dispatcher::new(root).handle_json_rpc(body)
    }
}
