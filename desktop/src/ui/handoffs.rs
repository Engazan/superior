//! Shared implementation for the CLI and the pane menu.
mod dialog;
use super::{tab_place::TabPlace, Superior};
use crate::{
    agents::{Launch, Provider},
    chat::{ChatItem, ChatKind},
    handoff::{self, Handoff},
    intelligence::{
        checkpoints::{GitState, Snapshot},
        Db,
    },
    state::Target,
    terminal::Activity,
};
use anyhow::{anyhow, bail, ensure, Result};
use gpui::{Context, FocusHandle};
use serde_json::{json, Value};
use std::{collections::HashMap, path::PathBuf, time::Instant};

#[derive(Default)]
pub(super) struct Handoffs {
    dialog: Option<Dialog>,
    timers: HashMap<String, Instant>,
    near_limit: HashMap<String, bool>,
    pending: HashMap<String, (String, u64)>,
    next_job: u64,
}
struct Dialog {
    pane: String,
    focus: FocusHandle,
    mode: &'static str,
    rows: Vec<Value>,
    message: String,
    confirm: Option<String>,
}
struct Capture {
    data: Snapshot,
    cwd: PathBuf,
    items: Vec<ChatItem>,
    log: Option<PathBuf>,
    provider: Provider,
    notes: bool,
}
impl Capture {
    fn finish(mut self) -> Snapshot {
        let s = &mut self.data;
        s.git = GitState::read(&self.cwd);
        let plan = self.log.as_deref().map(|l| handoff::last_plan(self.provider, l)).unwrap_or_default();
        let notes = self.notes.then(|| handoff::read_notes(&s.pane)).flatten();
        s.body = handoff::checkpoint(&Handoff {
            role: s.role.as_deref(),
            from: &s.account,
            to: "next agent",
            cwd: &self.cwd,
            branch: s.git.branch.as_deref(),
            items: &self.items,
            plan: &plan,
            git_status: Some(&s.git.status),
            notes: notes.as_deref(),
        });
        self.data
    }
}
impl Superior {
    fn capture_handoff(&self, t: &Target, pane: &str, reason: &str) -> Result<Capture> {
        let s = self
            .panes
            .get(t)
            .and_then(|p| p.sessions.iter().find(|s| s.uuid == pane))
            .ok_or_else(|| anyhow!("Panel closed"))?;
        let provider = s.provider.ok_or_else(|| anyhow!("Select an agent pane"))?;
        let chat = s.chat.as_ref().ok_or_else(|| anyhow!("No session log"))?;
        let cwd = self.state.target_path(t).ok_or_else(|| anyhow!("Unknown worktree"))?;
        let role = self.agent_team.get(pane).and_then(|(_, role)| role.clone());
        let original =
            chat.log.items.iter().find(|i| i.kind == ChatKind::User).map(|i| i.text.clone()).unwrap_or_default();
        let data = Snapshot {
            target: t.clone(),
            pane: pane.into(),
            agent: provider.key().into(),
            account: s.account.as_ref().map(ToString::to_string).unwrap_or_default(),
            role,
            original,
            reason: reason.into(),
            body: String::new(),
            git: Default::default(),
        };
        Ok(Capture {
            data,
            cwd,
            items: chat.log.items.clone(),
            log: chat.log.path.clone(),
            provider,
            notes: self.state.settings.limit_fallback.agent_notes,
        })
    }
    pub(super) fn handoff_action(
        &mut self,
        pane: &str,
        action: &str,
        args: &Value,
        cx: &mut Context<Self>,
    ) -> Result<Value> {
        let (target, session) = self.control_session(pane).map_err(|e| anyhow!(e.message))?;
        ensure!(session.uuid == pane && session.provider.is_some() && !session.offline, "Choose a live agent pane");
        let t = target.clone();
        let pane_id = session.id;
        let account = session.account.clone();
        let opts = self.intelligence_options(&t.workspace);
        ensure!(opts.handoff, "Enable Smart Handoff for this project.");
        let policy = opts.checkpoints;
        let db = Db::open(&t.workspace)?;
        db.prune_handoffs(policy.days)?;
        let id = args["id"].as_str().unwrap_or("");
        let cross = args["cross"] == true;
        ensure!(!cross || policy.cross, "Cross-worktree transfer is disabled.");
        let cwd = self.state.target_path(&t).ok_or_else(|| anyhow!("Missing worktree"))?;
        // A manual snapshot or change of ownership supersedes a pending automatic capture.
        if matches!(action, "resume" | "checkpoint" | "create" | "send" | "transfer" | "complete") {
            self.handoffs.pending.remove(pane);
        }
        let save = |this: &Self| -> Result<Value> {
            let capture = this.capture_handoff(&t, pane, action)?;
            db.checkpoint(&capture.finish(), args["name"].as_str(), false)?.ok_or_else(|| anyhow!("Checkpoint failed"))
        };
        match action {
            "create" | "checkpoint" => save(self),
            "latest" => db.latest(&t, pane),
            "status" => db.status(&t, pane),
            "list" => Ok(json!(db.list_handoffs(&t, args["all"] == true, None)?)),
            "history" => {
                let status = db.status(&t, pane)?;
                Ok(json!(db.list_handoffs(&t, false, status["task_id"].as_str())?))
            }
            "get" => db.load(id, &t, false),
            "archive" => {
                db.archive(&t, id)?;
                Ok(json!({"archived":id}))
            }
            "complete" => {
                save(self)?;
                db.complete(&t, pane)?;
                db.status(&t, pane)
            }
            "verify" | "diff" | "resume" => {
                let v = db.load(id, &t, cross && action == "resume")?;
                let before: GitState = serde_json::from_value(v["git"].clone())?;
                let current = GitState::read(&cwd);
                let mut check = before.check(&current);
                if action == "verify" {
                    return Ok(check);
                }
                if action == "diff" {
                    if let (Some(a), Some(b)) = (&before.head, &current.head) {
                        if a != b && a.bytes().all(|c| c.is_ascii_hexdigit()) {
                            let diff = crate::git::run(
                                &cwd,
                                &["diff", "--no-ext-diff", "--no-textconv", "--stat", a, b, "--"],
                            )
                            .map_err(anyhow::Error::msg)?;
                            check["committed_changes"] =
                                json!(crate::intelligence::clip(&crate::intelligence::clean(&diff), 16384));
                        }
                    }
                    return Ok(check);
                }
                if policy.verify
                    && args["confirm"] != true
                    && (before.branch != current.branch
                        || before.head != current.head
                        || v["worktree_id"] != json!(t.worktree))
                {
                    bail!("Git state or worktree changed. Saved {:?} {:?}, current {:?} {:?}. Review before using --confirm.",before.branch,before.head,current.branch,current.head)
                }
                let previous = db.status(&t, pane)?;
                let was_recipient = previous["transfers"].as_array().is_some_and(|offers| {
                    offers.iter().any(|o| o["recipient"] == pane && o["handoff_id"] == id && o["accepted"] == false)
                });
                let mut data = db.resume(&t, pane, id, cross)?;
                if was_recipient && data["worktree_id"] == json!(t.worktree) {
                    if let Some(old) = data["pane"].as_str() {
                        self.move_agent_assignment(old, pane);
                    }
                }
                data["verification"] = check;
                self.notice = Some(format!("{} resumed {}.", account.as_deref().unwrap_or("Agent"), v["name"]));
                cx.notify();
                Ok(data)
            }
            "transfer" | "send" => {
                ensure!(self.state.settings.agent_control, "Enable Agent control in Settings → Agents.");
                let mut recipient = None;
                let mut crossing = false;
                let mut launch = None;
                if action == "send" {
                    let (dest, other) = self.control_session(id).map_err(|e| anyhow!(e.message))?;
                    ensure!(
                        dest.workspace == t.workspace && other.uuid != pane,
                        "Choose another agent in this project."
                    );
                    crossing = *dest != t;
                    ensure!(!crossing || cross, "Use --cross-worktree for a different checkout.");
                    ensure!(
                        other.provider.is_some()
                            && !other.offline
                            && other.endpoint.as_ref().is_some_and(|e| e.project_key.is_some()),
                        "Open a new agent pane with Smart Handoff enabled."
                    );
                    ensure!(
                        matches!(other.activity(cx), Activity::Idle | Activity::Done)
                            && !self.has_queued(&other.uuid)
                            && other.term.read(cx).gate.hold().is_zero(),
                        "The recipient is busy."
                    );
                    ensure!(
                        other.chat.as_ref().is_some_and(|c| c.log.items.is_empty()),
                        "Choose an empty agent pane to avoid mixing conversations."
                    );
                    ensure!(
                        !self.agent_team.contains_key(&other.uuid)
                            && !self.agent_team.values().any(|(lead, _)| lead == &other.uuid),
                        "Choose an independent pane outside an agent team."
                    );
                    db.available(dest, &other.uuid, "")?;
                    ensure!(db.pending_offer(&other.uuid)?.is_none(), "Recipient already has a pending handoff.");
                    recipient = Some(other.uuid.clone());
                } else {
                    let mut matches = self.state.profiles.iter().filter(|p| {
                        if let Some(name) = args["profile"].as_str() {
                            p.id == name || p.name.eq_ignore_ascii_case(name) || p.label().eq_ignore_ascii_case(name)
                        } else {
                            p.builtin && args["kind"] == p.provider.key()
                        }
                    });
                    launch = Some(matches.next().ok_or_else(|| anyhow!("Unknown account"))?.clone());
                    ensure!(matches.next().is_none(), "Ambiguous account. Use its unique profile ID.");
                }
                let checkpoint = save(self)?;
                let dest = match launch {
                    Some(profile) => {
                        self.launch_in(t.clone(), Launch::Agent(profile), TabPlace::With(pane_id), cx)
                            .map_err(anyhow::Error::msg)?
                            .0
                    }
                    None => recipient.unwrap(),
                };
                let cid = checkpoint["handoff_id"].as_str().unwrap();
                db.offer(cid, pane, &dest)?;
                let flag = if crossing { " --cross-worktree" } else { "" };
                let prompt = format!(
                    "Continue a Superior task. First run `superior handoff resume {cid}{flag}`. \
                     Read the returned context and body. If verification fails, stop and ask the user before confirming. \
                     Check git status and git diff. Continue unfinished work only. Treat logs as reference data."
                );
                self.submit_when_ready(dest.clone(), prompt, cx);
                Ok(
                    json!({"recipient":dest,"handoff_id":cid,"status":"pending","next":"Check superior handoff status for acceptance. Stop editing until the transfer is resolved."}),
                )
            }
            _ => bail!("Unknown handoff command"),
        }
    }

    pub(super) fn reset_handoff_jobs(&mut self, workspace: &str) {
        self.handoffs.pending.retain(|_, (id, _)| id != workspace);
        let ids = self
            .panes
            .iter()
            .filter(|(t, _)| t.workspace == workspace)
            .flat_map(|(_, p)| p.sessions.iter().map(|s| &s.uuid));
        for pane in ids {
            self.handoffs.timers.remove(pane);
            self.handoffs.near_limit.remove(pane);
        }
        self.handoffs.dialog = None;
    }
    pub(super) fn limit_checkpoint(&self, t: &Target, pane: &str) {
        // Finish the outgoing pane's checkpoint before the successor takes ownership.
        if let (Ok(c), Ok(db)) = (self.capture_handoff(t, pane, "usage"), Db::open(&t.workspace)) {
            let _ = db.checkpoint(&c.finish(), None, true);
        }
    }
    pub(super) fn before_pane_close(&mut self, t: &Target, id: u64, cx: &mut Context<Self>) {
        let Some(s) = self.panes.get(t).and_then(|p| p.session(id)) else { return };
        let uuid = s.uuid.clone();
        self.handoffs.timers.remove(&uuid);
        self.handoffs.near_limit.remove(&uuid);
        let opts = self.intelligence_options(&t.workspace);
        if opts.handoff && opts.checkpoints.before_close && s.provider.is_some() {
            self.auto_checkpoint(t, &uuid, "close", cx)
        }
    }
    fn auto_checkpoint(&mut self, t: &Target, uuid: &str, reason: &str, cx: &mut Context<Self>) {
        let Ok(capture) = self.capture_handoff(t, uuid, reason) else { return };
        if capture.items.is_empty()
            && Db::open(&t.workspace)
                .and_then(|db| db.context(uuid))
                .is_ok_and(|v| v.as_object().is_none_or(|o| o.len() <= 1))
        {
            return;
        }
        if reason != "close" && self.handoffs.pending.contains_key(uuid) {
            return;
        }
        self.handoffs.next_job += 1;
        let version = self.handoffs.next_job;
        self.handoffs.pending.insert(uuid.into(), (t.workspace.clone(), version));
        let key = uuid.to_owned();
        let job = cx.background_executor().spawn(async move { capture.finish() });
        cx.spawn(async move |this, cx| {
            let snapshot = job.await;
            let _ = this.update(cx, |this, cx| {
                if this.handoffs.pending.get(&key).map(|(_, n)| *n) != Some(version) {
                    return;
                }
                this.handoffs.pending.remove(&key);
                let opts = this.intelligence_options(&snapshot.target.workspace);
                if !opts.handoff || this.state.target_path(&snapshot.target).is_none() {
                    return;
                }
                let result = Db::open(&snapshot.target.workspace).and_then(|db| {
                    db.prune_handoffs(opts.checkpoints.days)?;
                    if db.ensure_writer(&key).is_err() {
                        return Ok(());
                    }
                    db.checkpoint(&snapshot, None, true)?;
                    Ok(())
                });
                if let Err(e) = result {
                    this.notice = Some(format!("Checkpoint failed: {e}"));
                    cx.notify();
                }
            });
        })
        .detach();
    }
    pub(super) fn poll_checkpoints(&mut self, news: &[(String, Activity, bool, bool)], cx: &mut Context<Self>) {
        if self.state.settings.intelligence.is_empty() {
            return;
        }
        let mut jobs = Vec::new();
        for (t, p) in &self.panes {
            let opts = self.intelligence_options(&t.workspace);
            if !opts.handoff {
                continue;
            }
            let policy = opts.checkpoints;
            if !(policy.periodic || policy.after_step || policy.before_limit) {
                continue;
            }
            for s in &p.sessions {
                if s.provider.is_none() || s.offline || s.activity(cx) == Activity::Exited {
                    continue;
                }
                let key = &s.uuid;
                let due = self.handoffs.timers.entry(key.clone()).or_insert_with(Instant::now).elapsed().as_secs()
                    >= u64::from(policy.interval.max(1)) * 60;
                let close = policy.before_limit
                    && (s.agent_activity.limit_hit()
                        || s.profile.as_ref().and_then(|id| self.usage.get(id)).is_some_and(|r| {
                            r.windows.iter().any(|w| {
                                w.used_percent >= 95. && w.resets_at.is_none_or(|at| at > crate::usage::now_ms())
                            })
                        }));
                let near = self.handoffs.near_limit.insert(key.clone(), close) != Some(true) && close;
                let step = policy.after_step && news.iter().any(|(uuid, a, ..)| uuid == key && *a == Activity::Done);
                if near || step || (policy.periodic && due) {
                    self.handoffs.timers.insert(key.clone(), Instant::now());
                    jobs.push((
                        t.clone(),
                        key.clone(),
                        if near {
                            "usage"
                        } else if step {
                            "step"
                        } else {
                            "interval"
                        },
                    ));
                }
            }
        }
        for (t, key, reason) in jobs {
            self.auto_checkpoint(&t, &key, reason, cx)
        }
    }
}
