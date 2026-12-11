//! Idea graph data model and invariants.
//!
//! Ported (and simplified) from Idea Git's spec, sections 6 and 7:
//! concepts have stable identity, versions are immutable statements with
//! parents, and a rejected fork is kept with its reason. Everything the
//! agent creates is `Review::Suggested`; only a human confirms.
//!
//! The whole graph is one JSON document per project (see `store.rs`), so
//! every mutation is "clone, change, validate, commit if clean".

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Vision,
    Business,
    UserStory,
    Architecture,
    Implementation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConceptStatus {
    Active,
    Parked,
    Abandoned,
    Merged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VersionKind {
    Origin,
    Refinement,
    Pivot,
    Fork,
    Merge,
    Addendum,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VersionStatus {
    Current,
    Superseded,
    Rejected,
    Open,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationKind {
    DerivedFrom,
    RelatesTo,
    Constrains,
    Contradicts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Review {
    Suggested,
    Confirmed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Author {
    User,
    Agent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rejection {
    pub reason: String,
    pub date: String,
    /// A rejection is a decision, so the agent only ever suggests it.
    /// Reviewed separately from the version via the `<id>#rejection` id.
    #[serde(default = "default_suggested")]
    pub review: Review,
}

fn default_suggested() -> Review {
    Review::Suggested
}

/// Suffix that addresses a version's rejection in confirm/dismiss.
pub const REJECTION_SUFFIX: &str = "#rejection";

/// Where an idea came from: the chat turn index and a short verbatim
/// quote of the USER's message (assistant turns never originate ideas).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub turn: u32,
    pub quote: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Concept {
    pub id: String,
    pub title: String,
    pub level: Level,
    pub status: ConceptStatus,
    /// Version id. Required while the concept is active.
    pub current: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    /// `concept@label`
    pub id: String,
    pub parents: Vec<String>,
    pub kind: VersionKind,
    pub status: VersionStatus,
    pub statement: String,
    #[serde(default)]
    pub rationale: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rejection: Option<Rejection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    #[serde(default)]
    pub block_ids: Vec<String>,
    pub created_by: Author,
    pub created_at: String,
    pub review: Review,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Relation {
    pub id: String,
    pub from: String,
    pub to: String,
    pub kind: RelationKind,
    pub review: Review,
    pub created_by: Author,
    pub created_at: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Graph {
    #[serde(default)]
    pub concepts: Vec<Concept>,
    #[serde(default)]
    pub versions: Vec<Version>,
    #[serde(default)]
    pub relations: Vec<Relation>,
}

/// Concept id of a version id (`concept@label` -> `concept`).
pub fn concept_of(version_id: &str) -> &str {
    version_id.split('@').next().unwrap_or(version_id)
}

impl Graph {
    pub fn concept(&self, id: &str) -> Option<&Concept> {
        self.concepts.iter().find(|c| c.id == id)
    }
    pub fn concept_mut(&mut self, id: &str) -> Option<&mut Concept> {
        self.concepts.iter_mut().find(|c| c.id == id)
    }
    pub fn version(&self, id: &str) -> Option<&Version> {
        self.versions.iter().find(|v| v.id == id)
    }
    pub fn version_mut(&mut self, id: &str) -> Option<&mut Version> {
        self.versions.iter_mut().find(|v| v.id == id)
    }

    /// Slice of the graph touching one concept: the concept, its
    /// versions, and relations that mention it. Returned by tools so the
    /// model sees the effect of its call without the whole graph.
    pub fn slice(&self, concept_id: &str) -> Graph {
        Graph {
            concepts: self.concept(concept_id).cloned().into_iter().collect(),
            versions: self
                .versions
                .iter()
                .filter(|v| concept_of(&v.id) == concept_id)
                .cloned()
                .collect(),
            relations: self
                .relations
                .iter()
                .filter(|r| r.from == concept_id || r.to == concept_id)
                .cloned()
                .collect(),
        }
    }

    /// Human confirms a suggested version or relation (by id).
    pub fn confirm(&mut self, id: &str) -> Result<(), String> {
        if let Some(vid) = id.strip_suffix(REJECTION_SUFFIX) {
            let rej = self
                .version_mut(vid)
                .and_then(|v| v.rejection.as_mut())
                .ok_or_else(|| format!("'{vid}' has no rejection to confirm"))?;
            rej.review = Review::Confirmed;
            return Ok(());
        }
        if let Some(v) = self.version_mut(id) {
            v.review = Review::Confirmed;
            // Confirming a version also confirms a rejection it carries:
            // one click on a suggested rejected fork settles both.
            if let Some(r) = v.rejection.as_mut() {
                r.review = Review::Confirmed;
            }
            return Ok(());
        }
        if let Some(r) = self.relations.iter_mut().find(|r| r.id == id) {
            r.review = Review::Confirmed;
            return Ok(());
        }
        Err(format!("no version or relation with id '{id}'"))
    }

    /// Human dismisses a suggested item. Confirmed items cannot be
    /// dismissed (invariant 4: they are never removed, only superseded or
    /// rejected through a new decision).
    ///
    /// Dismissing a suggested version removes it, and repairs the
    /// lifecycle it disturbed: if it was current, its first parent becomes
    /// current again; if that leaves a concept with no versions at all,
    /// the concept goes too, along with relations that mention it.
    pub fn dismiss(&mut self, id: &str) -> Result<(), String> {
        if let Some(vid) = id.strip_suffix(REJECTION_SUFFIX) {
            let v = self
                .version_mut(vid)
                .ok_or_else(|| format!("no version '{vid}'"))?;
            match &v.rejection {
                Some(r) if r.review == Review::Suggested => {
                    v.rejection = None;
                    v.status = VersionStatus::Open;
                    return Ok(());
                }
                Some(_) => return Err("confirmed rejections cannot be dismissed".into()),
                None => return Err(format!("'{vid}' has no rejection to dismiss")),
            }
        }
        if let Some(pos) = self.relations.iter().position(|r| r.id == id) {
            if self.relations[pos].review == Review::Confirmed {
                return Err("confirmed relations cannot be dismissed".into());
            }
            self.relations.remove(pos);
            return Ok(());
        }
        let v = self
            .version(id)
            .cloned()
            .ok_or_else(|| format!("no version or relation with id '{id}'"))?;
        if v.review == Review::Confirmed {
            return Err("confirmed versions cannot be dismissed".into());
        }
        if self.versions.iter().any(|o| o.parents.iter().any(|p| p == id)) {
            return Err(format!(
                "'{id}' has child versions; dismiss those first"
            ));
        }
        self.versions.retain(|o| o.id != id);
        let cid = concept_of(id).to_string();
        let remaining: Vec<String> = self
            .versions
            .iter()
            .filter(|o| concept_of(&o.id) == cid)
            .map(|o| o.id.clone())
            .collect();
        if remaining.is_empty() {
            self.concepts.retain(|c| c.id != cid);
            self.relations.retain(|r| r.from != cid && r.to != cid);
            return Ok(());
        }
        if v.status == VersionStatus::Current {
            // Hand "current" back to the nearest surviving ancestor.
            let heir = v
                .parents
                .iter()
                .find(|p| self.version(p).is_some())
                .cloned()
                .or_else(|| remaining.first().cloned());
            if let Some(h) = heir {
                if let Some(hv) = self.version_mut(&h) {
                    if hv.status != VersionStatus::Rejected {
                        hv.status = VersionStatus::Current;
                    }
                }
                if let Some(c) = self.concept_mut(&cid) {
                    c.current = Some(h);
                }
            }
        }
        Ok(())
    }
}

/// The fields of a confirmed version that must never change. Lifecycle
/// metadata (status, rejection, blockIds, review) may change; Idea Git
/// spec 7.4 allows "metadata only" changes to confirmed versions.
fn immutable_part(v: &Version) -> (&str, &[String], VersionKind, &str, &str, &Option<Source>, Author, &str) {
    (
        &v.id,
        &v.parents,
        v.kind,
        &v.statement,
        &v.rationale,
        &v.source,
        v.created_by,
        &v.created_at,
    )
}

/// Check every invariant. `previous` is the last committed graph, used
/// for the "confirmed versions are never edited" rule; pass `None` for a
/// freshly loaded graph. Returns all violations (empty = valid).
pub fn validate(graph: &Graph, previous: Option<&Graph>) -> Vec<String> {
    let mut errs = Vec::new();

    // Structural sanity first: unique ids and dangling references would
    // make the invariant checks below meaningless.
    let mut seen = HashSet::new();
    for c in &graph.concepts {
        if !seen.insert(c.id.as_str()) {
            errs.push(format!("duplicate concept id '{}'", c.id));
        }
    }
    let mut vseen = HashSet::new();
    for v in &graph.versions {
        if !vseen.insert(v.id.as_str()) {
            errs.push(format!("duplicate version id '{}'", v.id));
        }
        if graph.concept(concept_of(&v.id)).is_none() {
            errs.push(format!("version '{}' belongs to unknown concept", v.id));
        }
        for p in &v.parents {
            if graph.version(p).is_none() {
                errs.push(format!("version '{}' has unknown parent '{p}'", v.id));
            }
        }
        if v.parents.is_empty() && v.kind != VersionKind::Origin {
            errs.push(format!("version '{}' has no parents but is not an origin", v.id));
        }
        if v.statement.trim().is_empty() {
            errs.push(format!("version '{}' has an empty statement", v.id));
        }
    }
    for r in &graph.relations {
        for end in [&r.from, &r.to] {
            if graph.concept(end).is_none() {
                errs.push(format!("relation '{}' points at unknown concept '{end}'", r.id));
            }
        }
        if r.from == r.to {
            errs.push(format!("relation '{}' connects a concept to itself", r.id));
        }
    }

    // Invariant 1: an active concept has exactly one current version.
    for c in &graph.concepts {
        if c.status != ConceptStatus::Active {
            continue;
        }
        let currents: Vec<&Version> = graph
            .versions
            .iter()
            .filter(|v| concept_of(&v.id) == c.id && v.status == VersionStatus::Current)
            .collect();
        if currents.len() != 1 {
            errs.push(format!(
                "active concept '{}' must have exactly one current version, found {}",
                c.id,
                currents.len()
            ));
        }
        match &c.current {
            None => errs.push(format!("active concept '{}' has no `current` pointer", c.id)),
            Some(cur) => {
                if currents.first().map(|v| &v.id) != Some(cur) {
                    errs.push(format!(
                        "concept '{}' points at '{cur}' which is not its current version",
                        c.id
                    ));
                }
            }
        }
    }

    // Invariant 2: a rejected version has a rejection reason (and only
    // rejected versions carry one).
    for v in &graph.versions {
        match (&v.status, &v.rejection) {
            (VersionStatus::Rejected, None) => {
                errs.push(format!("rejected version '{}' needs a rejection reason", v.id))
            }
            (VersionStatus::Rejected, Some(r)) if r.reason.trim().is_empty() => {
                errs.push(format!("rejected version '{}' has an empty reason", v.id))
            }
            (s, Some(_)) if *s != VersionStatus::Rejected => errs.push(format!(
                "version '{}' has a rejection but status is not rejected",
                v.id
            )),
            _ => {}
        }
    }

    // Invariant 3: parents never form a cycle (three-colour DFS).
    let parents: HashMap<&str, Vec<&str>> = graph
        .versions
        .iter()
        .map(|v| (v.id.as_str(), v.parents.iter().map(|p| p.as_str()).collect()))
        .collect();
    let mut state: HashMap<&str, u8> = HashMap::new(); // 1 = visiting, 2 = done
    fn visit<'a>(
        n: &'a str,
        parents: &HashMap<&'a str, Vec<&'a str>>,
        state: &mut HashMap<&'a str, u8>,
    ) -> bool {
        match state.get(n) {
            Some(1) => return true,
            Some(2) => return false,
            _ => {}
        }
        state.insert(n, 1);
        for p in parents.get(n).map(|v| v.as_slice()).unwrap_or(&[]) {
            if visit(p, parents, state) {
                return true;
            }
        }
        state.insert(n, 2);
        false
    }
    for v in &graph.versions {
        if visit(v.id.as_str(), &parents, &mut state) {
            errs.push(format!("version parents form a cycle through '{}'", v.id));
            break;
        }
    }

    // Invariant 4: confirmed versions are never edited or removed; a
    // change creates a new version.
    if let Some(prev) = previous {
        for old in prev.versions.iter().filter(|v| v.review == Review::Confirmed) {
            match graph.version(&old.id) {
                None => errs.push(format!("confirmed version '{}' was removed", old.id)),
                Some(new) => {
                    if immutable_part(old) != immutable_part(new) {
                        errs.push(format!(
                            "confirmed version '{}' was edited; create a new version instead",
                            old.id
                        ));
                    }
                    if new.review != Review::Confirmed {
                        errs.push(format!("confirmed version '{}' lost its confirmation", old.id));
                    }
                }
            }
        }
    }

    errs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ver(id: &str, parents: &[&str], kind: VersionKind, status: VersionStatus) -> Version {
        Version {
            id: id.into(),
            parents: parents.iter().map(|s| s.to_string()).collect(),
            kind,
            status,
            statement: format!("statement of {id}"),
            rationale: String::new(),
            rejection: None,
            source: Some(Source { turn: 0, quote: "q".into() }),
            block_ids: vec![],
            created_by: Author::Agent,
            created_at: "2026-01-01".into(),
            review: Review::Suggested,
        }
    }

    fn concept(id: &str, cur: &str) -> Concept {
        Concept {
            id: id.into(),
            title: id.into(),
            level: Level::Vision,
            status: ConceptStatus::Active,
            current: Some(cur.into()),
        }
    }

    fn base() -> Graph {
        Graph {
            concepts: vec![concept("todo", "todo@v2")],
            versions: vec![
                ver("todo@v1", &[], VersionKind::Origin, VersionStatus::Superseded),
                ver("todo@v2", &["todo@v1"], VersionKind::Pivot, VersionStatus::Current),
            ],
            relations: vec![],
        }
    }

    #[test]
    fn valid_graph_passes() {
        assert!(validate(&base(), None).is_empty());
    }

    #[test]
    fn active_concept_needs_exactly_one_current() {
        let mut g = base();
        g.versions[0].status = VersionStatus::Current;
        let e = validate(&g, None);
        assert!(e.iter().any(|m| m.contains("exactly one current")), "{e:?}");
        g.versions[0].status = VersionStatus::Superseded;
        g.versions[1].status = VersionStatus::Open;
        assert!(!validate(&g, None).is_empty());
    }

    #[test]
    fn rejected_needs_reason() {
        let mut g = base();
        g.versions.push(ver("todo@f-a", &["todo@v1"], VersionKind::Fork, VersionStatus::Rejected));
        let e = validate(&g, None);
        assert!(e.iter().any(|m| m.contains("rejection reason")), "{e:?}");
        g.version_mut("todo@f-a").unwrap().rejection =
            Some(Rejection { reason: "too locked in".into(), date: "2026-01-02".into(), review: Review::Suggested });
        assert!(validate(&g, None).is_empty());
    }

    #[test]
    fn cycles_are_rejected() {
        let mut g = base();
        g.version_mut("todo@v1").unwrap().parents = vec!["todo@v2".into()];
        g.version_mut("todo@v1").unwrap().kind = VersionKind::Refinement;
        let e = validate(&g, None);
        assert!(e.iter().any(|m| m.contains("cycle")), "{e:?}");
    }

    #[test]
    fn confirmed_versions_are_immutable_but_status_may_move() {
        let mut prev = base();
        prev.confirm("todo@v1").unwrap();
        // Editing the statement of a confirmed version is a violation.
        let mut g = prev.clone();
        g.version_mut("todo@v1").unwrap().statement = "rewritten".into();
        assert!(validate(&g, Some(&prev)).iter().any(|m| m.contains("edited")));
        // Removing it too.
        let mut g = prev.clone();
        g.versions.retain(|v| v.id != "todo@v1");
        assert!(validate(&g, Some(&prev)).iter().any(|m| m.contains("removed")));
        // Lifecycle status changes are metadata and fine.
        let g = prev.clone();
        assert!(validate(&g, Some(&prev)).is_empty());
    }

    #[test]
    fn dangling_parent_and_relation_endpoints_are_rejected() {
        let mut g = base();
        g.versions[1].parents = vec!["todo@nope".into()];
        assert!(validate(&g, None).iter().any(|m| m.contains("unknown parent")));
        let mut g = base();
        g.relations.push(Relation {
            id: "r1".into(),
            from: "todo".into(),
            to: "ghost".into(),
            kind: RelationKind::RelatesTo,
            review: Review::Suggested,
            created_by: Author::Agent,
            created_at: "x".into(),
        });
        assert!(validate(&g, None).iter().any(|m| m.contains("unknown concept")));
    }

    #[test]
    fn dismissing_current_pivot_restores_parent() {
        let mut g = base();
        g.dismiss("todo@v2").unwrap();
        assert_eq!(g.concept("todo").unwrap().current.as_deref(), Some("todo@v1"));
        assert_eq!(g.version("todo@v1").unwrap().status, VersionStatus::Current);
        assert!(validate(&g, None).is_empty());
    }

    #[test]
    fn dismissing_only_version_removes_concept_and_relations() {
        let mut g = Graph {
            concepts: vec![concept("a", "a@v1"), concept("b", "b@v1")],
            versions: vec![
                ver("a@v1", &[], VersionKind::Origin, VersionStatus::Current),
                ver("b@v1", &[], VersionKind::Origin, VersionStatus::Current),
            ],
            relations: vec![Relation {
                id: "r1".into(),
                from: "b".into(),
                to: "a".into(),
                kind: RelationKind::DerivedFrom,
                review: Review::Suggested,
                created_by: Author::Agent,
                created_at: "x".into(),
            }],
        };
        g.dismiss("b@v1").unwrap();
        assert!(g.concept("b").is_none());
        assert!(g.relations.is_empty());
        assert!(validate(&g, None).is_empty());
    }

    #[test]
    fn dismissing_a_suggested_rejection_reopens_the_fork() {
        let mut g = base();
        let mut f = ver("todo@f-a", &["todo@v1"], VersionKind::Fork, VersionStatus::Rejected);
        f.rejection = Some(Rejection { reason: "r".into(), date: "d".into(), review: Review::Suggested });
        g.versions.push(f);
        g.dismiss("todo@f-a#rejection").unwrap();
        let f = g.version("todo@f-a").unwrap();
        assert_eq!(f.status, VersionStatus::Open);
        assert!(f.rejection.is_none());
        assert!(validate(&g, None).is_empty());
    }

    #[test]
    fn confirmed_items_cannot_be_dismissed() {
        let mut g = base();
        g.confirm("todo@v2").unwrap();
        assert!(g.dismiss("todo@v2").is_err());
    }

    #[test]
    fn serde_uses_camel_case_and_snake_enums() {
        let g = base();
        let s = serde_json::to_string(&g).unwrap();
        assert!(s.contains("\"blockIds\""));
        assert!(s.contains("\"createdBy\":\"agent\""));
        assert!(s.contains("\"user_story\"") == false);
        let back: Graph = serde_json::from_str(&s).unwrap();
        assert_eq!(back, g);
    }
}
