//! `POST /rpc`: JSON-RPC 2.0 (D-08; Specifications → Local protocol).
//!
//! M0 has two methods, `subject.resolve` and `subject.hunks`. A request that
//! reaches this handler has already passed the guard.

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rw_protocol::rpc::{
    JSONRPC_VERSION, METHOD_SUBJECT_HUNKS, METHOD_SUBJECT_RESOLVE, RpcId, RpcRequest, RpcResponse,
    SubjectParams, error_code,
};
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

    match request.method.as_str() {
        METHOD_SUBJECT_RESOLVE | METHOD_SUBJECT_HUNKS => {
            let params: SubjectParams = match request.params {
                None | Some(Value::Null) => SubjectParams::default(),
                // Params are named. A list would be read by position, and an
                // empty one would pass for "no params".
                Some(params) if !params.is_object() => {
                    return RpcResponse::error(
                        id,
                        error_code::INVALID_PARAMS,
                        "invalid params: expected an object of named params",
                    );
                }
                Some(params) => match serde_json::from_value(params) {
                    Ok(params) => params,
                    Err(error) => {
                        return RpcResponse::error(
                            id,
                            error_code::INVALID_PARAMS,
                            format!("invalid params: {error}"),
                        );
                    }
                },
            };
            let with_hunks = request.method == METHOD_SUBJECT_HUNKS;
            match subject(state, params, with_hunks).await {
                Ok(result) => RpcResponse::result(id, result),
                Err(message) => RpcResponse::error(id, error_code::OPERATION_FAILED, message),
            }
        }
        other => RpcResponse::error(
            id,
            error_code::METHOD_NOT_FOUND,
            format!("no method named `{other}`"),
        ),
    }
}

/// Resolves a subject and, for `subject.hunks`, computes its diff. Git runs
/// on a blocking thread so that slow repositories do not stall the server.
async fn subject(
    state: &AppState,
    params: SubjectParams,
    with_hunks: bool,
) -> Result<Value, String> {
    let state = state.clone();
    let work = move || -> Result<Value, String> {
        let spec = params.spec.unwrap_or_else(|| state.spec.clone());
        // A `base` in the request replaces the one `rw serve` was started with.
        let base = params.base.or_else(|| state.base.clone());
        // The same rule as the CLI for whose settings apply (D-10): a pull
        // request never gets the working tree's.
        let subject = rw_core::resolve_under_settings(&state.git, &spec, &state.sources, base)
            .map_err(|error| error.to_string())?
            .subject;
        let result = if with_hunks {
            let diff = rw_core::diff_of(&state.git, subject).map_err(|error| error.to_string())?;
            serde_json::to_value(diff)
        } else {
            serde_json::to_value(subject)
        };
        result.map_err(|error| error.to_string())
    };
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| format!("the request did not finish: {error}"))?
}
