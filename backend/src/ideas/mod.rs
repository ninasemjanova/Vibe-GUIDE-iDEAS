//! Idea graph: how ideas develop during AI-assisted coding.
//!
//! - `model`: types, review state and the four invariants (`validate`).
//!
//! Later steps add the tool executors, the OpenRouter loop, storage and
//! the HTTP handlers.

// Items are wired up step by step; silence dead-code noise until then.
#![allow(dead_code)]

pub mod model;
