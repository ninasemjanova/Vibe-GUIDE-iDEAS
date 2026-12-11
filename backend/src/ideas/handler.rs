//! HTTP handlers for the idea graph.
//!
//! - `POST /api/ideas/chat`: the tool-calling loop, streamed as NDJSON:
//!   `{kind:"text"}`, `{kind:"tool_call",name,args}`, `{kind:"graph",graph}`
//!   (after every change), `{kind:"error"}`, `{kind:"done",model}`.
//! - `GET  /api/ideas/graph?project_id=`: current graph (page reload).
//! - `POST /api/ideas/review`: the human's one-click confirm / dismiss.
//!
//! Graphs are scoped by guest cookie + client-supplied project id.

use axum::body::{Body, Bytes};
use axum::extract::{Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde::Deserialize;
use serde_json::{json, Value};

use super::model::{validate, Graph};
use super::openrouter as or;
use super::tools::{apply, tool_specs, ToolCtx};
use crate::core::cookies::GuestSession;
use crate::web_server::{ApiResponse, AppState};

#[derive(Deserialize)]
pub struct ChatMsg {
    pub role: String,
    pub content: String,
}

#[derive(Deserialize)]
pub struct IdeasChatRequest {
    pub project_id: String,
    /// Full chat history as plain text turns, newest last. The last
    /// entry must be the user's new message.
    pub messages: Vec<ChatMsg>,
}

fn ndjson(v: Value) -> Result<Bytes, std::io::Error> {
    Ok(Bytes::from(format!("{v}\n")))
}

fn ndjson_response<S>(stream: S) -> Response
where
    S: futures_util::Stream<Item = Result<Bytes, std::io::Error>> + Send + 'static,
{
    Response::builder()
        .header(header::CONTENT_TYPE, "application/x-ndjson")
        .header(header::CACHE_CONTROL, "no-cache")
        .body(Body::from_stream(stream))
        .unwrap()
        .into_response()
}

fn error_response(message: String) -> Response {
    ndjson_response(futures_util::stream::iter(vec![
        ndjson(json!({ "kind": "error", "message": message })),
        ndjson(json!({ "kind": "done" })),
    ]))
}

pub async fn ideas_chat(
    State(state): State<AppState>,
    Extension(guest): Extension<GuestSession>,
    Json(req): Json<IdeasChatRequest>,
) -> Response {
    let Some(api_key) = or::api_key() else {
        return error_response("OPENROUTER_API_KEY not set".into());
    };
    if req.project_id.trim().is_empty() {
        return error_response("project_id is required".into());
    }
    if req.messages.last().map(|m| m.role.as_str()) != Some("user") {
        return error_response("the last message must come from the user".into());
    }
    if let Err(e) = state.rate_limiter.try_record_message(&guest.id).await {
        return error_response(e);
    }

    // Only user turns can be quoted, and `turn` indexes among them.
    let user_turns: Vec<String> = req
        .messages
        .iter()
        .filter(|m| m.role == "user")
        .map(|m| m.content.clone())
        .collect();
    let turn = user_turns.len().saturating_sub(1) as u32;
    let last_user = user_turns.last().cloned().unwrap_or_default();

    let cookie = guest.id.clone();
    let project = req.project_id.clone();
    let store = state.ideas.clone();

    let stream = async_stream::stream! {
        let graph0 = match store.get(&cookie, &project).await {
            Ok(g) => g,
            Err(e) => {
                yield ndjson(json!({ "kind": "error", "message": e.to_string() }));
                yield ndjson(json!({ "kind": "done" }));
                return;
            }
        };
        let mut model = if or::needs_complex(&last_user, &graph0) {
            or::complex_model()
        } else {
            or::simple_model()
        };
        let complex = or::complex_model();
        eprintln!("💡 /api/ideas/chat project={project} turn={turn} model={model}");

        let mut messages: Vec<Value> = vec![json!({
            "role": "system", "content": or::system_prompt(&graph0)
        })];
        // Keep the tail of the history; long chats should not blow the budget.
        let skip = req.messages.len().saturating_sub(30);
        for m in req.messages.iter().skip(skip) {
            if m.role == "user" || m.role == "assistant" {
                let content: String = m.content.chars().take(4000).collect();
                messages.push(json!({ "role": m.role, "content": content }));
            }
        }
        let tools = Value::Array(tool_specs());

        let mut finished = false;
        for round in 0..or::MAX_ROUNDS {
            let body = json!({
                "model": model,
                "messages": messages,
                "tools": tools,
                "tool_choice": "auto",
                "max_tokens": 2000,
            });
            let resp = match or::complete(&api_key, &body).await {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("💡 ❌ {e}");
                    yield ndjson(json!({ "kind": "error", "message": e }));
                    break;
                }
            };
            let Some(msg) = resp.pointer("/choices/0/message").cloned() else {
                yield ndjson(json!({ "kind": "error", "message": "model returned no message" }));
                break;
            };
            let text = msg.get("content").and_then(|c| c.as_str()).unwrap_or("").trim().to_string();
            if !text.is_empty() {
                yield ndjson(json!({ "kind": "text", "text": text }));
            }
            let calls = msg
                .get("tool_calls")
                .and_then(|c| c.as_array())
                .cloned()
                .unwrap_or_default();
            if calls.is_empty() {
                finished = true;
                break;
            }
            messages.push(json!({
                "role": "assistant",
                "content": msg.get("content").cloned().unwrap_or(Value::Null),
                "tool_calls": calls,
            }));

            let mut had_error = false;
            for call in &calls {
                let id = call.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let name = call.pointer("/function/name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let raw = call.pointer("/function/arguments").and_then(|v| v.as_str()).unwrap_or("{}");
                let args: Value = if raw.trim().is_empty() {
                    json!({})
                } else {
                    serde_json::from_str(raw).unwrap_or(Value::Null)
                };

                let outcome: Result<Value, String> = if !args.is_object() {
                    Err("tool arguments were not valid JSON".into())
                } else {
                    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
                    let ctx = ToolCtx { turn, user_turns: &user_turns, today };
                    match store
                        .mutate(&cookie, &project, |g| apply(g, &name, &args, &ctx))
                        .await
                    {
                        Ok(Ok((graph, result))) => Ok(json!({ "graph": graph, "result": result })),
                        Ok(Err(e)) => Err(e),
                        Err(e) => Err(format!("storage error: {e}")),
                    }
                };

                match outcome {
                    Ok(both) => {
                        yield ndjson(json!({ "kind": "tool_call", "name": name, "args": args }));
                        let is_read = name == "get_graph" || name == "find_similar_concepts";
                        if !is_read {
                            yield ndjson(json!({ "kind": "graph", "graph": both["graph"] }));
                        }
                        messages.push(json!({
                            "role": "tool", "tool_call_id": id,
                            "content": both["result"].to_string(),
                        }));
                    }
                    Err(e) => {
                        had_error = true;
                        yield ndjson(json!({ "kind": "tool_call", "name": name, "args": args, "error": e }));
                        messages.push(json!({
                            "role": "tool", "tool_call_id": id,
                            "content": json!({ "ok": false, "error": e }).to_string(),
                        }));
                    }
                }
            }
            // The cheap model tripped an invariant or got a call wrong:
            // hand the rest of the turn to the stronger one.
            if had_error && model != complex {
                eprintln!("💡 escalating to {complex} after tool error (round {round})");
                model = complex.clone();
            }
        }
        if !finished {
            yield ndjson(json!({
                "kind": "error",
                "message": format!("stopped after {} rounds without a final answer", or::MAX_ROUNDS)
            }));
        }
        yield ndjson(json!({ "kind": "done", "model": model }));
    };
    ndjson_response(stream)
}

#[derive(Deserialize)]
pub struct GraphQuery {
    pub project_id: String,
}

pub async fn get_graph(
    State(state): State<AppState>,
    Extension(guest): Extension<GuestSession>,
    Query(q): Query<GraphQuery>,
) -> Json<ApiResponse<Graph>> {
    match state.ideas.get(&guest.id, &q.project_id).await {
        Ok(g) => Json(ApiResponse::success(g)),
        Err(e) => Json(ApiResponse::error(e.to_string())),
    }
}

#[derive(Deserialize)]
pub struct ReviewRequest {
    pub project_id: String,
    /// "confirm" | "dismiss"
    pub action: String,
    /// Version id, relation id, or `<version id>#rejection`.
    pub id: String,
}

pub async fn review(
    State(state): State<AppState>,
    Extension(guest): Extension<GuestSession>,
    Json(req): Json<ReviewRequest>,
) -> Json<ApiResponse<Graph>> {
    if req.action != "confirm" && req.action != "dismiss" {
        return Json(ApiResponse::error("action must be confirm or dismiss".into()));
    }
    let res = state
        .ideas
        .mutate(&guest.id, &req.project_id, |g| {
            let mut next = g.clone();
            if req.action == "confirm" {
                next.confirm(&req.id)?;
            } else {
                next.dismiss(&req.id)?;
            }
            let errs = validate(&next, Some(g));
            if errs.is_empty() {
                Ok((next, ()))
            } else {
                Err(errs.join("; "))
            }
        })
        .await;
    match res {
        Ok(Ok((graph, ()))) => Json(ApiResponse::success(graph)),
        Ok(Err(e)) => Json(ApiResponse::error(e)),
        Err(e) => Json(ApiResponse::error(e.to_string())),
    }
}
