//! Index complete JSONL lines. Cursor and text commit together.
use super::*;
use crate::{
    agents::Provider,
    chat::{self, ChatKind},
    state::{AgentProfile, Workspace},
};
use rusqlite::params;
use std::{
    fs::File,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

pub type Cancel = Arc<AtomicBool>;
#[derive(Clone, Debug)]
pub struct Source {
    pub path: PathBuf,
    pub provider: Provider,
    pub account: String,
    pub tree: String,
    pub tree_id: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct Hit {
    pub body: String,
    pub provider: String,
    pub account: String,
    pub tree: String,
    pub date: String,
    pub speaker: String,
    pub session: i64,
    #[serde(skip)]
    pub path: PathBuf,
    #[serde(skip)]
    pub stamp: Option<i64>,
}

fn files(path: &Path, depth: u8, cancel: &Cancel, visit: &mut impl FnMut(PathBuf)) {
    for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
        if cancel.load(Ordering::Acquire) {
            return;
        }
        let Ok(kind) = entry.file_type() else { continue };
        if depth > 0 && kind.is_dir() {
            files(&entry.path(), depth - 1, cancel, visit)
        } else if kind.is_file() && entry.path().extension().is_some_and(|s| s == "jsonl") {
            visit(entry.path());
        }
    }
}
/// Use explicit project metadata for closed logs. Never infer ownership by basename.
pub fn discover(workspace: &Workspace, profiles: &[AgentProfile], cancel: &Cancel) -> Vec<Source> {
    let roots: Vec<_> = std::iter::once((&workspace.path, "main", ""))
        .chain(workspace.worktrees.iter().map(|t| (&t.path, t.branch.as_str(), t.id.as_str())))
        .filter_map(|(p, n, id)| Some((p.canonicalize().ok()?, n, id)))
        .collect();
    let mut found = Vec::new();
    for p in profiles {
        let home = p.data_dir();
        let (dir, depth) = match p.provider {
            Provider::Claude => ("projects", 1),
            Provider::Codex => ("sessions", 3),
            Provider::Gemini => ("tmp", 2),
        };
        files(&home.join(dir), depth, cancel, &mut |path| {
            let cwd = if p.provider == Provider::Gemini {
                path.parent()
                    .and_then(Path::parent)
                    .and_then(|d| std::fs::read_to_string(d.join(".project_root")).ok())
                    .map(|s| PathBuf::from(s.trim()))
            } else {
                File::open(&path).ok().and_then(|f| {
                    BufReader::new(f.take(256 * 1024)).lines().take(30).map_while(Result::ok).find_map(|line| {
                        let v: Value = serde_json::from_str(&line).ok()?;
                        let field = if p.provider == Provider::Claude { &v["cwd"] } else { &v["payload"]["cwd"] };
                        Some(PathBuf::from(field.as_str()?))
                    })
                })
            };
            let Some(root) = cwd.filter(|p| p.is_absolute()).and_then(|p| p.canonicalize().ok()) else { return };
            if let Some((_, tree, tree_id)) = roots.iter().find(|(r, _, _)| r == &root) {
                found.push(Source {
                    path,
                    provider: p.provider,
                    account: p.label(),
                    tree: tree.to_string(),
                    tree_id: tree_id.to_string(),
                });
            }
        });
    }
    found
}
impl Db {
    pub fn index(&mut self, src: &Source, since: Option<i64>, cancel: &Cancel) -> Result<()> {
        let mut f = File::open(&src.path)?;

        let source = src.path.to_string_lossy();
        let mut reset = since.is_none();
        loop {
            if cancel.load(Ordering::Acquire) {
                return Ok(());
            }
            let tx = self.0.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let len = f.metadata()?.len();
            tx.execute(
                "INSERT INTO sessions(source,provider,account,tree,tree_id) VALUES(?,?,?,?,?)
                 ON CONFLICT(source) DO UPDATE SET tree_id=excluded.tree_id,tree=excluded.tree WHERE sessions.tree_id IS NULL OR sessions.tree_id=excluded.tree_id",
                params![source, src.provider.key(), src.account, src.tree,src.tree_id],
            )?;
            let (sid, mut offset, last): (i64, u64, String) = tx.query_row(
                "SELECT id,cursor,tail FROM sessions WHERE source=? AND tree_id=?",
                params![source, src.tree_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            if reset || len < offset || fingerprint(&mut f, offset)? != last {
                tx.execute("DELETE FROM messages WHERE sid=?", [sid])?;
                offset = 0;
                reset = false;
            }
            f.seek(SeekFrom::Start(offset))?;
            let mut reader = BufReader::new((&mut f).take(len.saturating_sub(offset)));
            let mut line = Vec::new();
            for _ in 0..128 {
                if cancel.load(Ordering::Acquire) {
                    return Ok(());
                }
                line.clear();
                reader.read_until(b'\n', &mut line)?;
                if line.last() != Some(&b'\n') {
                    break;
                }
                let pos = offset;
                offset += line.len() as u64;
                let Ok(v) = serde_json::from_slice::<Value>(&line) else { continue };
                let stamp = v["timestamp"].as_str().and_then(crate::usage::rfc3339_ms);
                if since.is_some_and(|t| stamp.is_none_or(|s| s < t)) {
                    continue;
                }
                let (key, items) = match src.provider {
                    Provider::Claude => (pos.to_string(), chat::parse_claude(&v)),
                    Provider::Codex => (pos.to_string(), chat::parse_codex(&v)),
                    Provider::Gemini => {
                        let Some((id, items)) = chat::parse_gemini(&v) else { continue };
                        tx.execute("DELETE FROM messages WHERE sid=? AND idx=?", params![sid, id])?;
                        (id, items)
                    }
                };
                for item in items {
                    let speaker = match item.kind {
                        ChatKind::User => "user",
                        ChatKind::Assistant => "assistant",
                        ChatKind::Tool => continue,
                    };
                    let body = clean(&item.text);
                    if !body.trim().is_empty() {
                        tx.execute("INSERT INTO messages VALUES(?,?,?,?,?)", params![body, sid, key, stamp, speaker])?;
                    }
                }
            }
            drop(reader);
            tx.execute(
                "UPDATE sessions SET cursor=?,tail=? WHERE id=?",
                params![offset, fingerprint(&mut f, offset)?, sid],
            )?;
            if cancel.load(Ordering::Acquire) {
                return Ok(());
            }
            tx.commit()?;
            if offset >= len || line.last() != Some(&b'\n') {
                break;
            }
        }
        Ok(())
    }
    pub fn search(&self, query: &str, page: usize) -> Result<Vec<Hit>> {
        self.search_tree(query, page, None)
    }
    pub fn search_tree(&self, query: &str, page: usize, tree_id: Option<&str>) -> Result<Vec<Hit>> {
        let mut words = vec![];
        let mut filters = [("agent", ""), ("account", ""), ("tree", ""), ("date", "")];
        for word in query.split_whitespace() {
            if let Some((k, v)) = word.split_once(':') {
                if let Some(pair) = filters.iter_mut().find(|p| p.0 == k) {
                    pair.1 = v;
                    continue;
                }
            }
            words.push(format!("\"{}\"", word.replace('"', "\"\"")));
        }
        let mut sql = String::from(
            "SELECT m.body,s.provider,s.account,s.tree,coalesce(date(m.stamp/1000,'unixepoch'),''),
                    m.speaker,s.id,s.source,m.stamp
             FROM messages m JOIN sessions s ON m.sid=s.id
             WHERE (?7 IS NULL OR s.tree_id=?7) AND s.provider LIKE ?1 AND s.account LIKE ?2 AND s.tree LIKE ?3
             AND coalesce(date(m.stamp/1000,'unixepoch'),'') LIKE ?4",
        );
        if !words.is_empty() {
            sql.push_str(" AND messages MATCH ?5");
        }
        sql.push_str(" ORDER BY m.stamp DESC,m.rowid DESC LIMIT 25 OFFSET ?6");
        let mut stmt = self.0.prepare(&sql)?;
        let [a, b, c, d] = filters.map(|(_, v)| format!("%{v}%"));
        let hits = stmt.query_map(params![a, b, c, d, words.join(" AND "), page * 25, tree_id], |r| {
            Ok(Hit {
                body: r.get(0)?,
                provider: r.get(1)?,
                account: r.get(2)?,
                tree: r.get(3)?,
                date: r.get(4)?,
                speaker: r.get(5)?,
                session: r.get(6)?,
                path: PathBuf::from(r.get::<_, String>(7)?),
                stamp: r.get(8)?,
            })
        })?;
        Ok(hits.collect::<rusqlite::Result<_>>()?)
    }
}
fn fingerprint(f: &mut File, offset: u64) -> Result<String> {
    use sha2::{Digest, Sha256};
    if offset == 0 {
        return Ok(String::new());
    }
    let mut tail = vec![0; offset.min(256) as usize];
    f.seek(SeekFrom::Start(offset - tail.len() as u64))?;
    f.read_exact(&mut tail)?;
    Ok(format!("{:x}", Sha256::digest(tail)))
}
