//! The local protocol: JSON-RPC 2.0 over HTTP.
//!
//! M0 has two methods, `subject.resolve` and `subject.hunks`. M1 adds the map
//! methods. The WebSocket for server events arrives with the first events.
//!
//! See `docs/bible.md`: D-08 and Specifications → Local protocol.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::subject::SubjectSpec;

/// The JSON-RPC version string every message carries.
pub const JSONRPC_VERSION: &str = "2.0";

/// `subject.resolve`: turn a subject spec into revisions.
/// Params: [`SubjectParams`]. Result: [`crate::Subject`].
pub const METHOD_SUBJECT_RESOLVE: &str = "subject.resolve";

/// `subject.hunks`: turn a subject spec into revisions and hunks.
/// Params: [`SubjectParams`]. Result: [`crate::SubjectDiff`].
pub const METHOD_SUBJECT_HUNKS: &str = "subject.hunks";

/// `map.get`: the map RW shows for a subject, with where it came from.
/// Params: [`SubjectParams`]. Result: [`crate::MapView`].
pub const METHOD_MAP_GET: &str = "map.get";

/// `map.revisions`: the revisions RW holds of a subject's map.
/// Params: [`SubjectParams`]. Result: [`crate::MapRevisions`].
pub const METHOD_MAP_REVISIONS: &str = "map.revisions";

/// `map.validate`: check a map against a subject, storing nothing.
/// Params: [`MapParams`]. Result: [`crate::MapReport`].
pub const METHOD_MAP_VALIDATE: &str = "map.validate";

/// `map.putDraft`: check a map and, if it is valid, store it as a revision.
/// Params: [`MapParams`]. Result: [`crate::MapReport`], whose `stored` says
/// whether RW kept it.
pub const METHOD_MAP_PUT_DRAFT: &str = "map.putDraft";

/// `brain.status`: how much of a subject the reviewer has accepted.
/// Params: [`SubjectParams`]. Result: [`crate::BrainStatus`].
pub const METHOD_BRAIN_STATUS: &str = "brain.status";

/// `brain.accept`: accept hunks at source level.
/// Params: [`crate::BrainParams`]. Result: [`crate::BrainStatus`].
pub const METHOD_BRAIN_ACCEPT: &str = "brain.accept";

/// `brain.forget`: forget that hunks were accepted.
/// Params: [`crate::BrainParams`]. Result: [`crate::BrainStatus`].
pub const METHOD_BRAIN_FORGET: &str = "brain.forget";

/// `comments.list`: the comments on a subject.
/// Params: [`SubjectParams`]. Result: [`crate::Comments`].
pub const METHOD_COMMENTS_LIST: &str = "comments.list";

/// `comments.create`: write a comment about lines of code or a chapter.
/// Params: [`crate::comment::CommentCreateParams`]. Result: [`crate::Comment`].
pub const METHOD_COMMENTS_CREATE: &str = "comments.create";

/// `comments.update`: replace a comment's body.
/// Params: [`crate::comment::CommentTextParams`]. Result: [`crate::Comment`].
pub const METHOD_COMMENTS_UPDATE: &str = "comments.update";

/// `comments.reply`: answer a comment.
/// Params: [`crate::comment::CommentTextParams`]. Result: [`crate::Comment`].
pub const METHOD_COMMENTS_REPLY: &str = "comments.reply";

/// `comments.resolve`: mark a comment as answered, or open it again.
/// Params: [`crate::comment::CommentResolveParams`]. Result: [`crate::Comment`].
pub const METHOD_COMMENTS_RESOLVE: &str = "comments.resolve";

/// `snippets.list`: the snippets of the map RW shows for a subject, or of
/// one chapter of it, each with the node that holds it and whether RW knows
/// its kind. Params: [`SnippetsParams`]. Result: [`crate::snippets::Snippets`].
pub const METHOD_SNIPPETS_LIST: &str = "snippets.list";

/// Standard JSON-RPC 2.0 error codes, and the one RW adds.
pub mod error_code {
    pub const PARSE_ERROR: i32 = -32700;
    pub const INVALID_REQUEST: i32 = -32600;
    pub const METHOD_NOT_FOUND: i32 = -32601;
    pub const INVALID_PARAMS: i32 = -32602;
    pub const INTERNAL_ERROR: i32 = -32603;
    /// The request was well-formed but RW could not carry it out, for example
    /// because a revision does not exist. The message says why.
    pub const OPERATION_FAILED: i32 = -32000;
}

/// A JSON-RPC request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RpcRequest {
    /// Always `2.0`.
    pub jsonrpc: String,
    pub id: RpcId,
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

/// A request ID, echoed in the response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum RpcId {
    Number(i64),
    String(String),
    /// Used only in a response to a request whose ID could not be read.
    Null,
}

/// A JSON-RPC response: exactly one of `result` and `error` is present.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RpcResponse {
    /// Always `2.0`.
    pub jsonrpc: String,
    pub id: RpcId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

/// Why a request failed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RpcError {
    pub code: i32,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl RpcResponse {
    pub fn result(id: RpcId, result: Value) -> Self {
        Self { jsonrpc: JSONRPC_VERSION.into(), id, result: Some(result), error: None }
    }

    pub fn error(id: RpcId, code: i32, message: impl Into<String>) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.into(),
            id,
            result: None,
            error: Some(RpcError { code, message: message.into(), data: None }),
        }
    }
}

/// Params of `subject.resolve` and `subject.hunks`.
///
/// A key this does not name is an error. Ignoring one would turn a misspelt
/// `spec` into a request for the subject `rw serve` was started with, and the
/// caller would be shown the wrong diff without knowing.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SubjectParams {
    /// The subject to look up. When absent, the subject `rw serve` was started with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec: Option<SubjectSpec>,
    /// A branch or revision to compare against instead of the default branch.
    /// The base is the merge base with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
}

/// Params of `snippets.list`: a subject, and perhaps one node of its map.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SnippetsParams {
    /// As in [`SubjectParams`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec: Option<SubjectSpec>,
    /// As in [`SubjectParams`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// The `id` of a node. Only its snippets and those of the nodes under it
    /// are listed. When absent, the whole map's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
}

/// Params of `map.validate` and `map.putDraft`: a subject, and a map to hold
/// against it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MapParams {
    /// The subject to look up. When absent, the subject `rw serve` was started with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec: Option<SubjectSpec>,
    /// A branch or revision to compare against instead of the default branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// The map, as the JSON document it was written as. It is checked as a
    /// file would be, so anything may be sent here.
    pub map: Value,
}
