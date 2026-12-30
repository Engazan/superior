//! Project-local task ownership and immutable checkpoints. The empty tree ID
//! denotes the project's main checkout. Branch names are never identifiers.
use super::*;
use crate::{git, state::Target, usage::now_ms};
use rusqlite::{params, OptionalExtension};
use std::path::Path;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Policy {
    pub periodic: bool,
    pub before_limit: bool,
    pub before_close: bool,
    pub after_step: bool,
    pub interval: u32,
    pub verify: bool,
    pub cross: bool,
    pub days: u32,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            periodic: false,
            before_limit: false,
            before_close: false,
            after_step: false,
            interval: 15,
            verify: true,
            cross: false,
            days: 14,
        }
    }
}
pub(super) fn migrate(c: &Connection) -> Result<()> {
    c.execute_batch("BEGIN IMMEDIATE")?;
    if c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? < 2 {
        c.execute_batch("ALTER TABLE sessions ADD COLUMN tree_id TEXT;
        CREATE TABLE handoff_tasks(id TEXT PRIMARY KEY, tree TEXT NOT NULL, owner TEXT NOT NULL, name TEXT NOT NULL, state TEXT NOT NULL DEFAULT 'in_progress', seq INTEGER NOT NULL DEFAULT 0);
        CREATE TABLE checkpoints(id TEXT PRIMARY KEY,task TEXT NOT NULL,seq INTEGER NOT NULL,stamp INTEGER NOT NULL,archived INTEGER NOT NULL DEFAULT 0, meta TEXT NOT NULL,body TEXT NOT NULL,notes TEXT NOT NULL,git TEXT NOT NULL, UNIQUE(task,seq));
        CREATE INDEX checkpoint_age ON checkpoints(stamp);
        CREATE TABLE offers(recipient TEXT PRIMARY KEY, checkpoint TEXT NOT NULL, sender TEXT NOT NULL, accepted INTEGER NOT NULL DEFAULT 0);
        PRAGMA user_version=2;")?;
    }
    c.execute_batch("COMMIT")?;
    Ok(())
}
pub fn tree(t: &Target) -> &str {
    t.worktree.as_deref().unwrap_or("")
}
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct GitState {
    pub branch: Option<String>,
    pub head: Option<String>,
    pub status: String,
    pub stat: String,
    pub fingerprint: String,
    #[serde(default)]
    pub files: std::collections::BTreeMap<String, String>,
}
impl GitState {
    pub fn read(cwd: &Path) -> Self {
        use sha2::{Digest, Sha256};
        let run = |args: &[&str]| git::run(cwd, args).unwrap_or_default();
        let head = git::run(cwd, &["rev-parse", "--verify", "HEAD"]).ok().map(|s| s.trim().to_owned());
        let status = run(&["status", "--short", "--untracked-files=all"]);
        let mut args = vec!["diff", "--no-ext-diff", "--no-textconv", "--stat"];
        if head.is_some() {
            args.push("HEAD");
        }
        let stat = run(&args);
        args[3] = "--full-index";
        // Keep only file identities and digests, never patch contents.
        let mut files = std::collections::BTreeMap::new();
        let mut digest = Sha256::new();
        for patch in run(&args).split("\ndiff --git ").filter(|s| !s.is_empty()) {
            let label = patch.lines().next().unwrap_or("").trim_start_matches("diff --git ");
            let label = label.split_once(" b/").map_or(label, |(_, name)| name);
            digest.update(patch.as_bytes());
            if files.len() < 2048 {
                files.insert(clean(label), format!("{:x}", Sha256::digest(patch.as_bytes())));
            }
        }
        let fingerprint = format!("{:x}", digest.finalize());
        Self {
            branch: git::read_branch(cwd),
            head,
            status: clip(&clean(&status), 8192).into(),
            stat: clip(&clean(&stat), 8192).into(),
            fingerprint,
            files,
        }
    }
    pub fn check(&self, current: &Self) -> Value {
        let paths = self
            .files
            .keys()
            .chain(current.files.keys())
            .filter(|k| self.files.get(*k) != current.files.get(*k))
            .collect::<std::collections::BTreeSet<_>>();
        let summary = |s: &Self| json!({"branch":s.branch,"head":s.head,"status":s.status,"stat":s.stat});
        json!({"changed_tracked_files":paths,"branch_changed":self.branch!=current.branch,"head_changed":self.head!=current.head,
            "working_changes_differ":self.fingerprint!=current.fingerprint||self.status!=current.status,
            "git_available":current.branch.is_some()||current.head.is_some(),"saved":summary(self),"current":summary(current)})
    }
}
#[derive(Debug)]
pub struct Snapshot {
    pub target: Target,
    pub pane: String,
    pub agent: String,
    pub account: String,
    pub role: Option<String>,
    pub original: String,
    pub body: String,
    pub git: GitState,
    pub reason: String,
}
impl Db {
    pub fn prune_handoffs(&self, days: u32) -> Result<()> {
        let cutoff = now_ms() - i64::from(days.clamp(1, 3650)) * 86_400_000;
        self.0.execute("DELETE FROM checkpoints WHERE stamp<?", [cutoff])?;
        self.0.execute("DELETE FROM offers WHERE checkpoint NOT IN (SELECT id FROM checkpoints)", [])?;
        Ok(())
    }
    pub fn ensure_writer(&self, pane: &str) -> Result<()> {
        let task = self.task(pane)?;
        let blocked: bool = self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM handoff_tasks WHERE id=? AND (owner!=? OR state!='in_progress'))",
            params![task, pane],
            |r| r.get(0),
        )?;
        ensure!(!blocked, "This task is completed or now belongs to another pane.");
        Ok(())
    }
    pub fn pending_offer(&self, pane: &str) -> Result<Option<String>> {
        Ok(self
            .0
            .query_row("SELECT checkpoint FROM offers WHERE recipient=? AND accepted=0", [pane], |r| r.get(0))
            .optional()?)
    }
    pub fn checkpoint(&self, s: &Snapshot, name: Option<&str>, automatic: bool) -> Result<Option<Value>> {
        let tx = self.0.unchecked_transaction()?;
        self.ensure_writer(&s.pane)?;
        let task = self.task(&s.pane)?;
        // The sender's end-of-turn or close notification must not invalidate
        // the checkpoint that the recipient is about to acknowledge.
        if automatic
            && tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM offers WHERE (recipient=?1 OR sender=?1) AND accepted=0)",
                [&s.pane],
                |r| r.get::<_, bool>(0),
            )?
        {
            return Ok(None);
        }
        ensure!(self.pending_offer(&s.pane)?.is_none(), "Resume the pending handoff first.");
        self.start_task(&s.pane, &s.original)?;
        let context = self.context(&s.pane)?;
        let default = context["original"].as_str().filter(|s| !s.is_empty()).unwrap_or("Untitled task");
        let title = clean(clip(name.unwrap_or(default).lines().next().unwrap_or_default().trim(), 120));
        if name.is_some() {
            ensure!(!title.is_empty(), "Give the task a name");
        }
        tx.execute(
            "INSERT OR IGNORE INTO handoff_tasks(id,tree,owner,name) VALUES(?,?,?,?)",
            params![task, tree(&s.target), s.pane, title],
        )?;
        let (stored, mut label, n): (String, String, i64) =
            tx.query_row("SELECT tree,name,seq FROM handoff_tasks WHERE id=?", [&task], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?;
        ensure!(stored == tree(&s.target), "Worktree mismatch");
        if name.is_some() {
            label = title;
        }
        let previous: Option<(String, String, String, String)> = tx
            .query_row(
                "SELECT id,body,notes,git FROM checkpoints WHERE task=? ORDER BY seq DESC LIMIT 1",
                [&task],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let body = clean(&s.body);
        let notes = context.to_string();
        let git = serde_json::to_string(&s.git)?;
        if automatic && previous.as_ref().is_some_and(|(_, b, c, g)| *b == body && *c == notes && *g == git) {
            return Ok(None);
        }
        let id = format!("hf_{}", uuid::Uuid::new_v4().simple());
        let stamp = now_ms();
        let meta = json!({"handoff_id":id,"task_id":task,"workspace_id":s.target.workspace,"worktree_id":s.target.worktree,
            "pane":s.pane,"branch":s.git.branch,"git_head":s.git.head,"agent":s.agent,"account":s.account,"role":s.role,
            "checkpoint":n+1,"previous_handoff":previous.map(|p|p.0),"created_at":stamp,"reason":s.reason});
        // An explicitly newer checkpoint supersedes a pending transfer.
        tx.execute("DELETE FROM offers WHERE sender=? AND accepted=0", [&s.pane])?;
        tx.execute("UPDATE handoff_tasks SET seq=seq+1,name=? WHERE id=?", params![label, task])?;
        tx.execute(
            "INSERT INTO checkpoints(id,task,seq,stamp,meta,body,notes,git) VALUES(?,?,?,?,?,?,?,?)",
            params![id, task, n + 1, stamp, meta.to_string(), body, notes, git],
        )?;
        tx.commit()?;
        Ok(Some(self.load(&id, &s.target, false)?))
    }
    pub fn load(&self, id: &str, t: &Target, cross: bool) -> Result<Value> {
        let row=self.0.query_row("SELECT h.tree,h.name,h.state,c.archived,c.meta,c.body,c.notes,c.git FROM checkpoints c JOIN handoff_tasks h ON h.id=c.task WHERE c.id=?",[id],|r|{
            Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,bool>(3)?,r.get::<_,String>(4)?,r.get::<_,String>(5)?,r.get::<_,String>(6)?,r.get::<_,String>(7)?))
        }).optional()?.ok_or_else(||anyhow::anyhow!("Unknown or expired handoff."))?;
        ensure!(cross || row.0 == tree(t), "This handoff belongs to another worktree.");
        let mut v: Value = serde_json::from_str(&row.4)?;
        ensure!(v["workspace_id"] == t.workspace, "Project mismatch");
        v["name"] = json!(row.1);
        v["status"] = json!(row.2);
        v["archived"] = json!(row.3);
        v["body"] = json!(row.5);
        v["context"] = serde_json::from_str(&row.6)?;
        v["git"] = serde_json::from_str(&row.7)?;
        Ok(v)
    }
    pub fn list_handoffs(&self, t: &Target, all: bool, history: Option<&str>) -> Result<Vec<Value>> {
        let mut stmt=self.0.prepare("SELECT c.meta,h.name,h.state,c.archived FROM checkpoints c JOIN handoff_tasks h ON h.id=c.task
            WHERE (?1 OR h.tree=?2) AND ((?3 IS NOT NULL AND h.id=?3) OR (?3 IS NULL AND c.archived=0 AND c.seq=(SELECT max(seq) FROM checkpoints WHERE task=h.id AND archived=0))) ORDER BY c.stamp DESC,c.rowid DESC")?;
        let rows = stmt.query_map(params![all, tree(t), history], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, bool>(3)?))
        })?;
        let mut out = vec![];
        for r in rows {
            let (meta, name, state, archived) = r?;
            let mut v: Value = serde_json::from_str(&meta)?;
            v["name"] = json!(name);
            v["status"] = json!(state);
            v["archived"] = json!(archived);
            out.push(v);
        }
        Ok(out)
    }
    pub fn status(&self, t: &Target, pane: &str) -> Result<Value> {
        let task = self.task(pane)?;
        let current: Option<(String, String, String)> = self
            .0
            .query_row(
                "SELECT name,state,owner FROM handoff_tasks WHERE id=? AND tree=?",
                params![task, tree(t)],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let mut v = json!({"workspace_id":t.workspace,"worktree_id":t.worktree,"pane":pane,"task_id":task,"status":"unassigned"});
        if let Some((name, state, owner)) = current {
            v["name"] = json!(name);
            v["status"] = json!(state);
            v["owner"] = json!(owner);
        }
        let mut offers =
            self.0.prepare("SELECT checkpoint,recipient,accepted FROM offers WHERE sender=?1 OR recipient=?1")?;
        let transfers=offers.query_map([pane],|r|Ok(json!({"handoff_id":r.get::<_,String>(0)?,"recipient":r.get::<_,String>(1)?,"accepted":r.get::<_,bool>(2)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        v["transfers"] = json!(transfers);
        Ok(v)
    }
    pub fn latest(&self, t: &Target, pane: &str) -> Result<Value> {
        let status = self.status(t, pane)?;
        if let Some(id) = self.pending_offer(pane)? {
            return self.load(&id, t, false);
        }
        let mut choices = self.list_handoffs(t, false, None)?;
        let context = self.context(pane)?;
        let assigned = context["task"] != pane
            || context.as_object().is_some_and(|o| o.keys().any(|key| !matches!(key.as_str(), "task" | "original")));
        if status["status"] != "unassigned" || assigned {
            choices.retain(|v| v["task_id"] == status["task_id"]);
        } else {
            choices.retain(|v| v["status"] == "in_progress");
        }
        if choices.len() != 1 {
            return Ok(json!({"choices":choices,"selection_required":true}));
        }
        self.load(choices[0]["handoff_id"].as_str().unwrap(), t, false)
    }
    pub fn archive(&self, t: &Target, id: &str) -> Result<()> {
        self.load(id, t, false)?;
        self.0.execute("UPDATE checkpoints SET archived=1 WHERE id=?", [id])?;
        self.0.execute("DELETE FROM offers WHERE checkpoint=? AND accepted=0", [id])?;
        Ok(())
    }
    pub fn complete(&self, t: &Target, pane: &str) -> Result<()> {
        self.ensure_writer(pane)?;
        ensure!(
            self.0.execute(
                "UPDATE handoff_tasks SET state='completed' WHERE id=? AND tree=?",
                params![self.task(pane)?, tree(t)]
            )? == 1,
            "Create a checkpoint first"
        );
        Ok(())
    }
    pub fn available(&self, t: &Target, pane: &str, task: &str) -> Result<()> {
        let status = self.status(t, pane)?;
        ensure!(
            status["status"] == "unassigned" || status["task_id"] == task,
            "This pane already has a task. Open a new pane."
        );
        let ctx = self.context(pane)?;
        ensure!(
            ctx["task"] == task
                || (ctx["task"] == pane
                    && ctx.as_object().is_some_and(|o| o.keys().all(|k| matches!(k.as_str(), "task" | "original")))),
            "This pane already has task notes."
        );
        Ok(())
    }
    pub fn offer(&self, id: &str, sender: &str, recipient: &str) -> Result<()> {
        ensure!(sender != recipient, "Choose a different pane");
        ensure!(self.pending_offer(recipient)?.is_none(), "Recipient already has a pending handoff.");
        self.0.execute("INSERT INTO offers VALUES(?,?,?,0) ON CONFLICT(recipient) DO UPDATE SET checkpoint=excluded.checkpoint,sender=excluded.sender,accepted=0",params![recipient,id,sender])?;
        Ok(())
    }
    pub fn resume(&self, t: &Target, pane: &str, id: &str, cross: bool) -> Result<Value> {
        let tx = self.0.unchecked_transaction()?;
        let mut v = self.load(id, t, cross)?;
        ensure!(
            self.pending_offer(pane)?.is_none_or(|offered| offered == id),
            "This pane is awaiting a different handoff."
        );
        let other: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM offers WHERE checkpoint=? AND accepted=0 AND recipient!=?)",
            params![id, pane],
            |r| r.get(0),
        )?;
        ensure!(!other, "This handoff is pending in a different pane.");
        ensure!(
            v["status"] == "in_progress" && v["archived"] == false,
            "This task is complete or the checkpoint is archived."
        );
        let task_id = v["task_id"].as_str().unwrap().to_owned();
        let task = task_id.as_str();
        self.available(t, pane, task)?;
        let latest = self.list_handoffs(t, true, None)?.into_iter().find(|r| r["task_id"] == task);
        ensure!(
            latest.is_some_and(|r| r["handoff_id"] == id),
            "A newer checkpoint exists. Select it from handoff list."
        );
        let dest = if v["worktree_id"] != json!(t.worktree) {
            ensure!(cross, "Cross-worktree transfer is off");
            let copy = crate::state::new_id();
            tx.execute(
                "INSERT INTO handoff_tasks(id,tree,owner,name) VALUES(?,?,?,?)",
                params![copy, tree(t), pane, v["name"].as_str()],
            )?;
            let mut data = v["context"].clone();
            data["task"] = json!(copy);
            data["copied_from"] = json!(id);
            self.store(&data)?;
            v["copied_task_id"] = json!(copy);
            v["context"] = data;
            copy
        } else {
            tx.execute("UPDATE handoff_tasks SET owner=? WHERE id=?", params![pane, task])?;
            v["context"] = self.context_for(task)?;
            task.to_owned()
        };
        tx.execute("INSERT OR REPLACE INTO tasks VALUES(?,?)", params![pane, dest])?;
        tx.execute("UPDATE offers SET accepted=1 WHERE recipient=? AND checkpoint=?", params![pane, id])?;
        tx.commit()?;
        Ok(v)
    }
}
