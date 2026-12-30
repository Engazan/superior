//! Terminal sessions per target: start, focus, close, move and resize panes.

pub mod store;

use super::{MainView, Session, Superior, TargetPanes};
use crate::agents::{otel, process_spec, resume_spec, Launch, Provider};
use crate::chat::ChatLog;
use super::tab_place::TabPlace;
use crate::panes::Direction;
use crate::state::Target;
use crate::terminal::{self, agent_activity::AgentActivity, daemon, Activity, Terminal};
use gpui::{App, AppContext, Context, Entity, SharedString, Window};
use uuid::Uuid;
use std::collections::HashMap;

impl Superior {
    pub fn active_panes(&self) -> Option<&TargetPanes> {
        self.state.active_target().and_then(|t| self.panes.get(&t))
    }

    pub fn focus_active(&self, window: &mut Window, cx: &mut App) {
        if self.view == MainView::Terminals && self.mode == super::AppMode::Agents {
            if let Some(session) = self.active_panes().and_then(|panes| panes.session(panes.focused()?)) {
                if session.offline {
                    window.focus(&self.focus, cx);
                } else if let Some(chat) = session.chat.as_ref().filter(|_| session.show_chat) {
                    window.focus(&chat.focus, cx);
                } else {
                    terminal::focus(&session.term, window, cx);
                }
                return;
            }
        }
        window.focus(&self.focus, cx);
    }


    /// Start a terminal in the active target, next to the focused pane.
    pub fn launch(&mut self, launch: Launch, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.state.active_target() else {
            self.add_workspace_dialog(window, cx);
            return;
        };
        self.notice = None;
        match self.launch_at(target, launch, cx) {
            Ok((_, term)) => {
                self.view = MainView::Terminals;
                terminal::focus(&term, window, cx);
            }
            Err(err) => self.notice = Some(err),
        }
        cx.notify();
    }

    /// Start a terminal in `target` without moving focus (also used by
    /// paired phones). Returns the session id and its terminal.
    pub fn launch_at(&mut self, target: Target, launch: Launch, cx: &mut Context<Self>) -> Result<(String, Entity<Terminal>), String> {
        self.launch_in(target, launch, TabPlace::Active, cx)
    }

    /// Start a terminal in `target`, in the tab that `place` names.
    pub fn launch_in(&mut self, target: Target, launch: Launch, place: TabPlace, cx: &mut Context<Self>) -> Result<(String, Entity<Terminal>), String> {
        let cwd = self.state.target_path(&target).ok_or("Unknown workspace.")?;
        let uuid = Uuid::new_v4().to_string();
        let mut spec = process_spec(&launch, &self.state.settings, Some(&uuid));
        self.control_env(&mut spec, &uuid, &target);
        let title = spec.title.clone();
        let spawned = daemon::start(spec, cwd.clone(), self.state.settings.scrollback)
            .map_err(|err| format!("Cannot start terminal: {err}"))?;
        let id = self.next_id();
        let otel_status = match &launch {
            Launch::Agent(_) => otel::Status::Checking,
            Launch::Shell | Launch::Preset(_) => otel::Status::Shell,
        };
        let record = store::Session {
            id, uuid: uuid.clone(), launch, title, endpoint: spawned.endpoint(), codex_thread: None,
            show_chat: false, otel_status, agent_activity: AgentActivity::launched(), created_at: crate::usage::now_ms(), lead: None,
        };
        let session = self.bind_session(record, spawned, &target, cwd, cx);
        let term = session.term.clone();
        let split_id = self.next_id();
        let tab_id = self.next_id();
        // With tabs off, all panes share one tab.
        let place = if self.state.settings.tabs_enabled { place } else { TabPlace::Active };
        let area = self.pane_area.get();
        let panes = self.panes.entry(target).or_default();
        panes.place(id, split_id, tab_id, &place, area);
        panes.sessions.push(session);
        self.save_terminals();
        cx.notify();
        Ok((uuid, term))
    }

    fn bind_session(
        &self,
        record: store::Session,
        spawned: terminal::Spawned,
        target: &Target,
        cwd: std::path::PathBuf,
        cx: &mut Context<Self>,
    ) -> Session {
        let store::Session { id, uuid, launch, title, endpoint, codex_thread, show_chat, otel_status, agent_activity, created_at, .. } = record;
        let offline = spawned.endpoint().is_none();
        let (provider, account, profile, chat) = match &launch {
            Launch::Agent(p) => {
                let label = if p.builtin { format!("{} · default", p.provider.label()) } else { p.label() };
                let mut log = ChatLog::new(p.provider, p.data_dir(), cwd.clone(), uuid.clone());
                if let Some(thread) = codex_thread.filter(|_| p.provider == Provider::Codex) {
                    log.set_codex_thread(thread);
                }
                (Some(p.provider), Some(label.into()), Some(p.id.clone()), Some(super::chat_view::ChatPane::new(log, cx)))
            }
            Launch::Preset(preset) => (None, Some(preset.name.clone().into()), None, None),
            Launch::Shell => (None, None, None, None),
        };
        let style = self.style();
        let term = cx.new(|cx| Terminal::new(spawned, style, cx));
        cx.observe(&term, |_, _, cx| cx.notify()).detach();
        let link_target = target.clone();
        cx.subscribe(&term, move |_, _, event: &terminal::OpenLink, cx| {
            let this = cx.weak_entity();
            let target = link_target.clone();
            let link = event.link.clone();
            let window = event.window;
            cx.defer(move |cx| {
                let _ = window.update(cx, |_, window, cx| {
                    let _ = this.update(cx, |this, cx| this.open_output_link(&target, &link, window, cx));
                });
            });
        }).detach();
        let session = Session { id, uuid, term, provider, account, profile, otel_status, chat, show_chat, agent_activity, launch, title, endpoint, offline, codex_thread, created_at };
        let target = target.clone();
        if let (false, otel::Status::Checking, Launch::Agent(profile)) = (offline, otel_status, &session.launch) {
            let profile = profile.clone();
            let id = session.id;
            let settings = self.state.settings.clone();
            cx.spawn(async move |this, cx| {
                let background = cx.background_executor().clone();
                // Claude may populate the policy cache after the terminal starts.
                for delay in [0, 6] {
                    if delay > 0 {
                        if profile.provider != Provider::Claude {
                            break;
                        }
                        background.timer(std::time::Duration::from_secs(delay)).await;
                    }
                    let (profile, cwd, settings) = (profile.clone(), cwd.clone(), settings.clone());
                    let status = background.spawn(async move { otel::check(&profile, &cwd, &settings) }).await;
                    let present = this.update(cx, |this, cx| {
                        let Some(session) = this.panes.get_mut(&target)
                            .and_then(|panes| panes.sessions.iter_mut().find(|session| session.id == id))
                        else { return false };
                        if session.otel_status != status {
                            session.otel_status = status;
                            this.terminal_layout_dirty = true;
                            cx.notify();
                        }
                        true
                    });
                    if !matches!(present, Ok(true)) {
                        break;
                    }
                }
            }).detach();
        }
        session
    }

    pub(super) fn restore_terminals(&mut self, cx: &mut Context<Self>) {
        let layouts = match store::load() {
            Ok(layouts) => layouts,
            Err(error) => {
                self.notice = Some(format!("Cannot read saved terminals: {error}"));
                return;
            }
        };
        // New ids (tabs of old files, splits) must not reuse saved ones.
        self.next_id = layouts.iter().map(store::Layout::max_id).fold(self.next_id, u64::max);
        let mut attached = self.attach_all(&layouts);
        for mut layout in layouts {
            let tabs = layout.take_tabs(|| self.next_id());
            let store::Layout { target, sessions, active_tab, .. } = layout;
            let Some(cwd) = self.state.target_path(&target) else {
                for record in sessions {
                    if let Some(spawned) = attached.remove(&record.uuid) {
                        spawned.stop();
                    }
                }
                continue;
            };
            if sessions.is_empty() {
                continue;
            }
            for record in &sessions {
                if let Some(lead) = &record.lead {
                    self.agent_team.insert(record.uuid.clone(), lead.clone());
                }
            }
            let sessions = sessions.into_iter().map(|record| {
                let spawned = attached.remove(&record.uuid).unwrap_or_else(|| {
                    terminal::Spawned::offline(record.title.clone(), self.state.settings.scrollback)
                });
                self.bind_session(record, spawned, &target, cwd.clone(), cx)
            }).collect();
            let mut panes = TargetPanes { sessions, tabs, active_tab };
            panes.repair(|| self.next_id());
            self.panes.insert(target, panes);
        }
    }

    /// Attach every saved terminal at once, by uuid.
    fn attach_all(&self, layouts: &[store::Layout]) -> HashMap<String, terminal::Spawned> {
        let records = layouts.iter().flat_map(|l| &l.sessions);
        let saved = records.filter_map(|r| Some((r.uuid.clone(), r.endpoint.clone()?, r.title.clone()))).collect();
        daemon::attach_all(saved, self.state.settings.scrollback)
    }

    fn attach_saved(&self, record: &store::Session) -> Option<terminal::Spawned> {
        daemon::attach(record.endpoint.clone()?, record.title.clone(), self.state.settings.scrollback).ok()
    }

    pub(super) fn recover_pane(
        &mut self, target: &Target, id: u64, open_shell: bool, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let Some(session) = self.panes.get(target).and_then(|panes| panes.session(id)).filter(|s| s.offline) else { return };
        let Some(cwd) = self.state.target_path(target) else { return };
        let mut record = session.record();
        let spawned = match self.attach_saved(&record) {
            Some(spawned) => spawned,
            None => {
                let settings = &self.state.settings;
                let spec = if open_shell {
                    record.launch = Launch::Shell;
                    record.codex_thread = None;
                    process_spec(&record.launch, settings, None)
                } else {
                    match &record.launch {
                        Launch::Agent(profile) if profile.provider == Provider::Claude => {
                            let id = Uuid::parse_str(&record.uuid).ok()
                                .filter(|_| ChatLog::claude_transcript(&profile.data_dir(), &cwd, &record.uuid).is_some());
                            match id {
                                Some(id) => resume_spec(profile, settings, Some(id)),
                                None => process_spec(&record.launch, settings, Some(&record.uuid)),
                            }
                        }
                        Launch::Agent(profile) if profile.provider == Provider::Codex => {
                            resume_spec(profile, settings, record.codex_thread)
                        }
                        Launch::Agent(_) => {
                            record.launch = Launch::Shell;
                            process_spec(&record.launch, settings, None)
                        }
                        _ => process_spec(&record.launch, settings, Some(&record.uuid)),
                    }
                };
                let mut spec = spec;
                self.control_env(&mut spec, &record.uuid, target);
                let title = spec.title.clone();
                match daemon::start(spec, cwd.clone(), self.state.settings.scrollback) {
                    Ok(spawned) => {
                        record.title = title;
                        record.endpoint = spawned.endpoint();
                        // Show the CLI's resume picker or any startup error first.
                        record.show_chat = false;
                        record.agent_activity = Default::default();
                        record.otel_status = if matches!(record.launch, Launch::Agent(_)) {
                            otel::Status::Checking
                        } else {
                            otel::Status::Shell
                        };
                        spawned
                    }
                    Err(error) => {
                        self.notice = Some(format!("Cannot reopen terminal: {error}"));
                        cx.notify();
                        return;
                    }
                }
            }
        };
        let restored = self.bind_session(record, spawned, target, cwd, cx);
        if let Some(session) = self.panes.get_mut(target).and_then(|p| p.sessions.iter_mut().find(|s| s.id == id)) {
            *session = restored;
        }
        self.notice = None;
        self.focus_pane(target, id, window, cx);
    }

    pub(super) fn save_terminals(&mut self) {
        let layouts = self.panes.iter().filter(|(_, panes)| !panes.sessions.is_empty())
            .map(|(target, panes)| store::Layout {
                target: target.clone(),
                sessions: panes.sessions.iter().map(|s| store::Session { lead: self.agent_team.get(&s.uuid).cloned(), ..s.record() }).collect(),
                tabs: panes.tabs.clone(),
                active_tab: panes.active_tab,
                tree: panes.tab().and_then(|t| t.tree.clone()),
                focused: panes.focused(),
                maximized: panes.tab().and_then(|t| t.maximized),
            }).collect::<Vec<_>>();
        match store::save(&layouts) {
            Ok(()) => self.terminal_layout_dirty = false,
            Err(error) => {
                self.notice = Some(format!("Cannot save terminal layout: {error}"));
                self.terminal_layout_dirty = false;
            }
        }
    }

    pub(super) fn stop_terminals(&mut self, remove_target: impl Fn(&Target) -> bool, cx: &App) {
        self.panes.retain(|target, panes| {
            if remove_target(target) {
                for session in &panes.sessions {
                    session.term.read(cx).stop();
                }
                false
            } else {
                true
            }
        });
        self.save_terminals();
    }

    pub fn focus_pane(&mut self, target: &Target, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if !self.panes.get_mut(target).is_some_and(|panes| panes.reveal_pane(id)) {
            return;
        }
        if self.state.active_target().as_ref() != Some(target) || self.view != MainView::Terminals {
            self.state.select(target);
            self.view = MainView::Terminals;
            self.save();
        }
        // Picking a terminal (e.g. in the sidebar) shows it, also from Git mode.
        self.mode = super::AppMode::Agents;
        self.save_terminals();
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Remember which pane was clicked, without moving keyboard focus.
    pub fn mark_focused(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(target) = self.state.active_target() else { return };
        if let Some(tab) = self.panes.get_mut(&target).and_then(|p| p.tab_mut()) {
            if tab.focused != Some(id) {
                tab.focused = Some(id);
                self.terminal_layout_dirty = true;
                cx.notify();
            }
        }
    }

    /// Close from a × button: a working agent needs a second click within 4 s.
    pub fn request_close(&mut self, target: &Target, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let working = self
            .panes
            .get(target)
            .and_then(|p| p.session(id))
            .is_some_and(|s| {
                s.provider.is_some()
                    && (s.activity(cx) == Activity::Working || s.term.read(cx).activity() == Activity::Working)
            });
        if working && self.state.settings.confirm_close_working && self.confirm_close != Some(id) {
            self.confirm_close = Some(id);
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_secs(4)).await;
                let _ = this.update(cx, |this, cx| {
                    if this.confirm_close == Some(id) {
                        this.confirm_close = None;
                        cx.notify();
                    }
                });
            })
            .detach();
            cx.notify();
            return;
        }
        self.confirm_close = None;
        self.close_pane(target, id, window, cx);
    }

    pub fn close_pane(&mut self, target: &Target, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.remove_session(target, id, cx);
        self.focus_active(window, cx);
    }

    /// Stop a session and drop its pane; keyboard focus is not touched.
    /// The role agents it started close too.
    pub fn remove_session(&mut self, target: &Target, id: u64, cx: &mut Context<Self>) {
        let uuid = self.panes.get(target).and_then(|p| p.session(id)).map(|s| s.uuid.clone());
        self.remove_session_only(target, id, cx);
        if let Some(uuid) = uuid {
            self.close_children(&[uuid], cx);
        }
    }

    pub(super) fn remove_session_only(&mut self, target: &Target, id: u64, cx: &mut Context<Self>) {
        self.before_pane_close(target, id, cx);
        if let Some(panes) = self.panes.get_mut(target) {
            if let Some(session) = panes.session(id) {
                session.term.read(cx).stop();
            }
            panes.sessions.retain(|s| s.id != id);
            panes.remove_pane(id);
        }
        self.save_terminals();
        cx.notify();
    }

    pub fn close_focused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.state.active_target() else { return };
        if let Some(id) = self.panes.get(&target).and_then(|p| p.focused()) {
            self.close_pane(&target, id, window, cx);
        }
    }

    pub fn cycle_pane(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.state.active_target() else { return };
        let Some(tab) = self.panes.get(&target).and_then(|p| p.tab()) else { return };
        let ids = tab.ids();
        if ids.is_empty() {
            return;
        }
        let at = tab.focused.and_then(|f| ids.iter().position(|i| *i == f)).unwrap_or(0) as isize;
        let next = ids[(at + step).rem_euclid(ids.len() as isize) as usize];
        self.focus_pane(&target, next, window, cx);
    }

    pub fn move_pane(&mut self, source: u64, onto: u64, direction: Direction, cx: &mut Context<Self>) {
        let Some(target) = self.state.active_target() else { return };
        let split_id = self.next_id();
        if let Some(tab) = self.panes.get_mut(&target).and_then(|p| p.tab_mut()) {
            tab.tree = tab.tree.take().map(|t| t.move_pane(source, onto, direction, split_id));
            tab.focused = Some(source);
        }
        self.save_terminals();
        cx.notify();
    }

    /// Show one pane alone; a second click restores the split layout.
    pub fn toggle_maximize(&mut self, target: &Target, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.panes.get_mut(target).and_then(|p| p.tab_of(id).map(|ix| &mut p.tabs[ix])) {
            tab.maximized = if tab.maximized == Some(id) { None } else { Some(id) };
            tab.focused = Some(id);
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    pub fn set_ratio(&mut self, split: u64, ratio: f32, cx: &mut Context<Self>) {
        let Some(target) = self.state.active_target() else { return };
        if let Some(tree) = self.panes.get_mut(&target).and_then(|p| p.tab_mut()).and_then(|t| t.tree.as_mut()) {
            tree.set_ratio(split, ratio);
            self.terminal_layout_dirty = true;
            cx.notify();
        }
    }
}

impl Session {
    fn record(&self) -> store::Session {
        store::Session {
            id: self.id,
            uuid: self.uuid.clone(),
            launch: self.launch.clone(),
            title: self.title.clone(),
            endpoint: self.endpoint.clone(),
            codex_thread: self.codex_thread,
            show_chat: self.show_chat,
            otel_status: self.otel_status,
            agent_activity: self.agent_activity.clone(),
            created_at: self.created_at,
            lead: None,
        }
    }

    pub(super) fn recovery_label(&self) -> &'static str {
        match &self.launch {
            Launch::Agent(p) if p.provider == Provider::Claude => "Reopen Claude Code",
            Launch::Agent(p) if p.provider == Provider::Codex && self.codex_thread.is_some() => "Resume session",
            Launch::Agent(p) if p.provider == Provider::Codex => "Choose Codex session",
            Launch::Agent(_) => "Open shell",
            Launch::Preset(p) if !p.command.trim().is_empty() => "Run preset",
            _ => "Open shell",
        }
    }

    pub fn activity(&self, cx: &App) -> Activity {
        let term = self.term.read(cx);
        if term.exited.is_some() {
            Activity::Exited
        } else if self.provider.is_some() {
            self.agent_activity.state()
        } else {
            term.activity()
        }
    }

    pub fn titles(&self, raw: &str) -> (SharedString, Option<SharedString>) {
        session_titles(self.account.as_ref(), raw)
    }
}

/// Name to show: the account for agents, plus the process title when it
/// says more than the agent's own name. Shells show their title.
fn session_titles(account: Option<&SharedString>, raw: &str) -> (SharedString, Option<SharedString>) {
    // Gemini CLI: "✦  Fixing login (folder)", "◇  Ready (folder)", "✋  Action Required (folder)".
    let gemini = raw.trim_start().starts_with(['✦', '✋', '◇', '⏲']);
    let clean = raw
        .trim_start_matches(|c: char| {
            ('\u{2800}'..='\u{28ff}').contains(&c)
                || ('\u{25d0}'..='\u{25d3}').contains(&c)
                || c == '\u{2733}'
                || (gemini && ['✦', '✋', '◇', '⏲'].contains(&c))
                || c.is_whitespace()
        })
        .trim();
    let clean = match clean.rsplit_once(" (") {
        Some((state, _)) if gemini && clean.ends_with(')') => state.trim(),
        _ => clean,
    };
    let Some(account) = account.cloned() else {
        return (SharedString::from(raw.to_string()), None);
    };
    let generic = clean.is_empty()
        || ["claude", "claude code", "codex", "openai codex", "ready", "working…", "action required"].contains(&clean.to_lowercase().as_str())
        || clean.to_lowercase().starts_with("gemini cli")
        || clean == account.as_ref();
    (account, (!generic).then(|| SharedString::from(clean.to_string())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_terminals_show_their_account() {
        let work: SharedString = "Claude · work".into();
        assert_eq!(session_titles(Some(&work), "✳ Claude Code"), (work.clone(), None));
        assert_eq!(session_titles(Some(&work), "⠂ Fix login"), (work.clone(), Some("Fix login".into())));
        assert_eq!(session_titles(None, "zsh"), ("zsh".into(), None));
        let gemini: SharedString = "Gemini · work".into();
        assert_eq!(session_titles(Some(&gemini), "◇  Ready (superior)"), (gemini.clone(), None));
        assert_eq!(session_titles(Some(&gemini), "✦  Reading the tests (superior)"), (gemini.clone(), Some("Reading the tests".into())));
        assert_eq!(session_titles(Some(&gemini), "Gemini CLI (superior)"), (gemini, None));
    }
}
