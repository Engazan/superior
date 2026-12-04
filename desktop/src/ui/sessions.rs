//! Terminal sessions per target: start, focus, close, move and resize panes.

use super::{MainView, Session, Superior, TargetPanes};
use crate::agents::{otel, process_spec, Launch, Provider};
use crate::chat::ChatLog;
use crate::panes::{Direction, PaneNode};
use crate::state::Target;
use crate::terminal::{self, Terminal};
use gpui::{App, AppContext, Context, Entity, SharedString, Window};

impl Superior {
    pub fn active_panes(&self) -> Option<&TargetPanes> {
        self.state.active_target().and_then(|t| self.panes.get(&t))
    }

    pub fn active_terminal(&self) -> Option<Entity<Terminal>> {
        let panes = self.active_panes()?;
        panes.focused.and_then(|id| panes.session(id)).map(|s| s.term.clone())
    }

    pub fn focus_active(&self, window: &mut Window, cx: &mut App) {
        match self.active_terminal() {
            Some(term) if self.view == MainView::Terminals => terminal::focus(&term, window, cx),
            _ => window.focus(&self.focus),
        }
    }


    /// Start a terminal in the active target, next to the focused pane.
    pub fn launch(&mut self, launch: Launch, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.state.active_target() else {
            self.add_workspace_dialog(window, cx);
            return;
        };
        match self.launch_at(target, launch, cx) {
            Ok((_, term)) => {
                self.view = MainView::Terminals;
                self.notice = None;
                terminal::focus(&term, window, cx);
            }
            Err(err) => self.notice = Some(err),
        }
        cx.notify();
    }

    /// Start a terminal in `target` without moving focus (also used by
    /// paired phones). Returns the session id and its terminal.
    pub fn launch_at(&mut self, target: Target, launch: Launch, cx: &mut Context<Self>) -> Result<(String, Entity<Terminal>), String> {
        let cwd = self.state.target_path(&target).ok_or("Unknown workspace.")?;
        let profile = match &launch {
            Launch::Agent(p) => Some(p.id.clone()),
            Launch::Shell => None,
        };
        let (provider, account) = match &launch {
            Launch::Agent(p) if p.builtin => (Some(p.provider), Some(format!("{} · default", p.provider.label()).into())),
            Launch::Agent(p) => (Some(p.provider), Some(p.label().into())),
            Launch::Shell => (None, None),
        };
        let session_id = uuid::Uuid::new_v4().to_string();
        let otel_status = if provider.is_some() { otel::Status::Checking } else { otel::Status::Shell };
        let spec = process_spec(&launch, &self.state.settings, Some(&session_id));
        let chat_log = match &launch {
            Launch::Agent(p) => Some(ChatLog::new(p.provider, p.dir.clone(), cwd.clone(), session_id.clone())),
            Launch::Shell => None,
        };
        let spawned = terminal::spawn(spec, cwd.clone()).map_err(|err| format!("Cannot start terminal: {err}"))?;
        let style = self.style();
        let term = cx.new(|cx| Terminal::new(spawned, style, cx));
        cx.observe(&term, |_, _, cx| cx.notify()).detach();
        let chat = chat_log.map(|log| super::chat_view::ChatPane::new(log, cx));
        let id = self.next_id();
        let split_id = self.next_id();
        let panes = self.panes.entry(target.clone()).or_default();
        panes.tree = Some(match (panes.tree.take(), panes.focused) {
            (Some(tree), Some(focused)) if tree.contains(focused) => tree.insert(focused, id, Direction::Right, split_id),
            (Some(tree), _) => {
                let last = *tree.ids().last().unwrap_or(&id);
                tree.insert(last, id, Direction::Right, split_id)
            }
            (None, _) => PaneNode::Leaf(id),
        });
        panes.sessions.push(Session { id, uuid: session_id.clone(), term: term.clone(), provider, account, profile, otel_status, chat, show_chat: false });
        panes.maximized = None;
        panes.focused = Some(id);
        if let Launch::Agent(profile) = launch {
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
        cx.notify();
        Ok((session_id, term))
    }

    pub fn focus_pane(&mut self, target: &Target, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.active_target().as_ref() != Some(target) || self.view != MainView::Terminals {
            self.state.select(target);
            self.view = MainView::Terminals;
            self.save();
        }
        if let Some(panes) = self.panes.get_mut(target) {
            panes.focused = Some(id);
        }
        // Picking a terminal (e.g. in the sidebar) shows it, also from Git mode.
        self.mode = super::AppMode::Agents;
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Remember which pane was clicked, without moving keyboard focus.
    pub fn mark_focused(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(target) = self.state.active_target() else { return };
        if let Some(panes) = self.panes.get_mut(&target) {
            if panes.focused != Some(id) {
                panes.focused = Some(id);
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
            .is_some_and(|s| s.provider.is_some() && s.term.read(cx).activity() == crate::terminal::Activity::Working);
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
    pub fn remove_session(&mut self, target: &Target, id: u64, cx: &mut Context<Self>) {
        if let Some(panes) = self.panes.get_mut(target) {
            // Dropping the entity shuts the process down.
            panes.sessions.retain(|s| s.id != id);
            panes.tree = panes.tree.take().and_then(|t| t.remove(id));
            if panes.focused == Some(id) {
                panes.focused = panes.tree.as_ref().and_then(|t| t.ids().first().copied());
            }
            if panes.maximized == Some(id) || panes.sessions.len() < 2 {
                panes.maximized = None;
            }
        }
        cx.notify();
    }

    pub fn close_focused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.state.active_target() else { return };
        if let Some(id) = self.panes.get(&target).and_then(|p| p.focused) {
            self.close_pane(&target, id, window, cx);
        }
    }

    pub fn cycle_pane(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.state.active_target() else { return };
        let Some(panes) = self.panes.get(&target) else { return };
        let ids = panes.tree.as_ref().map(PaneNode::ids).unwrap_or_default();
        if ids.is_empty() {
            return;
        }
        let at = panes.focused.and_then(|f| ids.iter().position(|i| *i == f)).unwrap_or(0) as isize;
        let next = ids[(at + step).rem_euclid(ids.len() as isize) as usize];
        self.focus_pane(&target, next, window, cx);
    }

    pub fn move_pane(&mut self, source: u64, onto: u64, direction: Direction, cx: &mut Context<Self>) {
        let Some(target) = self.state.active_target() else { return };
        let split_id = self.next_id();
        if let Some(panes) = self.panes.get_mut(&target) {
            panes.tree = panes.tree.take().map(|t| t.move_pane(source, onto, direction, split_id));
            panes.focused = Some(source);
        }
        cx.notify();
    }

    /// Show one pane alone; a second click restores the split layout.
    pub fn toggle_maximize(&mut self, target: &Target, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panes) = self.panes.get_mut(target) {
            panes.maximized = if panes.maximized == Some(id) { None } else { Some(id) };
            panes.focused = Some(id);
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    pub fn set_ratio(&mut self, split: u64, ratio: f32, cx: &mut Context<Self>) {
        let Some(target) = self.state.active_target() else { return };
        if let Some(tree) = self.panes.get_mut(&target).and_then(|p| p.tree.as_mut()) {
            tree.set_ratio(split, ratio);
            cx.notify();
        }
    }
}

impl Session {
    pub fn titles(&self, raw: &str) -> (SharedString, Option<SharedString>) {
        session_titles(self.account.as_ref(), raw)
    }
}

/// Name to show: the account for agents, plus the process title when it
/// says more than the agent's own name. Shells show their title.
fn session_titles(account: Option<&SharedString>, raw: &str) -> (SharedString, Option<SharedString>) {
    let clean = raw
        .trim_start_matches(|c: char| {
            ('\u{2800}'..='\u{28ff}').contains(&c) || ('\u{25d0}'..='\u{25d3}').contains(&c) || c == '\u{2733}' || c.is_whitespace()
        })
        .trim();
    let Some(account) = account.cloned() else {
        return (SharedString::from(raw.to_string()), None);
    };
    let generic = clean.is_empty()
        || ["claude", "claude code", "codex", "openai codex"].contains(&clean.to_lowercase().as_str())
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
    }
}
