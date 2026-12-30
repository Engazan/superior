//! Local, opt-in project data. Never use a workspace path supplied by the CLI.
pub mod checkpoints;
mod context;
pub mod history;
mod library;
use anyhow::{ensure, Result};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Options {
    pub since: Option<i64>,
    pub memory: bool,
    pub handoff: bool,
    pub checkpoints: checkpoints::Policy,
    pub skills: bool,
}
impl Options {
    pub fn enabled(self, feature: &str) -> bool {
        match feature {
            "history" => self.since.is_some(),
            "memory" => self.memory,
            "context" | "handoff" => self.handoff,
            "skills" => self.skills,
            _ => false,
        }
    }
}
pub fn clean(text: &str) -> String {
    static SECRET: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r#"(?i)-----BEGIN [^-\n]*PRIVATE KEY-----[\s\S]*?(?:-----END [^-\n]*PRIVATE KEY-----|\z)|\b(?:bearer\s+|[\w-]*(?:api[_-]?key|token|password|passwd|secret|authorization)["']?\s*[:=]\s*(?:bearer\s+)?)(?:"[^"\n]*"|'[^'\n]*'|[^\s,;]+)|\b(?:sk-|gh[pousr]_|github_pat_|glpat-|xox[baprs]-|AKIA)[a-z0-9_-]{10,}|\w+://[^\s/]+:[^\s/]+@"#).unwrap()
    });
    SECRET.replace_all(text, "[redacted]").into_owned()
}
pub fn clip(text: &str, n: usize) -> &str {
    &text[..text.floor_char_boundary(n.min(text.len()))]
}

pub struct Db(Connection);
impl Db {
    pub fn open(id: &str) -> Result<Self> {
        ensure!(
            !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
            "Invalid project ID"
        );
        let dir = crate::state::app_dir().join("intelligence");
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&dir)?;
        Self::init(Connection::open(dir.join(format!("{id}.sqlite3")))?)
    }
    fn init(c: Connection) -> Result<Self> {
        c.busy_timeout(std::time::Duration::from_millis(150))?;
        c.execute_batch("PRAGMA secure_delete=ON; PRAGMA foreign_keys=ON;")?;
        let version = c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?;
        ensure!(version <= 2, "This project database needs a newer Superior version");
        if version == 0 {
            c.execute_batch("BEGIN IMMEDIATE")?;
            // Another indexer can finish initialisation while this connection waits.
            if c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? == 0 {
                c.execute_batch("CREATE TABLE IF NOT EXISTS sessions(id INTEGER PRIMARY KEY, source TEXT UNIQUE, provider TEXT, account TEXT, tree TEXT,cursor INTEGER DEFAULT 0,tail TEXT DEFAULT '');
            CREATE VIRTUAL TABLE IF NOT EXISTS messages USING fts5(body,sid UNINDEXED,idx UNINDEXED,stamp UNINDEXED,speaker UNINDEXED);
            CREATE TABLE IF NOT EXISTS entries(id INTEGER PRIMARY KEY,kind TEXT,title TEXT,category TEXT,body TEXT,source TEXT,stamp INTEGER,status TEXT,revision INTEGER,base INTEGER);
            CREATE TABLE IF NOT EXISTS tasks(pane TEXT PRIMARY KEY,task TEXT);
            CREATE TABLE IF NOT EXISTS context(task TEXT PRIMARY KEY,data TEXT);
            PRAGMA user_version=1;")?;
            }
            c.execute_batch("COMMIT")?;
        }
        if version < 2 {
            checkpoints::migrate(&c)?;
        }
        Ok(Self(c))
    }
    pub fn clear(&mut self, feature: &str) -> Result<()> {
        match feature {
            "history" => self.0.execute_batch(
                "BEGIN; DELETE FROM messages; INSERT INTO messages(messages) VALUES('optimize');
                 DELETE FROM sessions; COMMIT;",
            )?,
            "context" => self.0.execute_batch("BEGIN; DELETE FROM tasks; DELETE FROM context; DELETE FROM checkpoints; DELETE FROM handoff_tasks; DELETE FROM offers; COMMIT;")?,
            "memory" | "skills" => {
                self.0.execute("DELETE FROM entries WHERE kind=?", [feature])?;
            }
            _ => anyhow::bail!("Unknown feature"),
        }
        Ok(())
    }
    pub fn request(&mut self, opts: Options, pane: &str, feature: &str, action: &str, data: &Value) -> Result<Value> {
        ensure!(opts.enabled(feature), "Feature disabled for this project");
        match (feature, action) {
            ("history", "search") => {
                let mut hits = self.search(data.as_str().unwrap_or_default(), 0)?;
                for h in &mut hits {
                    h.body.truncate(h.body.floor_char_boundary(8192.min(h.body.len())));
                }
                Ok(json!(hits))
            }
            ("memory" | "skills", "propose") => {
                let entry = serde_json::from_value(data.clone())?;
                Ok(json!({"pending":self.propose(feature,entry,pane)?}))
            }
            ("memory" | "skills", "list") | ("memory", "search") | ("skills", "get") => {
                let arg = data.as_str().unwrap_or_default();
                let mut entries = self.list(feature, "approved")?;
                if action == "get" {
                    let id = arg.parse::<i64>()?;
                    return Ok(json!(entries
                        .into_iter()
                        .find(|e| e.id == id)
                        .ok_or_else(|| anyhow::anyhow!("No approved skill"))?));
                }
                if action == "search" {
                    entries.retain(|e| e.matches(arg));
                }
                if feature == "skills" {
                    for e in &mut entries {
                        e.body = clip(&e.body, 200).into();
                    }
                }
                Ok(json!(entries.into_iter().take(100).collect::<Vec<_>>()))
            }
            ("context", "update") => self.update(pane, data),
            ("context", "get") => self.context(pane),
            _ => anyhow::bail!("Unknown operation"),
        }
    }
}
pub use library::Entry;
impl Db {
    pub fn exists(id: &str) -> bool {
        crate::state::app_dir().join("intelligence").join(format!("{id}.sqlite3")).is_file()
    }
}
pub fn date(ms: i64) -> String {
    let (year, month, day) = crate::chat::civil(ms.div_euclid(86400000));
    format!("{year:04}-{month:02}-{day:02}")
}
#[cfg(test)]
mod tests;
