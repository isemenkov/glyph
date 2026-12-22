//! The JSON-RPC envelope and the LSP 3.17 messages Glyph sends or reads,
//! in the specification's field names. Reading is lenient: unknown fields
//! are ignored and unknown enum numbers are kept.

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_json::value::RawValue;

pub const METHOD_NOT_FOUND: i64 = -32601;
/// The server dropped a request because the client cancelled it.
pub const REQUEST_CANCELLED: i64 = -32800;
/// The server dropped a request because the document changed under it.
pub const CONTENT_MODIFIED: i64 = -32801;
/// The server gave a request up itself.
pub const SERVER_CANCELLED: i64 = -32802;

/// A request id or a progress token: a number or a string.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Id {
    Number(i64),
    String(String),
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(n) => write!(f, "{n}"),
            Self::String(s) => write!(f, "{s:?}"),
        }
    }
}

/// Any incoming message. The payloads stay undecoded until the method,
/// or the request an answer belongs to, says what they are.
#[derive(Debug, Deserialize)]
pub struct Message {
    #[serde(default)]
    pub id: Option<Id>,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub params: Option<Box<RawValue>>,
    #[serde(default)]
    pub result: Option<Box<RawValue>>,
    #[serde(default)]
    pub error: Option<ResponseError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResponseError {
    pub code: i64,
    pub message: String,
}

#[derive(Serialize)]
struct Outgoing<'a, P> {
    jsonrpc: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<&'a Id>,
    method: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    params: Option<&'a P>,
}

#[derive(Serialize)]
struct Answer<'a> {
    jsonrpc: &'static str,
    id: &'a Id,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<&'a Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<&'a ResponseError>,
}

/// The body of a request.
#[must_use]
pub fn request<P: Serialize>(id: &Id, method: &str, params: &P) -> Vec<u8> {
    encode(&Outgoing {
        jsonrpc: "2.0",
        id: Some(id),
        method,
        params: Some(params),
    })
}

/// The body of a notification; `None` leaves `params` out.
#[must_use]
pub fn notification<P: Serialize>(method: &str, params: Option<&P>) -> Vec<u8> {
    encode(&Outgoing {
        jsonrpc: "2.0",
        id: None,
        method,
        params,
    })
}

/// The body of an answer to a server's request.
#[must_use]
pub fn response(id: &Id, result: &Result<Value, ResponseError>) -> Vec<u8> {
    let (result, error) = match result {
        Ok(value) => (Some(value), None),
        Err(error) => (None, Some(error)),
    };
    encode(&Answer {
        jsonrpc: "2.0",
        id,
        result: result.or(error.is_none().then_some(&Value::Null)),
        error,
    })
}

fn encode<T: Serialize>(value: &T) -> Vec<u8> {
    serde_json::to_vec(value).unwrap_or_default()
}

/// A JSON string's body, escaped and without its quotes.
pub(crate) fn push_escaped(out: &mut Vec<u8>, text: &str) {
    let quoted = encode(&text);
    if let Some(inner) = quoted.get(1..quoted.len().saturating_sub(1)) {
        out.extend_from_slice(inner);
    }
}

pub(crate) fn push_string(out: &mut Vec<u8>, text: &str) {
    out.extend_from_slice(&encode(&text));
}

/// Zero-based line and column in the negotiated encoding's code units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Position {
    pub line: u32,
    pub character: u32,
}

impl Position {
    #[must_use]
    pub const fn new(line: u32, character: u32) -> Self {
        Self { line, character }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Range {
    pub start: Position,
    pub end: Position,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InitializeParams {
    pub process_id: Option<u32>,
    pub client_info: ClientInfo,
    pub root_uri: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub initialization_options: Option<Value>,
    pub capabilities: ClientCapabilities,
    pub workspace_folders: Option<Vec<WorkspaceFolder>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClientInfo {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorkspaceFolder {
    pub uri: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientCapabilities {
    pub general: GeneralClientCapabilities,
    pub text_document: TextDocumentClientCapabilities,
    pub workspace: WorkspaceClientCapabilities,
    pub window: WindowClientCapabilities,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowClientCapabilities {
    pub work_done_progress: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceClientCapabilities {
    pub apply_edit: bool,
    pub workspace_edit: WorkspaceEditCapabilities,
    pub execute_command: Empty,
    pub file_operations: FileOperationsCapabilities,
    pub symbol: WorkspaceSymbolCapabilities,
    pub semantic_tokens: SemanticTokensWorkspaceCapabilities,
    pub inlay_hint: InlayHintWorkspaceCapabilities,
    pub code_lens: CodeLensWorkspaceCapabilities,
}

/// The file operation messages the client sends, registered statically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)]
pub struct FileOperationsCapabilities {
    pub dynamic_registration: bool,
    pub did_create: bool,
    pub will_rename: bool,
    pub did_rename: bool,
    pub did_delete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceEditCapabilities {
    pub document_changes: bool,
    pub resource_operations: Vec<String>,
    pub failure_handling: String,
}

/// A capability offered with no options: `{}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Empty {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkCapabilities {
    pub link_support: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameCapabilities {
    pub prepare_support: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)]
pub struct CodeActionCapabilities {
    pub code_action_literal_support: CodeActionLiteralSupport,
    pub is_preferred_support: bool,
    pub disabled_support: bool,
    pub data_support: bool,
    pub resolve_support: ResolveSupport,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeActionLiteralSupport {
    pub code_action_kind: KindSet,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KindSet {
    pub value_set: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneralClientCapabilities {
    pub position_encodings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextDocumentClientCapabilities {
    pub synchronization: SynchronizationCapabilities,
    pub publish_diagnostics: PublishDiagnosticsCapabilities,
    pub hover: HoverCapabilities,
    pub completion: CompletionCapabilities,
    pub signature_help: SignatureHelpCapabilities,
    pub definition: LinkCapabilities,
    pub declaration: LinkCapabilities,
    pub type_definition: LinkCapabilities,
    pub implementation: LinkCapabilities,
    pub references: Empty,
    pub rename: RenameCapabilities,
    pub code_action: CodeActionCapabilities,
    pub formatting: Empty,
    pub range_formatting: Empty,
    pub document_symbol: DocumentSymbolCapabilities,
    pub color_provider: Empty,
    pub semantic_tokens: SemanticTokensCapabilities,
    pub inlay_hint: Empty,
    pub code_lens: Empty,
    pub call_hierarchy: Empty,
    pub type_hierarchy: Empty,
}

/// The token types of LSP 3.17, in the specification's order.
pub const SEMANTIC_TOKEN_TYPES: [&str; 23] = [
    "namespace",
    "type",
    "class",
    "enum",
    "interface",
    "struct",
    "typeParameter",
    "parameter",
    "variable",
    "property",
    "enumMember",
    "event",
    "function",
    "method",
    "macro",
    "keyword",
    "modifier",
    "comment",
    "string",
    "number",
    "regexp",
    "operator",
    "decorator",
];

/// The token modifiers of LSP 3.17, in the specification's order.
pub const SEMANTIC_TOKEN_MODIFIERS: [&str; 10] = [
    "declaration",
    "definition",
    "readonly",
    "static",
    "deprecated",
    "abstract",
    "async",
    "modification",
    "documentation",
    "defaultLibrary",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)]
pub struct SemanticTokensCapabilities {
    pub requests: SemanticTokensRequests,
    pub token_types: Vec<String>,
    pub token_modifiers: Vec<String>,
    pub formats: Vec<String>,
    pub overlapping_token_support: bool,
    pub multiline_token_support: bool,
    pub server_cancel_support: bool,
    pub augments_syntax_tokens: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticTokensRequests {
    pub range: bool,
    pub full: SemanticTokensFull,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticTokensFull {
    pub delta: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticTokensWorkspaceCapabilities {
    pub refresh_support: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InlayHintWorkspaceCapabilities {
    pub refresh_support: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeLensWorkspaceCapabilities {
    pub refresh_support: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HoverCapabilities {
    pub content_format: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletionCapabilities {
    pub completion_item: CompletionItemCapabilities,
    pub context_support: bool,
    pub completion_list: CompletionListCapabilities,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)]
pub struct CompletionItemCapabilities {
    pub snippet_support: bool,
    pub documentation_format: Vec<String>,
    pub deprecated_support: bool,
    pub preselect_support: bool,
    pub tag_support: ValueSet,
    pub insert_replace_support: bool,
    pub label_details_support: bool,
    pub resolve_support: ResolveSupport,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ValueSet {
    pub value_set: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveSupport {
    pub properties: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletionListCapabilities {
    pub item_defaults: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignatureHelpCapabilities {
    pub signature_information: SignatureInformationCapabilities,
    pub context_support: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignatureInformationCapabilities {
    pub documentation_format: Vec<String>,
    pub parameter_information: ParameterInformationCapabilities,
    pub active_parameter_support: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParameterInformationCapabilities {
    pub label_offset_support: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SynchronizationCapabilities {
    pub did_save: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishDiagnosticsCapabilities {
    pub version_support: bool,
    pub code_description_support: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TextDocumentIdentifier {
    pub uri: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VersionedTextDocumentIdentifier {
    pub uri: String,
    pub version: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DidChangeTextDocumentParams {
    pub text_document: VersionedTextDocumentIdentifier,
    pub content_changes: Vec<TextDocumentContentChangeEvent>,
}

/// Without `range` the text replaces the whole document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TextDocumentContentChangeEvent {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<Range>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DidSaveTextDocumentParams {
    pub text_document: TextDocumentIdentifier,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DidCloseTextDocumentParams {
    pub text_document: TextDocumentIdentifier,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InitializeResult {
    pub capabilities: ServerCapabilities,
    #[serde(default)]
    pub server_info: Option<ServerInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerCapabilities {
    #[serde(default)]
    pub position_encoding: Option<String>,
    #[serde(default)]
    pub text_document_sync: Option<TextDocumentSync>,
    /// `true`, `false` or `HoverOptions`.
    #[serde(default)]
    pub hover_provider: Option<Value>,
    #[serde(default)]
    pub completion_provider: Option<CompletionOptions>,
    #[serde(default)]
    pub signature_help_provider: Option<SignatureHelpOptions>,
    /// The providers below are `true`, `false` or their options.
    #[serde(default)]
    pub definition_provider: Option<Value>,
    #[serde(default)]
    pub declaration_provider: Option<Value>,
    #[serde(default)]
    pub type_definition_provider: Option<Value>,
    #[serde(default)]
    pub implementation_provider: Option<Value>,
    #[serde(default)]
    pub references_provider: Option<Value>,
    #[serde(default)]
    pub rename_provider: Option<Value>,
    #[serde(default)]
    pub code_action_provider: Option<Value>,
    #[serde(default)]
    pub document_formatting_provider: Option<Value>,
    #[serde(default)]
    pub document_range_formatting_provider: Option<Value>,
    #[serde(default)]
    pub document_symbol_provider: Option<Value>,
    #[serde(default)]
    pub workspace_symbol_provider: Option<Value>,
    #[serde(default)]
    pub color_provider: Option<Value>,
    /// `SemanticTokensOptions`, read by `SemanticTokensOptions::of`.
    #[serde(default)]
    pub semantic_tokens_provider: Option<Value>,
    #[serde(default)]
    pub inlay_hint_provider: Option<Value>,
    #[serde(default)]
    pub code_lens_provider: Option<Value>,
    #[serde(default)]
    pub call_hierarchy_provider: Option<Value>,
    #[serde(default)]
    pub type_hierarchy_provider: Option<Value>,
    #[serde(default)]
    pub execute_command_provider: Option<ExecuteCommandOptions>,
    #[serde(default)]
    pub workspace: Option<WorkspaceServerCapabilities>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceServerCapabilities {
    #[serde(default)]
    pub file_operations: Option<FileOperationsOptions>,
}

/// The file operations a server wants to hear of, each with its filters.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileOperationsOptions {
    #[serde(default)]
    pub did_create: Option<FileOperationRegistrationOptions>,
    #[serde(default)]
    pub will_rename: Option<FileOperationRegistrationOptions>,
    #[serde(default)]
    pub did_rename: Option<FileOperationRegistrationOptions>,
    #[serde(default)]
    pub did_delete: Option<FileOperationRegistrationOptions>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct FileOperationRegistrationOptions {
    #[serde(default)]
    pub filters: Vec<FileOperationFilter>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct FileOperationFilter {
    #[serde(default)]
    pub scheme: Option<String>,
    pub pattern: FileOperationPattern,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct FileOperationPattern {
    pub glob: String,
    /// `file` or `folder`; both without it.
    #[serde(default)]
    pub matches: Option<String>,
    #[serde(default)]
    pub options: Option<FileOperationPatternOptions>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileOperationPatternOptions {
    #[serde(default)]
    pub ignore_case: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRename {
    pub old_uri: String,
    pub new_uri: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenameFilesParams {
    pub files: Vec<FileRename>,
}

/// One created or deleted file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileUri {
    pub uri: String,
}

/// The params of `didCreateFiles` and `didDeleteFiles`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FilesParams {
    pub files: Vec<FileUri>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct ExecuteCommandOptions {
    #[serde(default)]
    pub commands: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletionOptions {
    #[serde(default)]
    pub trigger_characters: Option<Vec<String>>,
    #[serde(default)]
    pub resolve_provider: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignatureHelpOptions {
    #[serde(default)]
    pub trigger_characters: Option<Vec<String>>,
    #[serde(default)]
    pub retrigger_characters: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ServerInfo {
    pub name: String,
    #[serde(default)]
    pub version: Option<String>,
}

/// A `TextDocumentSyncKind` alone, or the options.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum TextDocumentSync {
    Kind(SyncKind),
    Options(TextDocumentSyncOptions),
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextDocumentSyncOptions {
    #[serde(default)]
    pub open_close: Option<bool>,
    #[serde(default)]
    pub change: Option<SyncKind>,
    #[serde(default)]
    pub save: Option<SaveOption>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum SaveOption {
    Bool(bool),
    Options(SaveOptions),
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveOptions {
    #[serde(default)]
    pub include_text: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(from = "i64")]
pub enum SyncKind {
    None,
    Full,
    Incremental,
    Other(i64),
}

impl From<i64> for SyncKind {
    fn from(n: i64) -> Self {
        match n {
            0 => Self::None,
            1 => Self::Full,
            2 => Self::Incremental,
            n => Self::Other(n),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PublishDiagnosticsParams {
    pub uri: String,
    #[serde(default)]
    pub version: Option<i32>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Diagnostic {
    pub range: Range,
    #[serde(default)]
    pub severity: Option<Severity>,
    #[serde(default)]
    pub code: Option<Code>,
    /// `codeDescription.href`; `None` when missing or malformed.
    #[serde(default, rename = "codeDescription", deserialize_with = "href")]
    pub href: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    pub message: String,
}

fn href<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(value.get("href").and_then(Value::as_str).map(str::to_owned))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(from = "i64")]
pub enum Severity {
    Error,
    Warning,
    Information,
    Hint,
    Other(i64),
}

impl From<i64> for Severity {
    fn from(n: i64) -> Self {
        match n {
            1 => Self::Error,
            2 => Self::Warning,
            3 => Self::Information,
            4 => Self::Hint,
            n => Self::Other(n),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(untagged)]
pub enum Code {
    Number(i64),
    String(String),
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(n) => write!(f, "{n}"),
            Self::String(s) => f.write_str(s),
        }
    }
}

/// `publishDiagnostics` with each diagnostic also kept as the server
/// wrote it, for sending back in a code action request.
#[derive(Debug, Deserialize)]
pub struct RawPublishDiagnostics {
    pub uri: String,
    #[serde(default)]
    pub version: Option<i32>,
    pub diagnostics: Vec<Box<RawValue>>,
}

/// `window/workDoneProgress/create`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WorkDoneProgressCreateParams {
    pub token: Id,
}

/// `$/progress`; what `value` is, its token says.
#[derive(Debug, Deserialize)]
pub struct ProgressParams {
    pub token: Id,
    pub value: Box<RawValue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WorkDoneProgress {
    Begin {
        title: String,
        #[serde(default)]
        message: Option<String>,
        #[serde(default, deserialize_with = "percentage")]
        percentage: Option<u8>,
    },
    /// Without a message the earlier one stays.
    Report {
        #[serde(default)]
        message: Option<String>,
        #[serde(default, deserialize_with = "percentage")]
        percentage: Option<u8>,
    },
    End,
}

/// A percentage clamped to 0 to 100, fractions cut.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn percentage<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<u8>, D::Error> {
    let given = Option::<f64>::deserialize(deserializer)?;
    Ok(given.map(|given| given.clamp(0.0, 100.0) as u8))
}

/// `window/logMessage` and `window/showMessage`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct MessageParams {
    #[serde(rename = "type")]
    pub kind: MessageType,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(from = "i64")]
pub enum MessageType {
    Error,
    Warning,
    Info,
    Log,
    Debug,
    Other(i64),
}

impl From<i64> for MessageType {
    fn from(n: i64) -> Self {
        match n {
            1 => Self::Error,
            2 => Self::Warning,
            3 => Self::Info,
            4 => Self::Log,
            5 => Self::Debug,
            n => Self::Other(n),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ConfigurationParams {
    pub items: Vec<Value>,
}

/// A JSON value kept as the server wrote it, written back unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawJson(pub String);

impl<'de> Deserialize<'de> for RawJson {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = Box::<RawValue>::deserialize(deserializer)?;
        Ok(Self(raw.get().to_owned()))
    }
}

impl Serialize for RawJson {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let raw = RawValue::from_string(self.0.clone()).map_err(serde::ser::Error::custom)?;
        raw.serialize(serializer)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextDocumentPositionParams {
    pub text_document: TextDocumentIdentifier,
    pub position: Position,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletionParams {
    pub text_document: TextDocumentIdentifier,
    pub position: Position,
    pub context: CompletionContext,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletionContext {
    /// 1 invoked, 2 trigger character, 3 re-asked for an incomplete list.
    pub trigger_kind: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trigger_character: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignatureHelpParams {
    pub text_document: TextDocumentIdentifier,
    pub position: Position,
    pub context: SignatureHelpContext,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignatureHelpContext {
    /// 1 invoked, 2 trigger character, 3 content change.
    pub trigger_kind: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trigger_character: Option<String>,
    pub is_retrigger: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_signature_help: Option<SignatureHelp>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CancelParams {
    pub id: i64,
}

/// `MarkupContent`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkupContent {
    /// `markdown` or `plaintext`.
    pub kind: String,
    pub value: String,
}

/// The deprecated `MarkedString`: markdown, or code in a language.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum MarkedString {
    Markdown(String),
    Code { language: String, value: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum HoverContents {
    Markup(MarkupContent),
    Marked(MarkedString),
    Many(Vec<MarkedString>),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct HoverResult {
    pub contents: HoverContents,
}

/// A string, read as plain text, or `MarkupContent`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Documentation {
    Plain(String),
    Markup(MarkupContent),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextEdit {
    pub range: Range,
    pub new_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InsertReplaceEdit {
    pub new_text: String,
    pub insert: Range,
    pub replace: Range,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CompletionTextEdit {
    Edit(TextEdit),
    InsertReplace(InsertReplaceEdit),
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CompletionItemLabelDetails {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Unknown fields are dropped; what `completionItem/resolve` needs back
/// is kept, `data` as the server wrote it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletionItem {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_details: Option<CompletionItemLabelDetails>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<i64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub documentation: Option<Documentation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deprecated: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preselect: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insert_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insert_text_format: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_edit: Option<CompletionTextEdit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_edit_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub additional_text_edits: Option<Vec<TextEdit>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<RawJson>,
}

/// `editRange` of `itemDefaults`: one range, or insert and replace.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum EditRange {
    Range(Range),
    InsertReplace { insert: Range, replace: Range },
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletionItemDefaults {
    #[serde(default)]
    pub edit_range: Option<EditRange>,
    #[serde(default)]
    pub insert_text_format: Option<i64>,
    #[serde(default)]
    pub data: Option<RawJson>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletionList {
    #[serde(default)]
    pub is_incomplete: bool,
    #[serde(default)]
    pub item_defaults: Option<CompletionItemDefaults>,
    pub items: Vec<CompletionItem>,
}

/// Not an untagged enum: those buffer the value, and `RawJson` cannot be
/// read back from the buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompletionResponse {
    Items(Vec<CompletionItem>),
    List(CompletionList),
}

impl CompletionResponse {
    /// An array or a `CompletionList`; `None` for `null`.
    ///
    /// # Errors
    ///
    /// Anything else, or an item that does not decode.
    pub fn decode(raw: &str) -> Result<Option<Self>, serde_json::Error> {
        match raw.trim_start().as_bytes().first() {
            Some(b'[') => serde_json::from_str(raw).map(|items| Some(Self::Items(items))),
            Some(b'{') => serde_json::from_str(raw).map(|list| Some(Self::List(list))),
            _ => serde_json::from_str::<()>(raw).map(|()| None),
        }
    }
}

/// A string found in the signature's label, or a `[start, end)` pair of
/// code units of the negotiated encoding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ParameterLabel {
    Text(String),
    Offsets([u32; 2]),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParameterInformation {
    pub label: ParameterLabel,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub documentation: Option<Documentation>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignatureInformation {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub documentation: Option<Documentation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameters: Option<Vec<ParameterInformation>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_parameter: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignatureHelp {
    pub signatures: Vec<SignatureInformation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_signature: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_parameter: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Location {
    pub uri: String,
    pub range: Range,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocationLink {
    pub target_uri: String,
    pub target_range: Range,
    pub target_selection_range: Range,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum LocationOrLink {
    Link(LocationLink),
    Location(Location),
}

/// The answer to the go-to requests.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum GotoResponse {
    One(Location),
    Many(Vec<LocationOrLink>),
}

impl GotoResponse {
    /// Every location, a link as its target's selection range, equal
    /// ones once, in the server's order.
    #[must_use]
    pub fn locations(self) -> Vec<Location> {
        let all = match self {
            Self::One(location) => vec![location],
            Self::Many(items) => items
                .into_iter()
                .map(|item| match item {
                    LocationOrLink::Location(location) => location,
                    LocationOrLink::Link(link) => Location {
                        uri: link.target_uri,
                        range: link.target_selection_range,
                    },
                })
                .collect(),
        };
        let mut seen = std::collections::HashSet::new();
        all.into_iter()
            .filter(|location| seen.insert(location.clone()))
            .collect()
    }
}

/// `SymbolTag.Deprecated`.
pub const DEPRECATED_TAG: u32 = 1;

/// A symbol of `textDocument/documentSymbol`, nested: as the server
/// gave it, or built from a flat list by range containment.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentSymbol {
    pub name: String,
    #[serde(default)]
    pub detail: Option<String>,
    /// A `SymbolKind`, 1 to 26 known.
    pub kind: u32,
    #[serde(default)]
    pub tags: Option<Vec<u32>>,
    #[serde(default)]
    pub deprecated: Option<bool>,
    pub range: Range,
    pub selection_range: Range,
    #[serde(default)]
    pub children: Option<Vec<DocumentSymbol>>,
}

impl DocumentSymbol {
    /// Tagged deprecated, or flagged so the older way.
    #[must_use]
    pub fn is_deprecated(&self) -> bool {
        deprecated(self.tags.as_deref(), self.deprecated)
    }
}

fn deprecated(tags: Option<&[u32]>, flag: Option<bool>) -> bool {
    flag == Some(true) || tags.is_some_and(|tags| tags.contains(&DEPRECATED_TAG))
}

/// `SymbolInformation`: a flat symbol with its whole range and the name
/// of the symbol it is in.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SymbolInformation {
    pub name: String,
    pub kind: u32,
    #[serde(default)]
    pub tags: Option<Vec<u32>>,
    #[serde(default)]
    pub deprecated: Option<bool>,
    pub location: Location,
    #[serde(default)]
    pub container_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentColorParams {
    pub text_document: TextDocumentIdentifier,
}

/// A color of `textDocument/documentColor`, its channels made 8-bit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ColorInformation {
    pub range: Range,
    /// Red, green, blue and alpha.
    pub color: [u8; 4],
}

#[derive(Debug, Deserialize)]
struct RawColorInformation {
    range: Range,
    color: RawColor,
}

/// Channels from 0 to 1.
#[derive(Debug, Deserialize)]
struct RawColor {
    red: f64,
    green: f64,
    blue: f64,
    alpha: f64,
}

/// `value` from 0 to 1 as 0 to 255; out of range values are clamped.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn channel(value: f64) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The answer to `textDocument/documentColor`; empty for null.
///
/// # Errors
///
/// An answer that is not a list of colors.
pub fn decode_colors(raw: &str) -> Result<Vec<ColorInformation>, serde_json::Error> {
    let items: Option<Vec<RawColorInformation>> = serde_json::from_str(raw)?;
    Ok(items
        .unwrap_or_default()
        .into_iter()
        .map(|item| ColorInformation {
            range: item.range,
            color: [
                item.color.red,
                item.color.green,
                item.color.blue,
                item.color.alpha,
            ]
            .map(channel),
        })
        .collect())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticTokensParams {
    pub text_document: TextDocumentIdentifier,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticTokensDeltaParams {
    pub text_document: TextDocumentIdentifier,
    pub previous_result_id: String,
}

/// The names a server's token type and modifier numbers stand for.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticTokensLegend {
    #[serde(default)]
    pub token_types: Vec<String>,
    #[serde(default)]
    pub token_modifiers: Vec<String>,
}

/// The parts of `SemanticTokensOptions` in use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticTokensOptions {
    pub legend: SemanticTokensLegend,
    /// Whether `textDocument/semanticTokens/full/delta` is answered.
    pub delta: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSemanticTokensOptions {
    legend: SemanticTokensLegend,
    #[serde(default)]
    full: Option<Value>,
}

impl SemanticTokensOptions {
    /// The options of a `semanticTokensProvider`; `None` when it has no
    /// legend or no `full` requests (range-only servers are not asked).
    #[must_use]
    pub fn of(provider: Option<&Value>) -> Option<Self> {
        let raw = RawSemanticTokensOptions::deserialize(provider?).ok()?;
        let delta = match raw.full? {
            Value::Bool(true) => false,
            Value::Object(full) => full.get("delta").and_then(Value::as_bool) == Some(true),
            _ => return None,
        };
        Some(Self {
            legend: raw.legend,
            delta,
        })
    }
}

/// One edit of a semantic tokens delta: `delete_count` numbers at
/// `start` of the last data replaced by `data`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticTokensEdit {
    pub start: usize,
    pub delete_count: usize,
    #[serde(default)]
    pub data: Vec<u32>,
}

/// The answer to `textDocument/semanticTokens/full` or `full/delta`; a
/// delta request may be answered in full.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemanticTokensAnswer {
    Full {
        result_id: Option<String>,
        data: Vec<u32>,
    },
    Delta {
        result_id: Option<String>,
        edits: Vec<SemanticTokensEdit>,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSemanticTokens {
    #[serde(default)]
    result_id: Option<String>,
    #[serde(default)]
    data: Option<Vec<u32>>,
    #[serde(default)]
    edits: Option<Vec<SemanticTokensEdit>>,
}

/// A semantic tokens answer, told apart by `data` or `edits`; null is
/// no tokens.
///
/// # Errors
///
/// An answer that is neither tokens nor a delta.
pub fn decode_semantic_tokens(raw: &str) -> Result<SemanticTokensAnswer, serde_json::Error> {
    let answer: Option<RawSemanticTokens> = serde_json::from_str(raw)?;
    let Some(answer) = answer else {
        return Ok(SemanticTokensAnswer::Full {
            result_id: None,
            data: Vec::new(),
        });
    };
    match (answer.data, answer.edits) {
        (Some(data), _) => Ok(SemanticTokensAnswer::Full {
            result_id: answer.result_id,
            data,
        }),
        (None, Some(edits)) => Ok(SemanticTokensAnswer::Delta {
            result_id: answer.result_id,
            edits,
        }),
        (None, None) => Err(serde::de::Error::custom("neither data nor edits")),
    }
}

/// `edits` applied to `data`, each counted in the data before any of
/// them; `None` when one reaches past its end or they overlap.
#[must_use]
pub fn apply_semantic_edits(data: &[u32], edits: &[SemanticTokensEdit]) -> Option<Vec<u32>> {
    let mut sorted: Vec<&SemanticTokensEdit> = edits.iter().collect();
    sorted.sort_by_key(|edit| edit.start);
    let mut out = Vec::with_capacity(data.len());
    let mut at = 0;
    for edit in sorted {
        if edit.start < at {
            return None;
        }
        let end = edit.start.checked_add(edit.delete_count)?;
        out.extend_from_slice(data.get(at..edit.start)?);
        if end > data.len() {
            return None;
        }
        out.extend_from_slice(&edit.data);
        at = end;
    }
    out.extend_from_slice(&data[at..]);
    Some(out)
}

/// A semantic token with its line and start made absolute.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SemanticToken {
    pub line: u32,
    pub start: u32,
    pub length: u32,
    /// An index into the legend's token types.
    pub kind: u32,
    /// Bit `n` set for the legend's modifier `n`.
    pub modifiers: u32,
}

/// The tokens of relative `data`, five numbers each; a trailing part
/// of a token is left out.
#[must_use]
pub fn semantic_tokens(data: &[u32]) -> Vec<SemanticToken> {
    let (chunks, _) = data.as_chunks::<5>();
    let mut tokens = Vec::with_capacity(chunks.len());
    let (mut line, mut start) = (0u32, 0u32);
    for &[delta_line, delta_start, length, kind, modifiers] in chunks {
        if delta_line > 0 {
            line = line.saturating_add(delta_line);
            start = delta_start;
        } else {
            start = start.saturating_add(delta_start);
        }
        tokens.push(SemanticToken {
            line,
            start,
            length,
            kind,
            modifiers,
        });
    }
    tokens
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InlayHintParams {
    pub text_document: TextDocumentIdentifier,
    pub range: Range,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InlayHintKind {
    Type,
    Parameter,
}

/// A hint of `textDocument/inlayHint`, its label's parts joined.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlayHint {
    pub position: Position,
    pub label: String,
    /// `None` when the server gives none or one not in LSP 3.17.
    pub kind: Option<InlayHintKind>,
    /// The hint's tooltip, then its label parts'.
    pub tooltips: Vec<Documentation>,
    pub padding_left: bool,
    pub padding_right: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawInlayHint {
    position: Position,
    label: RawInlayHintLabel,
    #[serde(default)]
    kind: Option<u32>,
    #[serde(default)]
    tooltip: Option<Documentation>,
    #[serde(default)]
    padding_left: Option<bool>,
    #[serde(default)]
    padding_right: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RawInlayHintLabel {
    Text(String),
    Parts(Vec<RawInlayHintLabelPart>),
}

#[derive(Debug, Deserialize)]
struct RawInlayHintLabelPart {
    value: String,
    #[serde(default)]
    tooltip: Option<Documentation>,
}

impl From<RawInlayHint> for InlayHint {
    fn from(raw: RawInlayHint) -> Self {
        let mut tooltips: Vec<Documentation> = raw.tooltip.into_iter().collect();
        let label = match raw.label {
            RawInlayHintLabel::Text(text) => text,
            RawInlayHintLabel::Parts(parts) => {
                let mut label = String::new();
                for part in parts {
                    label.push_str(&part.value);
                    tooltips.extend(part.tooltip);
                }
                label
            }
        };
        Self {
            position: raw.position,
            label,
            kind: match raw.kind {
                Some(1) => Some(InlayHintKind::Type),
                Some(2) => Some(InlayHintKind::Parameter),
                _ => None,
            },
            tooltips,
            padding_left: raw.padding_left == Some(true),
            padding_right: raw.padding_right == Some(true),
        }
    }
}

/// The answer to `textDocument/inlayHint`; empty for null.
///
/// # Errors
///
/// An answer that is not a list of hints.
pub fn decode_inlay_hints(raw: &str) -> Result<Vec<InlayHint>, serde_json::Error> {
    let hints: Option<Vec<RawInlayHint>> = serde_json::from_str(raw)?;
    Ok(hints
        .unwrap_or_default()
        .into_iter()
        .map(InlayHint::from)
        .collect())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeLensParams {
    pub text_document: TextDocumentIdentifier,
}

/// A lens of `textDocument/codeLens`; one without a command is resolved
/// before it shows.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CodeLens {
    pub range: Range,
    #[serde(default)]
    pub command: Option<Command>,
}

/// A lens and the JSON the server wrote, sent back unchanged to resolve
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeLensItem {
    pub lens: CodeLens,
    pub raw: RawJson,
}

/// The answer to `textDocument/codeLens`; empty for null.
///
/// # Errors
///
/// An answer that is not a list of lenses.
pub fn decode_code_lenses(raw: &str) -> Result<Vec<CodeLensItem>, serde_json::Error> {
    let items: Option<Vec<Box<RawValue>>> = serde_json::from_str(raw)?;
    items
        .unwrap_or_default()
        .iter()
        .map(|item| {
            Ok(CodeLensItem {
                lens: serde_json::from_str(item.get())?,
                raw: RawJson(item.get().to_owned()),
            })
        })
        .collect()
}

/// The item a level of a hierarchy is asked for, as the server wrote it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HierarchyParams {
    pub item: RawJson,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawHierarchyItem {
    name: String,
    kind: u32,
    #[serde(default)]
    tags: Option<Vec<u32>>,
    #[serde(default)]
    detail: Option<String>,
    uri: String,
    selection_range: Range,
}

/// `CallHierarchyIncomingCall` or `CallHierarchyOutgoingCall`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawHierarchyCall {
    #[serde(alias = "from", alias = "to")]
    item: RawJson,
    #[serde(default)]
    from_ranges: Vec<Range>,
}

/// A symbol of a call or type hierarchy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HierarchyItem {
    pub name: String,
    pub kind: u32,
    pub deprecated: bool,
    pub detail: Option<String>,
    pub uri: String,
    pub selection_range: Range,
    /// Where the calls are, in the caller's document; empty for an item
    /// that is no call.
    pub calls: Vec<Range>,
    /// As the server wrote it, to ask for its own calls or types.
    pub raw: RawJson,
}

impl HierarchyItem {
    fn decode(raw: RawJson, calls: Vec<Range>) -> Result<Self, serde_json::Error> {
        let item: RawHierarchyItem = serde_json::from_str(&raw.0)?;
        Ok(Self {
            name: item.name,
            kind: item.kind,
            deprecated: deprecated(item.tags.as_deref(), None),
            detail: item.detail,
            uri: item.uri,
            selection_range: item.selection_range,
            calls,
            raw,
        })
    }
}

/// The answer to `prepareCallHierarchy`, `prepareTypeHierarchy`,
/// `supertypes` or `subtypes`; empty for null.
///
/// # Errors
///
/// An answer that is not a list of items.
pub fn decode_hierarchy_items(raw: &str) -> Result<Vec<HierarchyItem>, serde_json::Error> {
    let items: Option<Vec<RawJson>> = serde_json::from_str(raw)?;
    items
        .unwrap_or_default()
        .into_iter()
        .map(|item| HierarchyItem::decode(item, Vec::new()))
        .collect()
}

/// The answer to `callHierarchy/incomingCalls` or `outgoingCalls`; empty
/// for null.
///
/// # Errors
///
/// An answer that is not a list of calls.
pub fn decode_hierarchy_calls(raw: &str) -> Result<Vec<HierarchyItem>, serde_json::Error> {
    let calls: Option<Vec<RawHierarchyCall>> = serde_json::from_str(raw)?;
    calls
        .unwrap_or_default()
        .into_iter()
        .map(|call| HierarchyItem::decode(call.item, call.from_ranges))
        .collect()
}

/// The answer to `textDocument/documentSymbol`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum DocumentSymbolResponse {
    Nested(Vec<DocumentSymbol>),
    Flat(Vec<SymbolInformation>),
}

/// Where a `WorkspaceSymbol` is: a range, or only its file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum WorkspaceSymbolLocation {
    Range(Location),
    File { uri: String },
}

/// `WorkspaceSymbol`, the 3.17 form of a workspace symbol.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawWorkspaceSymbol {
    pub name: String,
    pub kind: u32,
    #[serde(default)]
    pub tags: Option<Vec<u32>>,
    pub location: WorkspaceSymbolLocation,
    #[serde(default)]
    pub container_name: Option<String>,
}

/// The answer to `workspace/symbol`: `SymbolInformation[]` or
/// `WorkspaceSymbol[]`. A `SymbolInformation` fits both, so it is tried
/// first.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum WorkspaceSymbolResponse {
    Information(Vec<SymbolInformation>),
    Symbols(Vec<RawWorkspaceSymbol>),
}

/// A workspace symbol: its range is `None` when the server named only
/// its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceSymbol {
    pub name: String,
    pub kind: u32,
    pub deprecated: bool,
    pub uri: String,
    pub range: Option<Range>,
    pub container_name: Option<String>,
}

impl WorkspaceSymbolResponse {
    #[must_use]
    pub fn symbols(self) -> Vec<WorkspaceSymbol> {
        match self {
            Self::Information(items) => items
                .into_iter()
                .map(|item| WorkspaceSymbol {
                    deprecated: deprecated(item.tags.as_deref(), item.deprecated),
                    name: item.name,
                    kind: item.kind,
                    uri: item.location.uri,
                    range: Some(item.location.range),
                    container_name: item.container_name,
                })
                .collect(),
            Self::Symbols(items) => items
                .into_iter()
                .map(|item| {
                    let (uri, range) = match item.location {
                        WorkspaceSymbolLocation::Range(location) => {
                            (location.uri, Some(location.range))
                        }
                        WorkspaceSymbolLocation::File { uri } => (uri, None),
                    };
                    WorkspaceSymbol {
                        deprecated: deprecated(item.tags.as_deref(), None),
                        name: item.name,
                        kind: item.kind,
                        uri,
                        range,
                        container_name: item.container_name,
                    }
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentSymbolParams {
    pub text_document: TextDocumentIdentifier,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSymbolParams {
    pub query: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentSymbolCapabilities {
    pub hierarchical_document_symbol_support: bool,
    pub symbol_kind: SymbolKindSet,
    pub tag_support: ValueSet,
    pub label_support: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSymbolCapabilities {
    pub symbol_kind: SymbolKindSet,
    pub tag_support: ValueSet,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SymbolKindSet {
    pub value_set: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceParams {
    pub text_document: TextDocumentIdentifier,
    pub position: Position,
    pub context: ReferenceContext,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceContext {
    pub include_declaration: bool,
}

/// `PrepareRenameResult`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum PrepareRenameResponse {
    Placeholder {
        range: Range,
        placeholder: String,
    },
    Default {
        #[serde(rename = "defaultBehavior")]
        default_behavior: bool,
    },
    Range(Range),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameParams {
    pub text_document: TextDocumentIdentifier,
    pub position: Position,
    pub new_name: String,
}

/// `OptionalVersionedTextDocumentIdentifier`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct OptionalVersionedDocument {
    pub uri: String,
    #[serde(default)]
    pub version: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextDocumentEdit {
    pub text_document: OptionalVersionedDocument,
    /// `TextEdit`s; an `AnnotatedTextEdit` reads as its `TextEdit`.
    pub edits: Vec<TextEdit>,
}

/// A create, rename or delete file operation, by its `kind`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ResourceOperation {
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum DocumentChange {
    Edit(TextDocumentEdit),
    Operation(ResourceOperation),
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceEdit {
    #[serde(default)]
    pub changes: Option<std::collections::BTreeMap<String, Vec<TextEdit>>>,
    #[serde(default)]
    pub document_changes: Option<Vec<DocumentChange>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ApplyWorkspaceEditParams {
    #[serde(default)]
    pub label: Option<String>,
    pub edit: WorkspaceEdit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyWorkspaceEditResult {
    pub applied: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Command {
    pub title: String,
    pub command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arguments: Option<RawJson>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteCommandParams {
    pub command: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arguments: Option<RawJson>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Disabled {
    pub reason: String,
}

/// A `CodeAction`; a bare `Command` reads as one with only its title and
/// command.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeAction {
    pub title: String,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub is_preferred: Option<bool>,
    #[serde(default)]
    pub disabled: Option<Disabled>,
    #[serde(default)]
    pub edit: Option<WorkspaceEdit>,
    #[serde(default)]
    pub command: Option<Command>,
    #[serde(default)]
    pub data: Option<RawJson>,
}

#[derive(Debug, Deserialize)]
struct CommandProbe {
    #[serde(default)]
    command: Option<Value>,
}

/// One row of a code action answer: the action and, for a `CodeAction`,
/// the JSON the server wrote, sent back unchanged to resolve it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeActionItem {
    pub action: CodeAction,
    pub raw: Option<RawJson>,
}

/// A code action answer: `Command`s and `CodeAction`s in the server's
/// order; `null` reads as none. Decoded item by item, as `RawJson`
/// cannot be read from an untagged enum's buffer.
///
/// # Errors
///
/// Anything but an array or `null`, or an item that does not decode.
pub fn decode_code_actions(raw: &str) -> Result<Vec<CodeActionItem>, serde_json::Error> {
    let Some(items) = serde_json::from_str::<Option<Vec<Box<RawValue>>>>(raw)? else {
        return Ok(Vec::new());
    };
    items
        .iter()
        .map(|item| {
            let probe: CommandProbe = serde_json::from_str(item.get())?;
            if matches!(probe.command, Some(Value::String(_))) {
                let command: Command = serde_json::from_str(item.get())?;
                Ok(CodeActionItem {
                    action: CodeAction {
                        title: command.title.clone(),
                        command: Some(command),
                        ..CodeAction::default()
                    },
                    raw: None,
                })
            } else {
                Ok(CodeActionItem {
                    action: serde_json::from_str(item.get())?,
                    raw: Some(RawJson(item.get().to_owned())),
                })
            }
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeActionParams {
    pub text_document: TextDocumentIdentifier,
    pub range: Range,
    pub context: CodeActionContext,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeActionContext {
    pub diagnostics: Vec<RawJson>,
    /// 1 invoked.
    pub trigger_kind: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormattingOptions {
    pub tab_size: u32,
    pub insert_spaces: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentFormattingParams {
    pub text_document: TextDocumentIdentifier,
    pub options: FormattingOptions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentRangeFormattingParams {
    pub text_document: TextDocumentIdentifier,
    pub range: Range,
    pub options: FormattingOptions,
}

/// The code action kinds of LSP 3.17.
pub const CODE_ACTION_KINDS: [&str; 9] = [
    "",
    "quickfix",
    "refactor",
    "refactor.extract",
    "refactor.inline",
    "refactor.rewrite",
    "source",
    "source.organizeImports",
    "source.fixAll",
];

/// What `text_document_capabilities` serialises to, in the
/// specification's names.
#[cfg(test)]
pub(crate) fn text_document_json(snippets: bool) -> Value {
    serde_json::json!({
        "synchronization": {"didSave": true},
        "publishDiagnostics": {"versionSupport": true, "codeDescriptionSupport": true},
        "hover": {"contentFormat": ["markdown", "plaintext"]},
        "completion": {
            "completionItem": {
                "snippetSupport": snippets,
                "documentationFormat": ["markdown", "plaintext"],
                "deprecatedSupport": true,
                "preselectSupport": true,
                "tagSupport": {"valueSet": [1]},
                "insertReplaceSupport": true,
                "labelDetailsSupport": true,
                "resolveSupport": {"properties": ["documentation", "detail"]}
            },
            "contextSupport": true,
            "completionList": {"itemDefaults": ["editRange", "insertTextFormat", "data"]}
        },
        "signatureHelp": {
            "signatureInformation": {
                "documentationFormat": ["markdown", "plaintext"],
                "parameterInformation": {"labelOffsetSupport": true},
                "activeParameterSupport": true
            },
            "contextSupport": true
        },
        "definition": {"linkSupport": true},
        "declaration": {"linkSupport": true},
        "typeDefinition": {"linkSupport": true},
        "implementation": {"linkSupport": true},
        "references": {},
        "rename": {"prepareSupport": true},
        "codeAction": {
            "codeActionLiteralSupport": {"codeActionKind": {"valueSet": CODE_ACTION_KINDS}},
            "isPreferredSupport": true,
            "disabledSupport": true,
            "dataSupport": true,
            "resolveSupport": {"properties": ["edit"]}
        },
        "formatting": {},
        "rangeFormatting": {},
        "documentSymbol": {
            "hierarchicalDocumentSymbolSupport": true,
            "symbolKind": {"valueSet": (1..=26).collect::<Vec<i64>>()},
            "tagSupport": {"valueSet": [1]},
            "labelSupport": false
        },
        "colorProvider": {},
        "semanticTokens": {
            "requests": {"range": false, "full": {"delta": true}},
            "tokenTypes": SEMANTIC_TOKEN_TYPES,
            "tokenModifiers": SEMANTIC_TOKEN_MODIFIERS,
            "formats": ["relative"],
            "overlappingTokenSupport": false,
            "multilineTokenSupport": false,
            "serverCancelSupport": true,
            "augmentsSyntaxTokens": true
        },
        "inlayHint": {},
        "codeLens": {},
        "callHierarchy": {},
        "typeHierarchy": {}
    })
}

/// What `workspace_capabilities` serialises to.
#[cfg(test)]
pub(crate) fn workspace_json() -> Value {
    serde_json::json!({
        "applyEdit": true,
        "workspaceEdit": {
            "documentChanges": true,
            "resourceOperations": [],
            "failureHandling": "transactional"
        },
        "executeCommand": {},
        "fileOperations": {
            "dynamicRegistration": false,
            "didCreate": true,
            "willRename": true,
            "didRename": true,
            "didDelete": true
        },
        "symbol": {
            "symbolKind": {"valueSet": (1..=26).collect::<Vec<i64>>()},
            "tagSupport": {"valueSet": [1]}
        },
        "semanticTokens": {"refreshSupport": true},
        "inlayHint": {"refreshSupport": true},
        "codeLens": {"refreshSupport": true}
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn value(bytes: &[u8]) -> Value {
        serde_json::from_slice(bytes).unwrap_or_else(|err| panic!("{err}"))
    }

    fn decode<'a, T: Deserialize<'a>>(text: &'a str) -> T {
        serde_json::from_str(text).unwrap_or_else(|err| panic!("{err}: {text}"))
    }

    fn position(line: u32, character: u32) -> Position {
        Position::new(line, character)
    }

    #[test]
    fn envelopes_have_the_spec_shape() {
        let id = Id::Number(1);
        assert_eq!(
            value(&request(&id, "shutdown", &Value::Null)),
            json!({"jsonrpc": "2.0", "id": 1, "method": "shutdown", "params": null})
        );
        assert_eq!(
            value(&notification::<Value>("exit", None)),
            json!({"jsonrpc": "2.0", "method": "exit"})
        );
        assert_eq!(
            value(&notification("initialized", Some(&json!({})))),
            json!({"jsonrpc": "2.0", "method": "initialized", "params": {}})
        );
        assert_eq!(
            value(&response(&Id::String("a".to_owned()), &Ok(Value::Null))),
            json!({"jsonrpc": "2.0", "id": "a", "result": null})
        );
        let error = ResponseError {
            code: METHOD_NOT_FOUND,
            message: "x".to_owned(),
        };
        assert_eq!(
            value(&response(&Id::Number(3), &Err(error))),
            json!({"jsonrpc": "2.0", "id": 3, "error": {"code": -32601, "message": "x"}})
        );
        assert_eq!(Id::Number(4).to_string(), "4");
        assert_eq!(Id::String("b".to_owned()).to_string(), "\"b\"");
    }

    #[test]
    fn initialize_params_serialise_in_spec_names() {
        let params = InitializeParams {
            process_id: Some(7),
            client_info: ClientInfo {
                name: "glyph".to_owned(),
                version: Some("0.1".to_owned()),
            },
            root_uri: Some("file:///p".to_owned()),
            initialization_options: None,
            capabilities: ClientCapabilities {
                general: GeneralClientCapabilities {
                    position_encodings: vec!["utf-8".to_owned()],
                },
                text_document: crate::client::text_document_capabilities(false),
                workspace: crate::client::workspace_capabilities(),
                window: WindowClientCapabilities {
                    work_done_progress: true,
                },
            },
            workspace_folders: Some(vec![WorkspaceFolder {
                uri: "file:///p".to_owned(),
                name: "p".to_owned(),
            }]),
        };
        assert_eq!(
            serde_json::to_value(&params).ok(),
            Some(json!({
                "processId": 7,
                "clientInfo": {"name": "glyph", "version": "0.1"},
                "rootUri": "file:///p",
                "capabilities": {
                    "general": {"positionEncodings": ["utf-8"]},
                    "textDocument": text_document_json(false),
                    "workspace": workspace_json(),
                    "window": {"workDoneProgress": true}
                },
                "workspaceFolders": [{"uri": "file:///p", "name": "p"}]
            }))
        );
        let bare = InitializeParams {
            process_id: None,
            root_uri: None,
            initialization_options: Some(json!({"a": 1})),
            workspace_folders: None,
            ..params
        };
        let bare = serde_json::to_value(&bare).ok();
        assert_eq!(bare.as_ref().map(|v| v["processId"].is_null()), Some(true));
        assert_eq!(bare.as_ref().map(|v| v["rootUri"].is_null()), Some(true));
        assert_eq!(
            bare.as_ref().map(|v| v["initializationOptions"].clone()),
            Some(json!({"a": 1}))
        );
    }

    #[test]
    fn document_notifications_serialise_in_spec_names() {
        let change = DidChangeTextDocumentParams {
            text_document: VersionedTextDocumentIdentifier {
                uri: "file:///a".to_owned(),
                version: 2,
            },
            content_changes: vec![
                TextDocumentContentChangeEvent {
                    range: Some(Range {
                        start: position(0, 1),
                        end: position(0, 3),
                    }),
                    text: "x".to_owned(),
                },
                TextDocumentContentChangeEvent {
                    range: None,
                    text: "all".to_owned(),
                },
            ],
        };
        assert_eq!(
            serde_json::to_value(&change).ok(),
            Some(json!({
                "textDocument": {"uri": "file:///a", "version": 2},
                "contentChanges": [
                    {"range": {"start": {"line": 0, "character": 1}, "end": {"line": 0, "character": 3}}, "text": "x"},
                    {"text": "all"}
                ]
            }))
        );
        let id = TextDocumentIdentifier {
            uri: "file:///a".to_owned(),
        };
        assert_eq!(
            serde_json::to_value(DidSaveTextDocumentParams {
                text_document: id.clone()
            })
            .ok(),
            Some(json!({"textDocument": {"uri": "file:///a"}}))
        );
        assert_eq!(
            serde_json::to_value(DidCloseTextDocumentParams { text_document: id }).ok(),
            Some(json!({"textDocument": {"uri": "file:///a"}}))
        );
    }

    #[test]
    fn escaped_strings_keep_json_escapes() {
        let mut out = Vec::new();
        push_escaped(&mut out, "a\"b\\\n\u{1}é");
        assert_eq!(out, b"a\\\"b\\\\\\n\\u0001\xc3\xa9");
        let mut quoted = Vec::new();
        push_string(&mut quoted, "q");
        assert_eq!(quoted, b"\"q\"");
    }

    #[test]
    fn messages_decode_with_payloads_left_raw() {
        let message: Message = decode(
            r#"{"jsonrpc":"2.0","id":"x1","method":"workspace/configuration","params":{"items":[{},{}]},"extra":true}"#,
        );
        assert_eq!(message.id, Some(Id::String("x1".to_owned())));
        assert_eq!(message.method.as_deref(), Some("workspace/configuration"));
        let params: Option<ConfigurationParams> = message
            .params
            .as_ref()
            .and_then(|raw| serde_json::from_str(raw.get()).ok());
        assert_eq!(params.map(|p| p.items.len()), Some(2));
        let answer: Message = decode(r#"{"jsonrpc":"2.0","id":1,"result":null}"#);
        assert_eq!(answer.id, Some(Id::Number(1)));
        assert!(answer.result.is_none() && answer.error.is_none() && answer.method.is_none());
        let failed: Message = decode(
            r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error","data":[1]}}"#,
        );
        assert_eq!(failed.id, None);
        assert_eq!(
            failed.error,
            Some(ResponseError {
                code: -32700,
                message: "Parse error".to_owned()
            })
        );
    }

    #[test]
    fn initialize_results_decode_sync_as_number_or_options() {
        let result: InitializeResult = decode(
            r#"{"capabilities":{"positionEncoding":"utf-8","textDocumentSync":{"openClose":true,"change":2,"save":{}},"hoverProvider":true},"serverInfo":{"name":"rust-analyzer","version":"1.99.0"}}"#,
        );
        assert_eq!(
            result.capabilities.position_encoding.as_deref(),
            Some("utf-8")
        );
        assert_eq!(
            result.capabilities.text_document_sync,
            Some(TextDocumentSync::Options(TextDocumentSyncOptions {
                open_close: Some(true),
                change: Some(SyncKind::Incremental),
                save: Some(SaveOption::Options(SaveOptions::default())),
            }))
        );
        assert_eq!(
            result.server_info.map(|info| (info.name, info.version)),
            Some(("rust-analyzer".to_owned(), Some("1.99.0".to_owned())))
        );
        let number: InitializeResult = decode(r#"{"capabilities":{"textDocumentSync":1}}"#);
        assert_eq!(
            number.capabilities.text_document_sync,
            Some(TextDocumentSync::Kind(SyncKind::Full))
        );
        let save: InitializeResult =
            decode(r#"{"capabilities":{"textDocumentSync":{"save":true,"change":7}}}"#);
        assert_eq!(
            save.capabilities.text_document_sync,
            Some(TextDocumentSync::Options(TextDocumentSyncOptions {
                open_close: None,
                change: Some(SyncKind::Other(7)),
                save: Some(SaveOption::Bool(true)),
            }))
        );
        let empty: InitializeResult = decode(r#"{"capabilities":{}}"#);
        assert_eq!(empty.capabilities, ServerCapabilities::default());
        assert_eq!(SyncKind::from(0), SyncKind::None);
    }

    #[test]
    fn diagnostics_decode_from_rust_analyzer_output() {
        let params: PublishDiagnosticsParams = decode(
            r#"{"uri":"file:///w/src/main.rs","diagnostics":[{"range":{"start":{"line":1,"character":8},"end":{"line":1,"character":9}},"severity":1,"code":"E0308","codeDescription":{"href":"https://doc.rust-lang.org/error-index.html#E0308"},"source":"rustc","message":"mismatched types\nexpected `u32`, found `&str`","relatedInformation":[],"data":{"rendered":"x"}},{"range":{"start":{"line":0,"character":3},"end":{"line":0,"character":7}},"severity":2,"code":"dead_code","source":"rustc","message":"function `main` is never used","tags":[1]}],"version":4}"#,
        );
        assert_eq!(params.uri, "file:///w/src/main.rs");
        assert_eq!(params.version, Some(4));
        assert_eq!(
            params.diagnostics[0],
            Diagnostic {
                range: Range {
                    start: position(1, 8),
                    end: position(1, 9)
                },
                severity: Some(Severity::Error),
                code: Some(Code::String("E0308".to_owned())),
                href: Some("https://doc.rust-lang.org/error-index.html#E0308".to_owned()),
                source: Some("rustc".to_owned()),
                message: "mismatched types\nexpected `u32`, found `&str`".to_owned(),
            }
        );
        assert_eq!(params.diagnostics[1].severity, Some(Severity::Warning));
        let bare: PublishDiagnosticsParams = decode(
            r#"{"uri":"file:///a","diagnostics":[{"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":0}},"message":"m","code":42,"severity":9}]}"#,
        );
        assert_eq!(bare.version, None);
        let only = &bare.diagnostics[0];
        assert_eq!(only.severity, Some(Severity::Other(9)));
        assert_eq!(only.code, Some(Code::Number(42)));
        assert_eq!(only.href, None);
        assert_eq!(params.diagnostics[1].href, None);
        for malformed in [r#"{"href":7}"#, r#""https://x""#, "null", "{}"] {
            let item: Diagnostic = decode(&format!(
                r#"{{"range":{{"start":{{"line":0,"character":0}},"end":{{"line":0,"character":0}}}},"message":"m","codeDescription":{malformed}}}"#
            ));
            assert_eq!(item.href, None, "{malformed}");
        }
        assert_eq!(
            only.code.as_ref().map(ToString::to_string),
            Some("42".to_owned())
        );
        assert_eq!(Code::String("E1".to_owned()).to_string(), "E1".to_owned());
        assert!(
            serde_json::from_str::<PublishDiagnosticsParams>(r#"{"uri":"file:///a"}"#).is_err()
        );
        assert_eq!(
            [3, 4].map(Severity::from),
            [Severity::Information, Severity::Hint]
        );
    }

    #[test]
    fn messages_of_every_type_decode() {
        for (n, kind) in [
            (1, MessageType::Error),
            (2, MessageType::Warning),
            (3, MessageType::Info),
            (4, MessageType::Log),
            (5, MessageType::Debug),
            (6, MessageType::Other(6)),
        ] {
            let params: MessageParams = decode(&format!(r#"{{"type":{n},"message":"m"}}"#));
            assert_eq!(params.kind, kind);
            assert_eq!(params.message, "m");
        }
    }

    #[test]
    fn inlay_hints_join_their_label_parts_and_collect_tooltips() {
        let raw = r#"[
            {"position":{"line":1,"character":9},"label":": u32","kind":1},
            {"position":{"line":2,"character":4},"kind":2,"paddingRight":true,"tooltip":"all",
             "label":[{"value":"count"},{"value":":","tooltip":{"kind":"markdown","value":"**c**"}}]},
            {"position":{"line":3,"character":0},"label":"x","kind":9,"paddingLeft":true,"data":{"id":1}}
        ]"#;
        let hint = |line, character, label: &str, kind| InlayHint {
            position: Position::new(line, character),
            label: label.to_owned(),
            kind,
            tooltips: Vec::new(),
            padding_left: false,
            padding_right: false,
        };
        assert_eq!(
            decode_inlay_hints(raw).ok(),
            Some(vec![
                hint(1, 9, ": u32", Some(InlayHintKind::Type)),
                InlayHint {
                    tooltips: vec![
                        Documentation::Plain("all".to_owned()),
                        Documentation::Markup(MarkupContent {
                            kind: "markdown".to_owned(),
                            value: "**c**".to_owned(),
                        }),
                    ],
                    padding_right: true,
                    ..hint(2, 4, "count:", Some(InlayHintKind::Parameter))
                },
                InlayHint {
                    padding_left: true,
                    ..hint(3, 0, "x", None)
                },
            ])
        );
        assert_eq!(decode_inlay_hints("null").ok(), Some(Vec::new()));
        assert!(decode_inlay_hints(r#"[{"label":"x"}]"#).is_err());
    }

    #[test]
    fn semantic_tokens_decode_relative_to_absolute() {
        let data = [0, 3, 4, 12, 1, 0, 6, 2, 7, 0, 2, 4, 3, 8, 3, 1, 9];
        assert_eq!(
            semantic_tokens(&data),
            [
                SemanticToken {
                    line: 0,
                    start: 3,
                    length: 4,
                    kind: 12,
                    modifiers: 1
                },
                SemanticToken {
                    line: 0,
                    start: 9,
                    length: 2,
                    kind: 7,
                    modifiers: 0
                },
                SemanticToken {
                    line: 2,
                    start: 4,
                    length: 3,
                    kind: 8,
                    modifiers: 3
                },
            ]
        );
    }

    #[test]
    fn semantic_answers_are_told_apart_by_data_or_edits() {
        assert_eq!(
            decode_semantic_tokens(r#"{"resultId":"1","data":[0,0,1,2,0]}"#).ok(),
            Some(SemanticTokensAnswer::Full {
                result_id: Some("1".to_owned()),
                data: vec![0, 0, 1, 2, 0]
            })
        );
        assert_eq!(
            decode_semantic_tokens(
                r#"{"resultId":"2","edits":[{"start":5,"deleteCount":0,"data":[1,0,2,3,0]}]}"#
            )
            .ok(),
            Some(SemanticTokensAnswer::Delta {
                result_id: Some("2".to_owned()),
                edits: vec![SemanticTokensEdit {
                    start: 5,
                    delete_count: 0,
                    data: vec![1, 0, 2, 3, 0]
                }]
            })
        );
        assert_eq!(
            decode_semantic_tokens("null").ok(),
            Some(SemanticTokensAnswer::Full {
                result_id: None,
                data: Vec::new()
            })
        );
        assert!(decode_semantic_tokens(r#"{"resultId":"3"}"#).is_err());
    }

    #[test]
    fn semantic_edits_apply_in_order_and_refuse_bad_ranges() {
        let data = [0, 0, 1, 2, 0, 1, 0, 3, 4, 0];
        let edit = |start, delete_count, data: &[u32]| SemanticTokensEdit {
            start,
            delete_count,
            data: data.to_vec(),
        };
        assert_eq!(
            apply_semantic_edits(&data, &[edit(8, 1, &[5]), edit(0, 5, &[])]),
            Some(vec![1, 0, 3, 5, 0])
        );
        assert_eq!(
            apply_semantic_edits(&data, &[edit(10, 0, &[2, 0, 1, 1, 0])]),
            Some(vec![0, 0, 1, 2, 0, 1, 0, 3, 4, 0, 2, 0, 1, 1, 0])
        );
        assert_eq!(apply_semantic_edits(&data, &[edit(9, 2, &[])]), None);
        assert_eq!(apply_semantic_edits(&data, &[edit(11, 0, &[])]), None);
        assert_eq!(
            apply_semantic_edits(&data, &[edit(0, 3, &[]), edit(2, 1, &[])]),
            None
        );
    }

    #[test]
    fn semantic_options_need_a_legend_and_full_requests() {
        let legend = json!({"tokenTypes": ["function"], "tokenModifiers": ["static"]});
        let of = |value: Value| SemanticTokensOptions::of(Some(&value));
        let delta = of(json!({"legend": legend, "full": {"delta": true}}));
        assert_eq!(delta.as_ref().map(|options| options.delta), Some(true));
        assert_eq!(
            delta.map(|options| options.legend.token_types),
            Some(vec!["function".to_owned()])
        );
        assert_eq!(
            of(json!({"legend": legend, "full": true})).map(|options| options.delta),
            Some(false)
        );
        assert_eq!(
            of(json!({"legend": legend, "full": {}})).map(|options| options.delta),
            Some(false)
        );
        assert_eq!(of(json!({"legend": legend, "range": true})), None);
        assert_eq!(of(json!({"legend": legend, "full": false})), None);
        assert_eq!(of(json!({"full": true})), None);
        assert_eq!(SemanticTokensOptions::of(None), None);
    }
}
