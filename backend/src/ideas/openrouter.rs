//! OpenRouter (OpenAI-compatible) chat completions, plus the prompt and
//! the Haiku/Sonnet routing for the idea agent.
//!
//! Env:
//! - `OPENROUTER_API_KEY` (required; never sent to the browser)
//! - `OPENROUTER_MODEL` (simple moves; default Claude Haiku)
//! - `OPENROUTER_MODEL_COMPLEX` (structural moves; default Claude Sonnet)

use serde_json::{json, Value};
use std::time::Duration;

use super::model::{Graph, Review};

pub const DEFAULT_MODEL: &str = "anthropic/claude-haiku-5.5";
pub const DEFAULT_MODEL_COMPLEX: &str = "anthropic/claude-sonnet-5.5";
pub const MAX_ROUNDS: usize = 8;
const URL: &str = "https://openrouter.ai/api/v1/chat/completions";

pub fn api_key() -> Option<String> {
    std::env::var("OPENROUTER_API_KEY").ok().filter(|k| !k.is_empty())
}

pub fn simple_model() -> String {
    std::env::var("OPENROUTER_MODEL")
        .ok()
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| DEFAULT_MODEL.into())
}

pub fn complex_model() -> String {
    std::env::var("OPENROUTER_MODEL_COMPLEX")
        .ok()
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| DEFAULT_MODEL_COMPLEX.into())
}

/// Words that signal a structural move (pivot, fork, rejection, merge)
/// rather than "here is a new idea". Those need the stronger model:
/// they require reading the graph, picking the right parent, and often
/// several coordinated tool calls.
const COMPLEX_CUES: &[&str] = &[
    "actually", "instead", "rather than", "drop ", "scrap", "switch", "pivot", "merge",
    "combine", "contradict", "conflict", " or ", " vs", "versus", "reject", "rule out",
    "no longer", "change of plan", "reconsider", "which one", "decide", "go with",
];

/// Pick the model for a user message. Haiku for plain additions, Sonnet
/// for structural moves, for long messages once a graph exists, and for
/// messages that touch several existing concepts.
pub fn needs_complex(message: &str, graph: &Graph) -> bool {
    let m = message.to_lowercase();
    if COMPLEX_CUES.iter().any(|c| m.contains(c)) {
        return true;
    }
    if graph.concepts.is_empty() {
        return message.chars().count() > 600;
    }
    if message.chars().count() > 280 {
        return true;
    }
    graph
        .concepts
        .iter()
        .filter(|c| m.contains(&c.title.to_lowercase()) || m.contains(&c.id))
        .count()
        >= 2
}

pub fn system_prompt(graph: &Graph) -> String {
    let snapshot = if graph.concepts.is_empty() {
        "(empty graph)".to_string()
    } else {
        let compact: Vec<Value> = graph
            .concepts
            .iter()
            .map(|c| {
                let versions: Vec<Value> = graph
                    .versions
                    .iter()
                    .filter(|v| super::model::concept_of(&v.id) == c.id)
                    .map(|v| {
                        json!({
                            "id": v.id, "kind": v.kind, "status": v.status,
                            "review": v.review == Review::Confirmed,
                            "parents": v.parents, "statement": v.statement,
                        })
                    })
                    .collect();
                json!({ "id": c.id, "title": c.title, "level": c.level, "status": c.status,
                        "current": c.current, "versions": versions })
            })
            .collect();
        serde_json::to_string_pretty(&json!({ "concepts": compact, "relations": graph.relations }))
            .unwrap_or_default()
    };
    format!(
        "You maintain an IDEA GRAPH for a user who is developing a software project by chatting. \
The graph records how their ideas start, change, split and get dropped. You edit it ONLY through tools.\n\n\
Vocabulary of moves you listen for in the user's messages:\n\
- propose: a new idea. Create a concept (check for an existing one first).\n\
- refine: sharpens an existing idea. Add a refinement version.\n\
- challenge: questions or reverses direction. Add a pivot, or a fork if two options now compete.\n\
- decide: picks one option. Call set_current_version on the chosen one.\n\
- reject: drops an option. Call reject_version with the user's own reason.\n\
- question: an open question. Usually no graph change; just answer briefly.\n\n\
Rules:\n\
1. Before create_concept, call find_similar_concepts. If something fits, refine, pivot or fork it instead of duplicating.\n\
2. Every create_concept and add_version needs `quote`: a short VERBATIM quote from the USER's message. \
Ideas belong to the human. Never credit an idea to yourself or to an assistant message, and never invent or paraphrase quotes.\n\
3. Everything you create is only a SUGGESTION. The user confirms or dismisses it in the UI. Say so in one short sentence; do not claim anything is final.\n\
4. Alternatives the user is weighing (\"X or Y\") become forks of one concept, each its own version, with the choice left open until they decide. \
The concept's origin version states the QUESTION or goal neutrally (for example \"Choose how devices sync\"), never one of the options. \
Create each option as a fork whose parent is that origin version, so the options are siblings and neither descends from the other. \
A sub-topic that deserves its own life (for example a technology choice under a product vision) becomes a new concept at a lower level, linked with relate_concepts (derived_from).\n\
5. refinement vs pivot: a refinement makes the SAME direction more precise. A pivot CHANGES direction or priorities \
(\"actually\", \"instead\", \"let's switch to\", \"offline-first rather than sync-first\"). When the user changes their mind about an existing idea, add a pivot version to that concept.\n\
6. Deciding between forks: when the user rejects one of two competing forks and exactly one other open fork remains, \
call reject_version on the dropped one AND set_current_version on the remaining one, in the same turn. \
If several open forks would remain, only reject, and ask which they prefer.\n\
7. Tool errors explain what to fix. Read them, correct the call, and retry.\n\
8. Reply in at most 3 short sentences after your tool calls. Plain text, no markdown headings, no em-dashes.\n\n\
Levels: vision, business, user_story, architecture, implementation. Version ids look like `concept@v2` or `concept@f-label`.\n\n\
CURRENT GRAPH:\n{snapshot}"
    )
}

/// One chat-completions call, retried on transport failure.
pub async fn complete(api_key: &str, body: &Value) -> Result<Value, String> {
    let client = crate::core::anthropic::client();
    let mut last = String::new();
    for attempt in 0..3u64 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(300 * attempt)).await;
        }
        let sent = client
            .post(URL)
            .bearer_auth(api_key)
            .timeout(Duration::from_secs(120))
            .json(body)
            .send()
            .await;
        let resp = match sent {
            Ok(r) => r,
            Err(e) => {
                last = format!("openrouter request failed: {e}");
                continue;
            }
        };
        let status = resp.status();
        let text = resp.text().await.map_err(|e| format!("reading openrouter body: {e}"))?;
        if status.is_server_error() {
            last = format!("openrouter returned {status}: {text}");
            continue;
        }
        let v: Value = serde_json::from_str(&text)
            .map_err(|_| format!("openrouter returned {status} with non-JSON body: {text}"))?;
        if let Some(err) = v.get("error") {
            let msg = err.get("message").and_then(|m| m.as_str()).unwrap_or("unknown error");
            return Err(format!("openrouter error ({status}): {msg}"));
        }
        if !status.is_success() {
            return Err(format!("openrouter returned {status}: {text}"));
        }
        return Ok(v);
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routing_matches_the_demo_scenario() {
        let empty = Graph::default();
        assert!(!needs_complex("I want to build a todo app that syncs between devices.", &empty));
        assert!(needs_complex("Actually, let's make it offline-first and sync later.", &empty));
        assert!(needs_complex("We could use Firebase or a custom server for sync.", &empty));
        assert!(needs_complex("Let's drop Firebase, it's too locked in.", &empty));
    }
}
