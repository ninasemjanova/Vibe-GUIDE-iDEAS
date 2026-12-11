//! The agent's tools, in OpenAI function-calling format, and their
//! executors.
//!
//! Every executor is a pure function `(graph, args) -> (new graph, result)`.
//! [`apply`] clones the graph, runs the executor, then runs
//! `model::validate` against the previous graph; any violation comes back
//! as a tool error and the change is discarded. Everything the agent
//! creates is `Review::Suggested` (Idea Git spec 13: agents propose,
//! humans confirm).

use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use super::model::*;
use super::similarity;

pub struct ToolCtx<'a> {
    /// Index (among user messages) of the turn being answered.
    pub turn: u32,
    /// Text of every user message so far, for quote verification.
    pub user_turns: &'a [String],
    /// `YYYY-MM-DD`.
    pub today: String,
}

fn spec(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": name,
            "description": description,
            "parameters": {
                "type": "object",
                "properties": properties,
                "required": required,
            }
        }
    })
}

pub fn tool_specs() -> Vec<Value> {
    let quote = json!({
        "type": "string",
        "description": "Short VERBATIM quote (a few words to one sentence) copied from the USER's message that this idea comes from. Never quote the assistant."
    });
    let turn = json!({
        "type": "integer",
        "description": "Optional. Index of the user message the quote comes from (0 = first user message). Defaults to the latest user message."
    });
    vec![
        spec(
            "get_graph",
            "Read the idea graph. With concept_id, returns just that concept, its versions and its relations; without, the whole graph.",
            json!({ "concept_id": { "type": "string" } }),
            &[],
        ),
        spec(
            "find_similar_concepts",
            "Text-similarity search over existing concepts. ALWAYS call this before create_concept, so you refine or fork an existing concept instead of duplicating it.",
            json!({ "text": { "type": "string", "description": "The idea in the user's words." } }),
            &["text"],
        ),
        spec(
            "create_concept",
            "Create a new concept with its origin version (kind origin). Use only when no existing concept fits. The version is created as 'suggested' for the user to confirm.",
            json!({
                "id": { "type": "string", "description": "Optional slug; derived from the title if omitted." },
                "title": { "type": "string" },
                "level": { "type": "string", "enum": ["vision", "business", "user_story", "architecture", "implementation"] },
                "statement": { "type": "string", "description": "1 to 3 sentences: the claim of the idea." },
                "rationale": { "type": "string", "description": "Why, in the user's words where possible." },
                "quote": quote,
                "turn": turn,
            }),
            &["title", "level", "statement", "quote"],
        ),
        spec(
            "add_version",
            "Add a version to an existing concept. refinement: sharpens the current version. pivot: changes direction. fork: an alternative considered next to the current version (stays 'open', does not replace it). merge: combines two or more versions (needs >= 2 parents). Defaults the parent to the concept's current version.",
            json!({
                "concept_id": { "type": "string" },
                "kind": { "type": "string", "enum": ["refinement", "pivot", "fork", "merge"] },
                "parents": { "type": "array", "items": { "type": "string" }, "description": "Parent version ids like 'todo-app@v1'. Optional except for merge." },
                "label": { "type": "string", "description": "Optional short label, e.g. 'firebase' for a fork." },
                "statement": { "type": "string" },
                "rationale": { "type": "string" },
                "quote": quote,
                "turn": turn,
            }),
            &["concept_id", "kind", "statement", "quote"],
        ),
        spec(
            "reject_version",
            "Record that a version (usually an open fork) was considered and explicitly not adopted. The reason is required and should reuse the user's words. The current version cannot be rejected: call set_current_version on another version first.",
            json!({
                "version_id": { "type": "string" },
                "reason": { "type": "string" },
            }),
            &["version_id", "reason"],
        ),
        spec(
            "set_current_version",
            "Make a version the concept's current one (the team's decision). The previous current version becomes superseded. Use after the user picks one of several forks.",
            json!({ "version_id": { "type": "string" } }),
            &["version_id"],
        ),
        spec(
            "relate_concepts",
            "Link two concepts. derived_from: 'from' was spawned by 'to'. relates_to: weak association. constrains: 'from' limits 'to'. contradicts: they conflict.",
            json!({
                "from": { "type": "string", "description": "Concept id." },
                "to": { "type": "string", "description": "Concept id." },
                "kind": { "type": "string", "enum": ["derived_from", "relates_to", "constrains", "contradicts"] },
            }),
            &["from", "to", "kind"],
        ),
        spec(
            "link_version_to_blocks",
            "Attach architecture-diagram block ids to a version, to show which parts of the code realise it.",
            json!({
                "version_id": { "type": "string" },
                "block_ids": { "type": "array", "items": { "type": "string" } },
            }),
            &["version_id", "block_ids"],
        ),
    ]
}

// ---------------------------------------------------------------- helpers

fn s<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    match args.get(key).and_then(|v| v.as_str()) {
        Some(v) if !v.trim().is_empty() => Ok(v.trim()),
        _ => Err(format!("missing or empty string argument '{key}'")),
    }
}

fn opt_s<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|v| !v.is_empty())
}

fn parse_enum<T: DeserializeOwned>(args: &Value, key: &str, valid: &str) -> Result<T, String> {
    let raw = s(args, key)?;
    serde_json::from_value(json!(raw))
        .map_err(|_| format!("'{raw}' is not a valid {key}; use one of: {valid}"))
}

fn kind_str<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|x| x.as_str().map(String::from))
        .unwrap_or_default()
}

pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-');
    out.chars().take(40).collect::<String>().trim_matches('-').to_string()
}

fn norm(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// The quote must really be in the user's message (Idea Git invariant on
/// anchors: exact substring after whitespace normalisation). This is what
/// stops the model crediting ideas to itself or inventing quotes.
fn source(args: &Value, ctx: &ToolCtx) -> Result<Source, String> {
    let quote = s(args, "quote")?;
    let turn = args
        .get("turn")
        .and_then(|v| v.as_u64())
        .map(|t| t as u32)
        .unwrap_or(ctx.turn);
    let text = ctx.user_turns.get(turn as usize).ok_or_else(|| {
        format!(
            "turn {turn} is not a user message (there are {} user messages, 0-based)",
            ctx.user_turns.len()
        )
    })?;
    if quote.chars().count() > 300 {
        return Err("quote is too long; keep it to one sentence at most".into());
    }
    if !norm(text).contains(&norm(quote)) {
        return Err(format!(
            "quote is not a verbatim substring of user message {turn}. Copy the user's exact words; do not paraphrase or quote the assistant."
        ));
    }
    Ok(Source { turn, quote: quote.to_string() })
}

fn active_concept<'a>(g: &'a Graph, id: &str) -> Result<&'a Concept, String> {
    let c = g
        .concept(id)
        .ok_or_else(|| format!("no concept '{id}'. Existing: {}", ids(g)))?;
    if c.status != ConceptStatus::Active {
        return Err(format!("concept '{id}' is not active"));
    }
    Ok(c)
}

fn ids(g: &Graph) -> String {
    if g.concepts.is_empty() {
        "(none)".into()
    } else {
        g.concepts.iter().map(|c| c.id.as_str()).collect::<Vec<_>>().join(", ")
    }
}

fn find_version<'a>(g: &'a Graph, id: &str) -> Result<&'a Version, String> {
    g.version(id).ok_or_else(|| {
        let known = g.versions.iter().map(|v| v.id.as_str()).collect::<Vec<_>>().join(", ");
        format!("no version '{id}'. Existing: {known}")
    })
}

fn ok_slice(g: &Graph, concept: &str, extra: Value) -> Value {
    let mut v = json!({ "ok": true, "graph": g.slice(concept) });
    if let (Some(o), Some(e)) = (v.as_object_mut(), extra.as_object()) {
        for (k, val) in e {
            o.insert(k.clone(), val.clone());
        }
    }
    v
}

fn similar(g: &Graph, text: &str, limit: usize) -> Vec<Value> {
    let mut scored: Vec<(f64, &Concept)> = g
        .concepts
        .iter()
        .map(|c| {
            let mut doc = c.title.clone();
            for v in g.versions.iter().filter(|v| concept_of(&v.id) == c.id) {
                doc.push(' ');
                doc.push_str(&v.statement);
            }
            (similarity::score(text, &doc), c)
        })
        .filter(|(sc, _)| *sc > 0.0)
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    scored
        .into_iter()
        .take(limit)
        .map(|(sc, c)| {
            json!({
                "concept_id": c.id,
                "title": c.title,
                "level": c.level,
                "current": c.current,
                "score": (sc * 100.0).round() / 100.0,
            })
        })
        .collect()
}

fn next_label(g: &Graph, concept: &str) -> String {
    let mut n = g
        .versions
        .iter()
        .filter(|v| concept_of(&v.id) == concept)
        .filter(|v| {
            v.id.split('@')
                .nth(1)
                .map(|l| l.starts_with('v') && l[1..].chars().all(|c| c.is_ascii_digit()))
                .unwrap_or(false)
        })
        .count()
        + 1;
    loop {
        let id = format!("{concept}@v{n}");
        if g.version(&id).is_none() {
            return format!("v{n}");
        }
        n += 1;
    }
}

// -------------------------------------------------------------- executors

/// Run one tool call. On success returns the new graph (to commit) and a
/// JSON result for the model. On failure returns a message for the model;
/// the graph is untouched.
pub fn apply(graph: &Graph, name: &str, args: &Value, ctx: &ToolCtx) -> Result<(Graph, Value), String> {
    let mut g = graph.clone();
    let result = run(&mut g, name, args, ctx)?;
    let errs = validate(&g, Some(graph));
    if !errs.is_empty() {
        return Err(format!(
            "Change rejected, invariant violations: {}",
            errs.join("; ")
        ));
    }
    Ok((g, result))
}

fn run(g: &mut Graph, name: &str, args: &Value, ctx: &ToolCtx) -> Result<Value, String> {
    match name {
        "get_graph" => match opt_s(args, "concept_id") {
            Some(id) => {
                if g.concept(id).is_none() {
                    return Err(format!("no concept '{id}'. Existing: {}", ids(g)));
                }
                Ok(json!({ "ok": true, "graph": g.slice(id) }))
            }
            None => Ok(json!({ "ok": true, "graph": g })),
        },

        "find_similar_concepts" => {
            let text = s(args, "text")?;
            Ok(json!({ "ok": true, "matches": similar(g, text, 5) }))
        }

        "create_concept" => {
            let title = s(args, "title")?;
            let level: Level = parse_enum(
                args,
                "level",
                "vision, business, user_story, architecture, implementation",
            )?;
            let statement = s(args, "statement")?;
            let src = source(args, ctx)?;
            let id = opt_s(args, "id").map(slug).unwrap_or_else(|| slug(title));
            if id.is_empty() {
                return Err("could not derive a slug id; pass a plain-text title or id".into());
            }
            if g.concept(&id).is_some() {
                return Err(format!(
                    "concept '{id}' already exists. Use add_version to evolve it."
                ));
            }
            let hints: Vec<Value> = similar(g, &format!("{title} {statement}"), 3)
                .into_iter()
                .filter(|m| m["score"].as_f64().unwrap_or(0.0) >= 0.35)
                .collect();
            let vid = format!("{id}@v1");
            g.concepts.push(Concept {
                id: id.clone(),
                title: title.to_string(),
                level,
                status: ConceptStatus::Active,
                current: Some(vid.clone()),
            });
            g.versions.push(Version {
                id: vid,
                parents: vec![],
                kind: VersionKind::Origin,
                status: VersionStatus::Current,
                statement: statement.to_string(),
                rationale: opt_s(args, "rationale").unwrap_or("").to_string(),
                rejection: None,
                source: Some(src),
                block_ids: vec![],
                created_by: Author::Agent,
                created_at: ctx.today.clone(),
                review: Review::Suggested,
            });
            Ok(ok_slice(
                g,
                &id,
                json!({ "similar_existing": hints, "note": "Origin version created as suggested; the user must confirm it." }),
            ))
        }

        "add_version" => {
            let cid = s(args, "concept_id")?.to_string();
            let kind: VersionKind = parse_enum(args, "kind", "refinement, pivot, fork, merge")?;
            if !matches!(
                kind,
                VersionKind::Refinement | VersionKind::Pivot | VersionKind::Fork | VersionKind::Merge
            ) {
                return Err("kind must be one of: refinement, pivot, fork, merge".into());
            }
            let concept = active_concept(g, &cid)?.clone();
            let statement = s(args, "statement")?;
            let src = source(args, ctx)?;

            let parents: Vec<String> = match args.get("parents").and_then(|p| p.as_array()) {
                Some(a) if !a.is_empty() => a
                    .iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect(),
                _ => {
                    if kind == VersionKind::Merge {
                        return Err("merge needs at least two parent version ids".into());
                    }
                    vec![concept.current.clone().ok_or("concept has no current version")?]
                }
            };
            for p in &parents {
                let pv = find_version(g, p)?;
                if concept_of(p) != cid {
                    return Err(format!("parent '{p}' belongs to another concept"));
                }
                if pv.status == VersionStatus::Rejected {
                    return Err(format!("parent '{p}' was rejected; build on a live version"));
                }
            }
            match kind {
                VersionKind::Merge if parents.len() < 2 => {
                    return Err("merge needs at least two parent version ids".into())
                }
                VersionKind::Refinement | VersionKind::Pivot | VersionKind::Fork
                    if parents.len() != 1 =>
                {
                    return Err(format!("{} takes exactly one parent", kind_str(&kind)))
                }
                _ => {}
            }

            let label = if kind == VersionKind::Fork {
                let base = opt_s(args, "label")
                    .map(slug)
                    .filter(|l| !l.is_empty())
                    .unwrap_or_else(|| {
                        slug(&statement.split_whitespace().take(3).collect::<Vec<_>>().join(" "))
                    });
                let mut l = format!("f-{base}");
                let mut n = 2;
                while g.version(&format!("{cid}@{l}")).is_some() {
                    l = format!("f-{base}-{n}");
                    n += 1;
                }
                l
            } else {
                next_label(g, &cid)
            };
            let vid = format!("{cid}@{label}");

            // A version takes over as current when it evolves the current
            // line (or merges). Otherwise it is an open alternative.
            let parent_is_current = parents
                .iter()
                .any(|p| g.version(p).map(|v| v.status == VersionStatus::Current).unwrap_or(false));
            let becomes_current = match kind {
                VersionKind::Merge => true,
                VersionKind::Fork => false,
                _ => parent_is_current,
            };
            if becomes_current {
                for v in g.versions.iter_mut().filter(|v| concept_of(&v.id) == cid) {
                    if v.status == VersionStatus::Current
                        || (parents.contains(&v.id) && v.status == VersionStatus::Open)
                    {
                        v.status = VersionStatus::Superseded;
                    }
                }
            } else if kind != VersionKind::Fork {
                // Refining an open fork: the fork is superseded by its refinement.
                for v in g.versions.iter_mut() {
                    if parents.contains(&v.id) && v.status == VersionStatus::Open {
                        v.status = VersionStatus::Superseded;
                    }
                }
            }
            g.versions.push(Version {
                id: vid.clone(),
                parents,
                kind,
                status: if becomes_current { VersionStatus::Current } else { VersionStatus::Open },
                statement: statement.to_string(),
                rationale: opt_s(args, "rationale").unwrap_or("").to_string(),
                rejection: None,
                source: Some(src),
                block_ids: vec![],
                created_by: Author::Agent,
                created_at: ctx.today.clone(),
                review: Review::Suggested,
            });
            if becomes_current {
                g.concept_mut(&cid).unwrap().current = Some(vid.clone());
            }
            Ok(ok_slice(g, &cid, json!({ "created_version": vid })))
        }

        "reject_version" => {
            let vid = s(args, "version_id")?;
            let reason = s(args, "reason")?;
            let v = find_version(g, vid)?;
            match v.status {
                VersionStatus::Current => {
                    return Err(format!(
                        "'{vid}' is the current version and cannot be rejected. Call set_current_version on another version first."
                    ))
                }
                VersionStatus::Rejected => return Err(format!("'{vid}' is already rejected")),
                _ => {}
            }
            let cid = concept_of(vid).to_string();
            let v = g.version_mut(vid).unwrap();
            v.status = VersionStatus::Rejected;
            v.rejection = Some(Rejection {
                reason: reason.to_string(),
                date: ctx.today.clone(),
                review: Review::Suggested,
            });
            Ok(ok_slice(g, &cid, json!({ "rejected": vid })))
        }

        "set_current_version" => {
            let vid = s(args, "version_id")?;
            let v = find_version(g, vid)?;
            if v.status == VersionStatus::Rejected {
                return Err(format!("'{vid}' is rejected and cannot become current"));
            }
            let cid = concept_of(vid).to_string();
            active_concept(g, &cid)?;
            for o in g.versions.iter_mut().filter(|o| concept_of(&o.id) == cid) {
                if o.status == VersionStatus::Current {
                    o.status = VersionStatus::Superseded;
                }
            }
            g.version_mut(vid).unwrap().status = VersionStatus::Current;
            g.concept_mut(&cid).unwrap().current = Some(vid.to_string());
            Ok(ok_slice(g, &cid, json!({ "current": vid })))
        }

        "relate_concepts" => {
            let from = s(args, "from")?;
            let to = s(args, "to")?;
            let kind: RelationKind = parse_enum(
                args,
                "kind",
                "derived_from, relates_to, constrains, contradicts",
            )?;
            for c in [from, to] {
                if g.concept(c).is_none() {
                    return Err(format!("no concept '{c}'. Existing: {}", ids(g)));
                }
            }
            let id = format!("{from}:{}:{to}", kind_str(&kind));
            if g.relations.iter().any(|r| r.id == id) {
                return Ok(ok_slice(g, from, json!({ "note": "relation already exists" })));
            }
            g.relations.push(Relation {
                id,
                from: from.to_string(),
                to: to.to_string(),
                kind,
                review: Review::Suggested,
                created_by: Author::Agent,
                created_at: ctx.today.clone(),
            });
            Ok(ok_slice(g, from, json!({})))
        }

        "link_version_to_blocks" => {
            let vid = s(args, "version_id")?;
            find_version(g, vid)?;
            let blocks: Vec<String> = args
                .get("block_ids")
                .and_then(|b| b.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                .unwrap_or_default();
            if blocks.is_empty() {
                return Err("block_ids must be a non-empty array of strings".into());
            }
            let cid = concept_of(vid).to_string();
            // Links are metadata, so they are allowed on confirmed versions.
            let v = g.version_mut(vid).unwrap();
            for b in blocks {
                if !v.block_ids.contains(&b) {
                    v.block_ids.push(b);
                }
            }
            Ok(ok_slice(g, &cid, json!({})))
        }

        other => Err(format!("unknown tool '{other}'")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TURNS: [&str; 4] = [
        "I want to build a todo app that syncs between devices.",
        "Actually, let's make it offline-first and sync later.",
        "We could use Firebase or a custom server for sync.",
        "Let's drop Firebase, it's too locked in.",
    ];

    fn ctx(turn: u32, turns: &[String]) -> ToolCtx<'_> {
        ToolCtx { turn, user_turns: turns, today: "2026-01-01".into() }
    }

    fn turns() -> Vec<String> {
        TURNS.iter().map(|t| t.to_string()).collect()
    }

    fn call(g: &Graph, name: &str, args: Value, turn: u32) -> Result<Graph, String> {
        let t = turns();
        apply(g, name, &args, &ctx(turn, &t)).map(|(g, _)| g)
    }

    /// The four-message demo scenario, end to end through the executors.
    #[test]
    fn demo_scenario() {
        let g = Graph::default();
        let g = call(&g, "create_concept", json!({
            "title": "Todo app", "level": "vision",
            "statement": "A todo app that syncs between devices.",
            "quote": "todo app that syncs between devices"
        }), 0).unwrap();
        assert_eq!(g.concept("todo-app").unwrap().current.as_deref(), Some("todo-app@v1"));

        let g = call(&g, "add_version", json!({
            "concept_id": "todo-app", "kind": "pivot",
            "statement": "Offline-first; sync comes later.",
            "quote": "offline-first and sync later"
        }), 1).unwrap();
        assert_eq!(g.version("todo-app@v1").unwrap().status, VersionStatus::Superseded);
        assert_eq!(g.version("todo-app@v2").unwrap().status, VersionStatus::Current);

        let g = call(&g, "create_concept", json!({
            "title": "Sync backend", "level": "architecture",
            "statement": "How devices sync.", "quote": "Firebase or a custom server"
        }), 2).unwrap();
        let g = call(&g, "add_version", json!({
            "concept_id": "sync-backend", "kind": "fork", "label": "firebase",
            "statement": "Use Firebase.", "quote": "use Firebase"
        }), 2).unwrap();
        let g = call(&g, "add_version", json!({
            "concept_id": "sync-backend", "kind": "fork", "label": "custom",
            "statement": "Use a custom server.", "quote": "a custom server"
        }), 2).unwrap();
        let g = call(&g, "relate_concepts", json!({
            "from": "sync-backend", "to": "todo-app", "kind": "derived_from"
        }), 2).unwrap();
        assert_eq!(g.version("sync-backend@f-firebase").unwrap().status, VersionStatus::Open);
        assert_eq!(g.version("sync-backend@f-custom").unwrap().status, VersionStatus::Open);

        let g = call(&g, "reject_version", json!({
            "version_id": "sync-backend@f-firebase", "reason": "too locked in"
        }), 3).unwrap();
        let g = call(&g, "set_current_version", json!({
            "version_id": "sync-backend@f-custom"
        }), 3).unwrap();
        assert_eq!(g.concept("sync-backend").unwrap().current.as_deref(), Some("sync-backend@f-custom"));
        assert_eq!(g.version("sync-backend@f-firebase").unwrap().status, VersionStatus::Rejected);
        assert!(validate(&g, None).is_empty());
        assert!(g.versions.iter().all(|v| v.review == Review::Suggested));
    }

    #[test]
    fn fabricated_or_assistant_quotes_are_refused() {
        let e = call(&Graph::default(), "create_concept", json!({
            "title": "X", "level": "vision", "statement": "s", "quote": "a thing nobody said"
        }), 0)
        .unwrap_err();
        assert!(e.contains("verbatim"), "{e}");
    }

    #[test]
    fn current_version_cannot_be_rejected() {
        let g = call(&Graph::default(), "create_concept", json!({
            "title": "Todo app", "level": "vision", "statement": "s", "quote": "todo app"
        }), 0).unwrap();
        let e = call(&g, "reject_version", json!({"version_id": "todo-app@v1", "reason": "r"}), 0)
            .unwrap_err();
        assert!(e.contains("current"), "{e}");
    }

    #[test]
    fn duplicate_concept_and_bad_enum_are_errors() {
        let g = call(&Graph::default(), "create_concept", json!({
            "title": "Todo app", "level": "vision", "statement": "s", "quote": "todo app"
        }), 0).unwrap();
        assert!(call(&g, "create_concept", json!({
            "title": "Todo app", "level": "vision", "statement": "s", "quote": "todo app"
        }), 0).unwrap_err().contains("already exists"));
        assert!(call(&g, "relate_concepts", json!({"from": "todo-app", "to": "todo-app", "kind": "bogus"}), 0)
            .unwrap_err().contains("not a valid kind"));
    }

    #[test]
    fn confirmed_statement_is_immutable_through_tools() {
        // add_version never edits an existing version, so a confirmed one
        // is only ever superseded (status metadata), never rewritten.
        let mut g = call(&Graph::default(), "create_concept", json!({
            "title": "Todo app", "level": "vision", "statement": "orig", "quote": "todo app"
        }), 0).unwrap();
        g.confirm("todo-app@v1").unwrap();
        let g = call(&g, "add_version", json!({
            "concept_id": "todo-app", "kind": "refinement", "statement": "better", "quote": "offline-first"
        }), 1).unwrap();
        assert_eq!(g.version("todo-app@v1").unwrap().statement, "orig");
    }
}
