mod panel;
mod picker;
use super::{control::Answer, text_field::TextField, Superior};
use crate::{
    control::{Failure, MAX_PROMPT},
    intelligence::{
        history::{discover, Cancel, Hit, Source},
        Db, Entry, Options,
    },
    state::Target,
};
use gpui::{Context, FocusHandle};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    sync::atomic::Ordering,
};

#[derive(Default)]
pub(super) struct Intelligence {
    panel: Panel,
    sent: HashSet<String>,
    jobs: HashMap<String, Cancel>,
    importing: HashSet<String>,
    errors: HashMap<String, String>,
    generation: u64,
    /// The profile whose projects Settings → Intelligence lists; `None` is the sidebar's.
    profile: Option<String>,
}
#[derive(Default)]
struct Panel {
    id: String,
    tab: &'static str,
    status: &'static str,
    entries: Vec<Entry>,
    hits: Vec<Hit>,
    expanded: Option<usize>,
    all_trees: bool,
    page: usize,
    focus: Option<FocusHandle>,
    fields: [TextField; 4],
    selected: usize,
    edit: Option<Entry>,
    message: String,
}
impl Superior {
    pub(super) fn intelligence_options(&self, id: &str) -> Options {
        self.state.settings.intelligence.get(id).copied().unwrap_or_default()
    }
    pub(super) fn tree_label(&self, target: &Target) -> String {
        self.state
            .workspace(&target.workspace)
            .and_then(|w| w.worktrees.iter().find(|t| Some(&t.id) == target.worktree.as_ref()))
            .map(|t| t.branch.clone())
            .unwrap_or_else(|| "main".into())
    }
    pub(super) fn project_prompt(&mut self, uuid: &str, text: String) -> String {
        if self.state.settings.intelligence.is_empty()
            || self.intelligence.sent.contains(uuid)
            || text.starts_with("<superior>")
            || text.starts_with('/')
        {
            return text;
        }
        let Some((target, _)) =
            self.panes.iter().find(|(_, p)| p.sessions.iter().any(|s| s.uuid == uuid && s.provider.is_some()))
        else {
            return text;
        };
        let opts = self.intelligence_options(&target.workspace);
        if !(opts.handoff || opts.memory || opts.skills) {
            return text;
        }
        let control = self.state.settings.agent_control
            && self.find_session(uuid).and_then(|s| s.endpoint.as_ref()?.project_key.as_ref()).is_some();
        match Db::open(&target.workspace).and_then(|db| {
            if opts.handoff {
                db.start_task(uuid, &text)?;
            }
            db.instructions(opts, &text, control)
        }) {
            Ok(extra) if !extra.is_empty() && text.len() + extra.len() + 50 <= MAX_PROMPT => {
                self.intelligence.sent.insert(uuid.into());
                format!("{text}\n<superior-project>{extra}\n</superior-project>")
            }
            Err(err) => {
                self.notice = Some(format!("Project context unavailable: {err}"));
                text
            }
            _ => text,
        }
    }
    pub(super) fn capabilities(&self, p: &Value) -> Answer {
        let control = self.state.settings.agent_control;
        let opts = if control {
            self.project_access(p).ok().map(|t| self.intelligence_options(&t.workspace)).unwrap_or_default()
        } else {
            Options::default()
        };
        Ok(serde_json::json!({
            "agent_control": control,
            "session_search": opts.since.is_some(),
            "project_memory": opts.memory,
            "smart_handoff": opts.handoff,
            "skill_learning": opts.skills,
            "cross_worktree_transfer": opts.handoff && opts.checkpoints.cross,
        }))
    }

    fn project_access(&self, p: &Value) -> Result<&Target, Failure> {
        let caller = p["caller"].as_str().unwrap_or_default();
        let (target, s) = self.control_session(caller)?;
        if s.uuid != caller
            || s.offline
            || s.provider.is_none()
            || p["workspace"] != target.worktree.as_ref().unwrap_or(&target.workspace).as_str()
        {
            return Err(Failure::new("bad_request", "Run this command inside the current project agent pane."));
        }
        if !s
            .endpoint
            .as_ref()
            .and_then(|e| e.project_key.as_deref())
            .is_some_and(|key| crate::control::same_token(key, p["key"].as_str().unwrap_or_default()))
        {
            return Err(Failure::new("forbidden", "Open a new agent pane after enabling Intelligence."));
        }
        Ok(target)
    }

    pub(super) fn intelligence_request(&mut self, p: &Value, cx: &mut Context<Self>) -> Answer {
        let target = self.project_access(p)?;
        let id = target.workspace.clone();
        let caller = p["caller"].as_str().unwrap_or_default();
        let feature = p["feature"].as_str().unwrap_or_default();
        let action = p["action"].as_str().unwrap_or_default();
        let opts = self.intelligence_options(&id);
        if !opts.enabled(feature) || self.state.workspace(&id).is_none() {
            return Err(Failure::new("disabled", "Enable this feature in Settings → Intelligence."));
        }
        if feature == "handoff" {
            return self
                .handoff_action(caller, action, &p["data"], cx)
                .map_err(|e| Failure::new("handoff", e.to_string()));
        }
        if feature == "history" && action == "search" {
            return Db::open(&id)
                .and_then(|db| {
                    db.search_tree(
                        p["data"].as_str().unwrap_or_default(),
                        0,
                        Some(crate::intelligence::checkpoints::tree(target)),
                    )
                })
                .map(|mut hits| {
                    for h in &mut hits {
                        h.body = crate::intelligence::clip(&h.body, 8192).into();
                    }
                    serde_json::json!(hits)
                })
                .map_err(|e| Failure::new("project_data", e.to_string()));
        }
        let value = Db::open(&id)
            .and_then(|mut db| db.request(opts, caller, feature, action, &p["data"]))
            .map_err(|e| Failure::new("project_data", e.to_string()))?;
        if action == "propose" {
            self.notice = Some("New proposal in Settings → Intelligence.".into());
            let panel = &self.intelligence.panel;
            if panel.id == id && panel.tab == feature && panel.edit.is_none() {
                self.refresh_intelligence(cx);
            }
            cx.notify();
        }
        Ok(value)
    }
    pub(super) fn index_source(&mut self, id: &str, since: i64, src: Source, cx: &mut Context<Self>) {
        self.start_index(id.to_string(), Some(since), vec![src], cx);
    }
    fn import_history(&mut self, cx: &mut Context<Self>) {
        let id = self.intelligence.panel.id.clone();
        if self.intelligence_options(&id).since.is_none() || !self.intelligence.importing.insert(id.clone()) {
            return;
        }
        let mut sources = Vec::new();
        for (t, p) in &self.panes {
            if t.workspace != id {
                continue;
            }
            for session in &p.sessions {
                if let (Some(path), Some(provider)) =
                    (session.chat.as_ref().and_then(|c| c.log.path.clone()), session.provider)
                {
                    sources.push(Source {
                        path,
                        provider,
                        account: session.account.as_ref().map(ToString::to_string).unwrap_or_default(),
                        tree: self.tree_label(t),
                        tree_id: t.worktree.clone().unwrap_or_default(),
                    });
                }
            }
        }
        self.start_index(id, None, sources, cx);
        cx.notify();
    }
    fn start_index(&mut self, id: String, since: Option<i64>, mut sources: Vec<Source>, cx: &mut Context<Self>) {
        let cancel = self.intelligence.jobs.entry(id.clone()).or_default().clone();
        let token = cancel.clone();
        let project = id.clone();
        let import = if since.is_none() {
            self.state.workspace(&id).cloned().map(|w| (w, self.state.profiles.clone()))
        } else {
            None
        };
        let job = cx.background_executor().spawn(async move {
            if let Some((w, p)) = import {
                sources.extend(discover(&w, &p, &token));
            }
            if token.load(Ordering::Acquire) {
                return Ok(0);
            }
            let mut db = Db::open(&project)?;
            let mut skipped = 0;
            let mut seen = HashSet::new();
            for src in sources {
                if token.load(Ordering::Acquire) {
                    break;
                }
                if seen.insert(src.path.clone()) {
                    if let Err(e) = db.index(&src, since, &token) {
                        if since.is_none() && e.downcast_ref::<std::io::Error>().is_some() {
                            skipped += 1;
                        } else {
                            return Err(e);
                        }
                    }
                }
            }
            if skipped > 0 {
                anyhow::bail!("Imported {} files. Could not read {skipped} files.", seen.len() - skipped);
            }
            anyhow::Ok(seen.len())
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                if cancel.load(Ordering::Acquire) {
                    return;
                }
                let state = &mut this.intelligence;
                if since.is_none() {
                    state.importing.remove(&id);
                    cx.notify();
                }
                match result {
                    Err(e) => {
                        state.errors.insert(id, format!("Index error: {e}"));
                        cx.notify();
                    }
                    Ok(n) if since.is_none() && state.panel.id == id && state.panel.tab == "history" => {
                        state.errors.remove(&id);
                        state.panel.message = format!("Imported {n} session files.");
                        this.refresh_intelligence(cx);
                    }
                    _ => {}
                }
            });
        })
        .detach();
    }
    pub(in crate::ui) fn forget_intelligence(&mut self, id: &str) {
        self.stop_index(id);
        self.state.settings.intelligence.remove(id);
        if self.intelligence.panel.id == id {
            self.intelligence.generation += 1;
            self.intelligence.panel = Panel::default();
        }
    }
    fn stop_index(&mut self, id: &str) {
        if let Some(cancel) = self.intelligence.jobs.remove(id) {
            cancel.store(true, Ordering::Release);
        }
        self.intelligence.importing.remove(id);
        self.intelligence.errors.remove(id);
    }
    pub(super) fn open_intelligence(&mut self, id: &str, tab: &'static str, cx: &mut Context<Self>) {
        self.intelligence.panel =
            Panel { id: id.into(), tab, status: "pending", focus: Some(cx.focus_handle()), ..Default::default() };
        self.refresh_intelligence(cx);
    }
    fn refresh_intelligence(&mut self, cx: &mut Context<Self>) {
        self.intelligence.generation += 1;
        let generation = self.intelligence.generation;
        let p = &self.intelligence.panel;
        let (id, tab, status, page, q) = (p.id.clone(), p.tab, p.status, p.page, p.fields[0].text.clone());
        cx.notify();
        if !self.intelligence_options(&id).enabled(tab) {
            return;
        }
        let tree_id = (!p.all_trees).then(|| {
            self.state.active_target().filter(|t| t.workspace == id).and_then(|t| t.worktree).unwrap_or_default()
        });
        let load = cx.background_executor().spawn(async move {
            let db = Db::open(&id)?;
            if tab == "history" {
                anyhow::Ok((db.search_tree(&q, page, tree_id.as_deref())?, vec![]))
            } else {
                Ok((vec![], db.list(tab, status)?))
            }
        });
        cx.spawn(async move |this, cx| {
            let result = load.await;
            let _ = this.update(cx, |this, cx| {
                if generation != this.intelligence.generation {
                    return;
                }
                let p = &mut this.intelligence.panel;
                p.expanded = None;
                match result {
                    Ok((hits, entries)) => {
                        p.hits = hits;
                        p.entries = entries;
                    }
                    Err(e) => p.message = e.to_string(),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
