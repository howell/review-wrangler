//! `POST /rpc`: JSON-RPC 2.0 (D-08; Specifications → Local protocol).
//!
//! The subject methods came in M0. M1 adds the map methods, which answer
//! from the same code as `rw map`. A request that reaches this handler has
//! already passed the guard.

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rw_brain::Reviewed;
use rw_comments::Commented;
use rw_core::Review;
use rw_core::diff::diff_trees;
use rw_core::log::Log;
use rw_map::{Change, GitTrees, Store};
use rw_protocol::comment::{CommentCreateParams, CommentResolveParams, CommentTextParams};
use rw_protocol::map::{BodyItem, MapNode};
use rw_protocol::rpc::{
    JSONRPC_VERSION, METHOD_BRAIN_ACCEPT, METHOD_BRAIN_FORGET, METHOD_BRAIN_STATUS,
    METHOD_COMMENTS_CREATE, METHOD_COMMENTS_LIST, METHOD_COMMENTS_REPLY, METHOD_COMMENTS_RESOLVE,
    METHOD_COMMENTS_UPDATE, METHOD_MAP_GET, METHOD_MAP_PUT_DRAFT, METHOD_MAP_REVISIONS,
    METHOD_MAP_VALIDATE, METHOD_SNIPPETS_LIST, METHOD_SUBJECT_HUNKS, METHOD_SUBJECT_RESOLVE,
    MapParams, RpcId, RpcRequest, RpcResponse, SnippetsParams, SubjectParams, error_code,
};
use rw_protocol::snippets::{ListedSnippet, Snippets};
use rw_protocol::{BrainParams, Comment, MapRevisions, SubjectSpec};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::AppState;

pub(crate) async fn handle(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    // Only JSON. A cross-site form cannot send this content type without a
    // preflight, which this server never answers.
    let is_json = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("application/json"));
    if !is_json {
        return (StatusCode::UNSUPPORTED_MEDIA_TYPE, "The body must be application/json.\n")
            .into_response();
    }

    let response = respond(&state, &body).await;
    axum::Json(response).into_response()
}

/// Why a request was not answered with a result.
enum Failure {
    /// The params are not what the method takes.
    Params(String),
    /// RW could not carry the request out. The message says why.
    Operation(String),
}

/// Answers one JSON-RPC request. Protocol-level failures are JSON-RPC errors
/// in a 200 response, as the specification has it.
async fn respond(state: &AppState, body: &[u8]) -> RpcResponse {
    let value: Value = match serde_json::from_slice(body) {
        Ok(value) => value,
        Err(error) => {
            return RpcResponse::error(
                RpcId::Null,
                error_code::PARSE_ERROR,
                format!("the body is not JSON: {error}"),
            );
        }
    };
    if value.is_array() {
        return RpcResponse::error(
            RpcId::Null,
            error_code::INVALID_REQUEST,
            "batch requests are not supported",
        );
    }
    // Echo the ID even when the rest of the request is malformed.
    let id = value
        .get("id")
        .cloned()
        .and_then(|id| serde_json::from_value(id).ok())
        .unwrap_or(RpcId::Null);
    let request: RpcRequest = match serde_json::from_value(value) {
        Ok(request) => request,
        Err(error) => {
            return RpcResponse::error(
                id,
                error_code::INVALID_REQUEST,
                format!("not a JSON-RPC request: {error}"),
            );
        }
    };
    if request.jsonrpc != JSONRPC_VERSION {
        return RpcResponse::error(id, error_code::INVALID_REQUEST, "`jsonrpc` must be \"2.0\"");
    }

    let method = request.method.clone();
    let answer = match method.as_str() {
        METHOD_SUBJECT_RESOLVE | METHOD_SUBJECT_HUNKS => {
            let with_hunks = method == METHOD_SUBJECT_HUNKS;
            run(state, optional(request.params), move |state, params: SubjectParams| {
                let subject = resolve(state, params.spec, params.base)?.subject;
                if with_hunks {
                    json(rw_core::diff_of(&state.git, subject))
                } else {
                    json(Ok(subject))
                }
            })
            .await
        }
        METHOD_MAP_GET => {
            run(state, optional(request.params), |state, params: SubjectParams| {
                let subject = resolve(state, params.spec, params.base)?.subject;
                json(rw_map::view::view(&state.git, subject))
            })
            .await
        }
        METHOD_MAP_REVISIONS => {
            run(state, optional(request.params), |state, params: SubjectParams| {
                let subject = resolve(state, params.spec, params.base)?.subject;
                rw_map::require_fixed_head(&subject).map_err(operation)?;
                let files = diff_trees(&state.git, &subject.base.tree, &subject.head.tree)
                    .map_err(operation)?;
                let change = Change { subject: &subject, files: &files };
                let revisions = rw_map::view::revisions(&Store::open(&state.git), &change)
                    .map_err(operation)?;
                json(Ok(MapRevisions { subject: subject.clone(), revisions }))
            })
            .await
        }
        METHOD_MAP_VALIDATE | METHOD_MAP_PUT_DRAFT => {
            let store_it = method == METHOD_MAP_PUT_DRAFT;
            run(state, required(request.params), move |state, params: MapParams| {
                let review = resolve(state, params.spec, params.base)?;
                let subject = &review.subject;
                rw_map::require_fixed_head(subject).map_err(operation)?;
                let files = diff_trees(&state.git, &subject.base.tree, &subject.head.tree)
                    .map_err(operation)?;
                let change = Change { subject, files: &files };
                let store = Store::open(&state.git);
                let mut trees = GitTrees::new(&state.git, &subject.base.tree, &subject.head.tree);
                // The map is checked as a file would be: as text.
                let text = serde_json::to_vec(&params.map).map_err(operation)?;
                if !store_it {
                    let held = store.held_for(&change).map_err(operation)?;
                    let checked = rw_map::check_map(&text, &change, &held, &mut trees);
                    return json(checked.map(|checked| checked.report));
                }
                let drafted =
                    rw_map::draft(&text, &change, &store, &mut trees).map_err(operation)?;
                // Every draft is counted, as `rw map draft` counts it. A log
                // that cannot be written is no reason to lose the answer.
                let _ = Log::new(&state.git, review.config.log)
                    .record("map.draft", drafted.log_entry(&text));
                json(Ok(drafted.report))
            })
            .await
        }
        METHOD_BRAIN_STATUS => {
            run(state, optional(request.params), |state, params: SubjectParams| {
                let review = resolve(state, params.spec, params.base)?;
                let subject = &review.subject;
                rw_map::require_fixed_head(subject).map_err(operation)?;
                let files = diff_trees(&state.git, &subject.base.tree, &subject.head.tree)
                    .map_err(operation)?;
                let reviewer =
                    rw_brain::reviewer_name(&state.git, review.config.reviewer.as_deref())
                        .map_err(operation)?;
                json(rw_brain::stored_status(
                    &state.git,
                    &reviewer,
                    &Reviewed { subject, files: &files },
                ))
            })
            .await
        }
        METHOD_BRAIN_ACCEPT | METHOD_BRAIN_FORGET => {
            let accepting = method == METHOD_BRAIN_ACCEPT;
            run(state, required(request.params), move |state, params: BrainParams| {
                let review = resolve(state, params.spec, params.base)?;
                let subject = &review.subject;
                rw_map::require_fixed_head(subject).map_err(operation)?;
                let files = diff_trees(&state.git, &subject.base.tree, &subject.head.tree)
                    .map_err(operation)?;
                let reviewer =
                    rw_brain::reviewer_name(&state.git, review.config.reviewer.as_deref())
                        .map_err(operation)?;
                let reviewed = Reviewed { subject, files: &files };
                let scrutiny = params.scrutiny.unwrap_or(rw_brain::READ);
                let status = rw_brain::update(&state.git, &reviewer, &reviewed, |brain| {
                    if accepting {
                        let now = rw_core::time::now();
                        rw_brain::accept(brain, &reviewed, &params.hunks, scrutiny, &now)
                    } else {
                        rw_brain::forget(brain, &reviewed, &params.hunks)
                    }
                })
                .map_err(operation)?;
                let _ = Log::new(&state.git, review.config.log).record(
                    if accepting { "brain.accept" } else { "brain.forget" },
                    serde_json::json!({
                        "subject": &status.subject,
                        "hunks": params.hunks.len(),
                        "scrutiny": accepting.then_some(scrutiny),
                        "accepted": status.accepted,
                        "total": status.total,
                    }),
                );
                json(Ok(status))
            })
            .await
        }
        METHOD_COMMENTS_LIST => {
            run(state, optional(request.params), |state, params: SubjectParams| {
                let review = resolve(state, params.spec, params.base)?;
                let subject = &review.subject;
                rw_map::require_fixed_head(subject).map_err(operation)?;
                let files = diff_trees(&state.git, &subject.base.tree, &subject.head.tree)
                    .map_err(operation)?;
                json(rw_comments::list(&state.git, &Commented { subject, files: &files }))
            })
            .await
        }
        METHOD_COMMENTS_CREATE => {
            run(state, required(request.params), |state, params: CommentCreateParams| {
                let review = resolve(state, params.spec, params.base)?;
                let subject = &review.subject;
                rw_map::require_fixed_head(subject).map_err(operation)?;
                let files = diff_trees(&state.git, &subject.base.tree, &subject.head.tree)
                    .map_err(operation)?;
                let author = rw_brain::reviewer_name(&state.git, review.config.reviewer.as_deref())
                    .map_err(operation)?;
                let comment = rw_comments::create(
                    &state.git,
                    &Commented { subject, files: &files },
                    &author,
                    &params.body,
                    params.anchor,
                    &rw_core::time::now_to_the_millisecond(),
                )
                .map_err(operation)?;
                log_comment(state, &review, "comment.add", &comment);
                json(Ok(comment))
            })
            .await
        }
        METHOD_COMMENTS_UPDATE | METHOD_COMMENTS_REPLY => {
            let replying = method == METHOD_COMMENTS_REPLY;
            run(state, required(request.params), move |state, params: CommentTextParams| {
                let review = resolve(state, params.spec, params.base)?;
                let subject = &review.subject;
                rw_map::require_fixed_head(subject).map_err(operation)?;
                let comment = if replying {
                    let author =
                        rw_brain::reviewer_name(&state.git, review.config.reviewer.as_deref())
                            .map_err(operation)?;
                    let now = rw_core::time::now_to_the_millisecond();
                    rw_comments::reply(&state.git, subject, &author, &params.id, &params.body, &now)
                } else {
                    rw_comments::update(&state.git, subject, &params.id, &params.body)
                }
                .map_err(operation)?;
                let event = if replying { "comment.reply" } else { "comment.edit" };
                log_comment(state, &review, event, &comment);
                json(Ok(comment))
            })
            .await
        }
        METHOD_COMMENTS_RESOLVE => {
            run(state, required(request.params), |state, params: CommentResolveParams| {
                let review = resolve(state, params.spec, params.base)?;
                rw_map::require_fixed_head(&review.subject).map_err(operation)?;
                let resolved = params.resolved.unwrap_or(true);
                let comment =
                    rw_comments::resolve(&state.git, &review.subject, &params.id, resolved)
                        .map_err(operation)?;
                let event = if resolved { "comment.resolve" } else { "comment.reopen" };
                log_comment(state, &review, event, &comment);
                json(Ok(comment))
            })
            .await
        }
        METHOD_SNIPPETS_LIST => {
            run(state, optional(request.params), |state, params: SnippetsParams| {
                let subject = resolve(state, params.spec, params.base)?.subject;
                let view = rw_map::view::view(&state.git, subject).map_err(operation)?;
                let mut snippets = Vec::new();
                // A subject with no map has no snippets, whichever node is asked for.
                if let Some(map) = &view.map {
                    let from = match &params.node {
                        None => &map.root,
                        Some(id) => node_with_id(&map.root, id).ok_or_else(|| {
                            operation(format!("the map of this subject has no node `{id}`"))
                        })?,
                    };
                    list_snippets(from, &mut snippets);
                }
                json(Ok(Snippets { subject: view.subject, snippets }))
            })
            .await
        }
        other => {
            return RpcResponse::error(
                id,
                error_code::METHOD_NOT_FOUND,
                format!("no method named `{other}`"),
            );
        }
    };
    match answer {
        Ok(result) => RpcResponse::result(id, result),
        Err(Failure::Params(message)) => {
            RpcResponse::error(id, error_code::INVALID_PARAMS, message)
        }
        Err(Failure::Operation(message)) => {
            RpcResponse::error(id, error_code::OPERATION_FAILED, message)
        }
    }
}

/// Records what happened to a comment, never what it says. A log that cannot
/// be written is no reason to lose the answer.
fn log_comment(state: &AppState, review: &Review, event: &str, comment: &Comment) {
    use rw_protocol::CommentAnchor;
    let about = match comment.anchors.first() {
        Some(CommentAnchor::Code(_)) => "code",
        Some(CommentAnchor::Node { .. }) => "chapter",
        Some(CommentAnchor::Snippet { .. }) => "snippet",
        None => "reply",
    };
    let _ = Log::new(&state.git, review.config.log).record(
        event,
        serde_json::json!({ "subject": &review.subject, "comment": &comment.id, "about": about }),
    );
}

/// Reads a method's params. Params are named: a list would be read by
/// position, and an empty one would pass for "no params".
fn required<P: DeserializeOwned>(params: Option<Value>) -> Result<P, Failure> {
    match params {
        Some(params) if params.is_object() => serde_json::from_value(params)
            .map_err(|error| Failure::Params(format!("invalid params: {error}"))),
        _ => Err(Failure::Params("invalid params: expected an object of named params".to_owned())),
    }
}

/// As [`required`], for a method whose params may all be left out.
fn optional<P: DeserializeOwned + Default>(params: Option<Value>) -> Result<P, Failure> {
    match params {
        None | Some(Value::Null) => Ok(P::default()),
        params => required(params),
    }
}

/// Runs a method's work on a blocking thread, so that a slow repository does
/// not stall the server.
async fn run<P: Send + 'static>(
    state: &AppState,
    params: Result<P, Failure>,
    work: impl FnOnce(&AppState, P) -> Result<Value, Failure> + Send + 'static,
) -> Result<Value, Failure> {
    let params = params?;
    let state = state.clone();
    tokio::task::spawn_blocking(move || work(&state, params))
        .await
        .map_err(|error| Failure::Operation(format!("the request did not finish: {error}")))?
}

/// The node with an ID, among a node and those under it.
fn node_with_id<'a>(node: &'a MapNode, id: &str) -> Option<&'a MapNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|child| node_with_id(child, id))
}

/// The snippets of a node and of the nodes under it, in map order.
fn list_snippets(node: &MapNode, found: &mut Vec<ListedSnippet>) {
    for item in &node.body {
        if let BodyItem::Snippet(snippet) = item {
            found.push(ListedSnippet {
                node: node.id.clone(),
                known: rw_snippets::provider_of(&snippet.kind).is_some(),
                snippet: (**snippet).clone(),
            });
        }
    }
    for child in &node.children {
        list_snippets(child, found);
    }
}

fn operation(error: impl std::fmt::Display) -> Failure {
    Failure::Operation(error.to_string())
}

fn json<T: Serialize>(result: rw_core::Result<T>) -> Result<Value, Failure> {
    serde_json::to_value(result.map_err(operation)?).map_err(operation)
}

/// Resolves the subject a request names, or the one the server was started
/// with. A `base` in the request replaces the one `rw serve` was started with.
///
/// The same rule as the CLI for whose settings apply (D-10): a pull request
/// never gets the working tree's.
fn resolve(
    state: &AppState,
    spec: Option<SubjectSpec>,
    base: Option<String>,
) -> Result<Review, Failure> {
    let spec = spec.unwrap_or_else(|| state.spec.clone());
    let base = base.or_else(|| state.base.clone());
    rw_core::resolve_under_settings(&state.git, &spec, &state.sources, base).map_err(operation)
}
