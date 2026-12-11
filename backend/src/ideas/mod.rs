//! Idea graph: how ideas develop during AI-assisted coding.
//!
//! - `model`: types, review state and the invariants (`validate`).
//! - `tools`: the agent's tool specs and executors.
//! - `similarity`: text matching for `find_similar_concepts`.
//! - `store`: per-project graph persistence (SQLite, JSON document).
//! - `openrouter`: prompt, model routing and the chat-completions call.
//! - `handler`: `/api/ideas/*` endpoints and the tool-calling loop.

pub mod handler;
pub mod model;
pub mod openrouter;
pub mod similarity;
pub mod store;
pub mod tools;
