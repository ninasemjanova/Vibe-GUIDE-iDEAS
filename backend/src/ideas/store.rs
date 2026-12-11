//! Per-project persistence for the idea graph.
//!
//! Choice: one SQLite table in the EXISTING app database (same
//! `APP_DB_PATH` the conversation store uses), holding the whole graph as
//! a JSON document per (guest cookie, project). The graph is small, every
//! mutation re-validates the whole thing anyway, and the shape is still
//! changing, so a document avoids a migration per tweak. Opening a second
//! connection to the same file is fine for SQLite.
//!
//! All writes go through [`IdeaStore::mutate`], which loads the latest
//! graph, applies a closure, and saves only if the closure succeeds, all
//! under one lock. That keeps an agent tool call and a user clicking
//! Confirm from overwriting each other.

use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::Arc;
use tokio::sync::Mutex;

use super::model::Graph;

#[derive(Clone)]
pub struct IdeaStore {
    conn: Arc<Mutex<Connection>>,
}

impl IdeaStore {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)
            .with_context(|| format!("opening sqlite db at {path:?}"))?;
        Self::from_conn(conn)
    }

    fn from_conn(conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS idea_graphs (
                 cookie      TEXT    NOT NULL,
                 project     TEXT    NOT NULL,
                 graph_json  TEXT    NOT NULL,
                 updated_at  INTEGER NOT NULL,
                 PRIMARY KEY (cookie, project)
             );",
        )?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    #[cfg(test)]
    pub fn in_memory() -> Self {
        Self::from_conn(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn load(conn: &Connection, cookie: &str, project: &str) -> Result<Graph> {
        let json: Option<String> = conn
            .query_row(
                "SELECT graph_json FROM idea_graphs WHERE cookie = ?1 AND project = ?2",
                params![cookie, project],
                |r| r.get(0),
            )
            .optional()?;
        Ok(match json {
            Some(j) => serde_json::from_str(&j).context("stored idea graph is corrupt")?,
            None => Graph::default(),
        })
    }

    pub async fn get(&self, cookie: &str, project: &str) -> Result<Graph> {
        let conn = self.conn.lock().await;
        Self::load(&conn, cookie, project)
    }

    /// Load, apply `f`, and save the new graph if `f` returns one.
    /// `f` gets the latest committed graph and returns the new graph plus
    /// a value for the caller. On `Err` nothing is written.
    pub async fn mutate<T>(
        &self,
        cookie: &str,
        project: &str,
        f: impl FnOnce(&Graph) -> Result<(Graph, T), String>,
    ) -> Result<Result<(Graph, T), String>> {
        let conn = self.conn.lock().await;
        let current = Self::load(&conn, cookie, project)?;
        match f(&current) {
            Err(e) => Ok(Err(e)),
            Ok((next, out)) => {
                if next != current {
                    conn.execute(
                        "INSERT INTO idea_graphs (cookie, project, graph_json, updated_at)
                         VALUES (?1, ?2, ?3, ?4)
                         ON CONFLICT(cookie, project) DO UPDATE SET
                             graph_json = excluded.graph_json,
                             updated_at = excluded.updated_at",
                        params![
                            cookie,
                            project,
                            serde_json::to_string(&next)?,
                            chrono::Utc::now().timestamp_millis()
                        ],
                    )?;
                }
                Ok(Ok((next, out)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ideas::model::*;

    #[tokio::test]
    async fn empty_then_roundtrip_and_isolation() {
        let s = IdeaStore::in_memory();
        assert_eq!(s.get("c", "p").await.unwrap(), Graph::default());
        let r = s
            .mutate("c", "p", |g| {
                let mut n = g.clone();
                n.concepts.push(Concept {
                    id: "a".into(),
                    title: "A".into(),
                    level: Level::Vision,
                    status: ConceptStatus::Parked,
                    current: None,
                });
                Ok((n, ()))
            })
            .await
            .unwrap();
        assert!(r.is_ok());
        assert_eq!(s.get("c", "p").await.unwrap().concepts.len(), 1);
        // Other cookie / other project see nothing.
        assert!(s.get("other", "p").await.unwrap().concepts.is_empty());
        assert!(s.get("c", "q").await.unwrap().concepts.is_empty());
    }

    #[tokio::test]
    async fn failed_closure_writes_nothing() {
        let s = IdeaStore::in_memory();
        let r = s
            .mutate::<()>("c", "p", |_| Err("nope".into()))
            .await
            .unwrap();
        assert_eq!(r.unwrap_err(), "nope");
        assert!(s.get("c", "p").await.unwrap().concepts.is_empty());
    }
}
