//! Tabs of a target (workspace or worktree): each tab has its own split
//! layout of terminal panes. The target keeps one flat list of sessions.

use super::text_field::TextField;
use super::{MainView, Session, Superior};
use crate::panes::PaneNode;
use crate::state::Target;
use crate::terminal::Activity;
use gpui::{Context, FocusHandle, KeyDownEvent, Window};
use serde::{Deserialize, Serialize};

pub use super::tab_menu::TabColor;

/// Select the tab at this index (0-based). Bound to Cmd+1…9.
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = superior, no_json)]
pub struct SelectTab(pub usize);

/// The terminal area before the first frame measures it.
pub const DEFAULT_AREA: (f32, f32) = (1600.0, 900.0);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tab {
    pub id: u64,
    /// Name the user gave the tab. `None` shows the focused pane's title.
    #[serde(default)]
    pub name: Option<String>,
    pub tree: Option<PaneNode>,
    pub focused: Option<u64>,
    /// A pane shown alone, filling the whole terminal area.
    pub maximized: Option<u64>,
    /// Background colour the user picked.
    #[serde(default)]
    pub color: Option<TabColor>,
}

impl Tab {
    pub fn new(id: u64) -> Self {
        Self { id, ..Self::default() }
    }

    pub fn ids(&self) -> Vec<u64> {
        self.tree.as_ref().map(PaneNode::ids).unwrap_or_default()
    }

    pub fn contains(&self, id: u64) -> bool {
        self.tree.as_ref().is_some_and(|t| t.contains(id))
    }

    /// Put `id` into the layout; see `add_in`. For paths without the real
    /// size of the terminal area, such as a restore.
    pub fn add(&mut self, id: u64, split_id: u64) {
        self.add_in(id, split_id, DEFAULT_AREA);
    }

    /// Put `id` into the largest pane of a `area` sized layout, so the
    /// panes grow into a grid in place of ever narrower columns.
    pub fn add_in(&mut self, id: u64, split_id: u64, area: (f32, f32)) {
        self.tree = Some(match self.tree.take() {
            Some(tree) => tree.insert_auto(id, split_id, area),
            None => PaneNode::Leaf(id),
        });
        self.maximized = None;
        self.focused = Some(id);
    }

    /// Lay out all panes as an even grid, in their current order.
    pub fn arrange(&mut self, area: (f32, f32), next_id: impl FnMut() -> u64) {
        self.tree = PaneNode::grid(&self.ids(), area, next_id);
        self.maximized = None;
    }

    /// Drop a pane from the layout. Returns `true` when the tab had it.
    pub fn remove(&mut self, id: u64) -> bool {
        if !self.contains(id) {
            return false;
        }
        self.tree = self.tree.take().and_then(|t| t.remove(id));
        if self.focused == Some(id) {
            self.focused = self.ids().first().copied();
        }
        if self.maximized == Some(id) || self.ids().len() < 2 {
            self.maximized = None;
        }
        true
    }
}

/// Inline rename of a tab in the tab bar.
pub struct TabRename {
    pub target: Target,
    pub tab: u64,
    pub field: TextField,
    pub focus: FocusHandle,
}

/// Terminals of one target and the tabs that tile them.
#[derive(Default)]
pub struct TargetPanes {
    pub sessions: Vec<Session>,
    pub tabs: Vec<Tab>,
    pub active_tab: usize,
}

impl TargetPanes {
    pub fn session(&self, id: u64) -> Option<&Session> {
        self.sessions.iter().find(|s| s.id == id)
    }

    pub fn tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active_tab)
    }

    pub fn tab_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active_tab)
    }

    /// The focused pane of the active tab.
    pub fn focused(&self) -> Option<u64> {
        self.tab().and_then(|t| t.focused)
    }

    pub fn tab_of(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.contains(id))
    }

    /// Activate the pane's tab and reveal the pane if another one is maximized.
    pub fn reveal_pane(&mut self, id: u64) -> bool {
        let Some(index) = self.tab_of(id) else { return false };
        self.active_tab = index;
        let tab = &mut self.tabs[index];
        tab.focused = Some(id);
        if tab.maximized != Some(id) {
            tab.maximized = None;
        }
        true
    }

    pub fn tab_index(&self, tab: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == tab)
    }

    /// Drop a pane from its tab. An empty tab closes, but the last tab stays.
    pub fn remove_pane(&mut self, id: u64) {
        let Some(ix) = self.tabs.iter_mut().position(|t| t.remove(id)) else { return };
        if self.tabs[ix].tree.is_none() && self.tabs.len() > 1 {
            self.remove_tab_at(ix);
        }
    }

    /// Move the tab at `from` to `to`; the same tab stays active.
    pub fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.tabs.len() || from == to {
            return;
        }
        let active = self.tab().map(|t| t.id);
        let tab = self.tabs.remove(from);
        self.tabs.insert(to.min(self.tabs.len()), tab);
        self.active_tab = active.and_then(|id| self.tab_index(id)).unwrap_or(0);
    }

    /// Put the panes of every tab into the first tab (tabs turned off).
    pub fn merge_tabs(&mut self, mut next_id: impl FnMut() -> u64) {
        if self.tabs.len() < 2 {
            return;
        }
        let rest: Vec<Tab> = self.tabs.drain(1..).collect();
        let first = &mut self.tabs[0];
        for id in rest.iter().flat_map(Tab::ids) {
            first.add(id, next_id());
        }
        self.active_tab = 0;
    }

    /// Remove a tab and keep the selection on a neighbour.
    pub fn remove_tab_at(&mut self, ix: usize) {
        if ix >= self.tabs.len() {
            return;
        }
        self.tabs.remove(ix);
        if self.active_tab > ix || self.active_tab >= self.tabs.len() {
            self.active_tab = self.active_tab.saturating_sub(1);
        }
    }

    /// The most urgent activity of the tab's agents and terminals.
    pub fn tab_activity(&self, tab: &Tab, cx: &gpui::App) -> Option<Activity> {
        let rank = |a: Activity| match a {
            Activity::Waiting => 4,
            Activity::Working => 3,
            Activity::Done => 2,
            Activity::Idle | Activity::Exited => 0,
        };
        tab.ids()
            .into_iter()
            .filter_map(|id| self.session(id))
            .filter(|s| s.provider.is_some())
            .map(|s| s.activity(cx))
            .max_by_key(|a| rank(*a))
            .filter(|a| rank(*a) > 0)
    }

    /// Check a restored layout: drop unknown panes and empty tabs.
    pub fn repair(&mut self, mut next_id: impl FnMut() -> u64) {
        let known: Vec<u64> = self.sessions.iter().map(|s| s.id).collect();
        for tab in &mut self.tabs {
            for id in tab.ids() {
                if !known.contains(&id) {
                    tab.remove(id);
                }
            }
            if tab.focused.is_none_or(|f| !tab.contains(f)) {
                tab.focused = tab.ids().first().copied();
            }
            if tab.maximized.is_some_and(|m| !tab.contains(m) || tab.ids().len() < 2) {
                tab.maximized = None;
            }
        }
        self.tabs.retain(|t| t.tree.is_some());
        // A session that no tab shows gets a tab of its own.
        let orphans: Vec<u64> = known.into_iter().filter(|id| self.tab_of(*id).is_none()).collect();
        if !orphans.is_empty() {
            let mut tab = Tab::new(next_id());
            for id in orphans {
                tab.add(id, next_id());
            }
            self.tabs.push(tab);
        }
        self.active_tab = self.active_tab.min(self.tabs.len().saturating_sub(1));
    }
}

impl Superior {
    /// Open a new, empty tab in the active target and show the launcher.
    pub fn new_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.state.active_target() else {
            self.add_workspace_dialog(window, cx);
            return;
        };
        if !self.state.settings.tabs_enabled {
            return self.open_launcher(window, cx);
        }
        let id = self.next_id();
        let panes = self.panes.entry(target).or_default();
        // An empty active tab is already a new tab.
        if panes.tab().is_none_or(|t| t.tree.is_some()) {
            let at = if panes.tabs.is_empty() { 0 } else { panes.active_tab + 1 };
            panes.tabs.insert(at, Tab::new(id));
            panes.active_tab = at;
        }
        self.view = MainView::Terminals;
        self.mode = super::AppMode::Agents;
        self.save_terminals();
        self.open_launcher(window, cx);
        cx.notify();
    }

    pub fn select_tab(&mut self, target: &Target, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panes) = self.panes.get_mut(target) else { return };
        if ix >= panes.tabs.len() {
            return;
        }
        panes.active_tab = ix;
        if self.state.active_target().as_ref() != Some(target) {
            self.select_target(target, window, cx);
        }
        self.view = MainView::Terminals;
        self.save_terminals();
        self.focus_active(window, cx);
        cx.notify();
    }

    pub fn cycle_tab(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.state.active_target() else { return };
        let Some(panes) = self.panes.get(&target) else { return };
        let len = panes.tabs.len() as isize;
        if len < 2 || !self.state.settings.tabs_enabled {
            // One tab: Ctrl+Tab keeps moving between its panes.
            return self.cycle_pane(step, window, cx);
        }
        let next = (panes.active_tab as isize + step).rem_euclid(len) as usize;
        self.select_tab(&target, next, window, cx);
    }

    /// Close from a × button: a tab with a working agent needs a second click.
    pub fn request_close_tab(&mut self, target: &Target, tab: u64, window: &mut Window, cx: &mut Context<Self>) {
        let working = self.panes.get(target).is_some_and(|panes| {
            panes.tabs.iter().find(|t| t.id == tab).is_some_and(|t| panes.tab_activity(t, cx) == Some(Activity::Working))
        });
        if working && self.state.settings.confirm_close_working && self.confirm_close != Some(tab) {
            self.confirm_close = Some(tab);
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_secs(4)).await;
                let _ = this.update(cx, |this, cx| {
                    if this.confirm_close == Some(tab) {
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
        self.close_tab(target, tab, window, cx);
    }

    /// Stop every terminal of the tab and remove it.
    pub fn close_tab(&mut self, target: &Target, tab: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panes) = self.panes.get_mut(target) else { return };
        let Some(ix) = panes.tab_index(tab) else { return };
        let ids = panes.tabs[ix].ids();
        for id in &ids { self.before_pane_close(target, *id, cx); }
        let Some(panes) = self.panes.get_mut(target) else { return };
        let mut closed = Vec::new();
        for session in panes.sessions.iter().filter(|s| ids.contains(&s.id)) {
            session.term.read(cx).stop();
            closed.push(session.uuid.clone());
        }
        panes.sessions.retain(|s| !ids.contains(&s.id));
        panes.remove_tab_at(ix);
        if self.tab_rename.as_ref().is_some_and(|r| r.tab == tab) {
            self.tab_rename = None;
        }
        self.close_children(&closed, cx);
        self.save_terminals();
        self.focus_active(window, cx);
        cx.notify();
    }

    pub fn close_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.state.active_target() else { return };
        if let Some(tab) = self.panes.get(&target).and_then(|p| p.tab()).map(|t| t.id) {
            self.request_close_tab(&target, tab, window, cx);
        }
    }

    /// Move a pane into another tab of `target` (`None`: a new tab).
    pub fn move_pane_to_tab(&mut self, target: &Target, pane: u64, tab: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        let (new_id, split_id) = (self.next_id(), self.next_id());
        let Some(panes) = self.panes.get_mut(target) else { return };
        let Some(from) = panes.tab_of(pane) else { return };
        if tab.is_some_and(|t| panes.tabs[from].id == t) || (tab.is_none() && panes.tabs[from].ids().len() < 2) {
            return;
        }
        panes.tabs[from].remove(pane);
        let to = match tab.and_then(|t| panes.tab_index(t)) {
            Some(ix) => ix,
            None => {
                panes.tabs.push(Tab::new(new_id));
                panes.tabs.len() - 1
            }
        };
        panes.tabs[to].add(pane, split_id);
        let to_id = panes.tabs[to].id;
        if panes.tabs[from].tree.is_none() {
            panes.remove_tab_at(from);
        }
        panes.active_tab = panes.tab_index(to_id).unwrap_or(0);
        self.save_terminals();
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Move a tab of `target` to a new place in the bar.
    pub fn move_tab(&mut self, target: &Target, tab: u64, to: usize, cx: &mut Context<Self>) {
        let Some(panes) = self.panes.get_mut(target) else { return };
        let Some(from) = panes.tab_index(tab) else { return };
        panes.move_tab(from, to);
        self.save_terminals();
        cx.notify();
    }

    pub fn set_tab_color(&mut self, target: &Target, tab: u64, color: Option<TabColor>, cx: &mut Context<Self>) {
        let Some(t) = self.panes.get_mut(target).and_then(|p| p.tabs.iter_mut().find(|t| t.id == tab)) else { return };
        t.color = color;
        self.save_terminals();
        cx.notify();
    }

    /// The name shown on a tab: the user's name, else the focused pane's title.
    pub fn tab_label(&self, target: &Target, tab: u64, cx: &gpui::App) -> String {
        let Some(panes) = self.panes.get(target) else { return String::new() };
        let Some(tab) = panes.tabs.iter().find(|t| t.id == tab) else { return String::new() };
        if let Some(name) = &tab.name {
            return name.clone();
        }
        match tab.focused.or_else(|| tab.ids().first().copied()).and_then(|id| panes.session(id)) {
            Some(session) => session.titles(&session.term.read(cx).title).0.to_string(),
            None => "New tab".into(),
        }
    }

    pub fn start_tab_rename(&mut self, target: &Target, tab: u64, current: String, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let field = TextField { text: current, ..TextField::default() };
        self.tab_rename = Some(TabRename { target: target.clone(), tab, field, focus });
        cx.notify();
    }

    /// Save the typed name. An empty name goes back to the pane's title.
    pub fn commit_tab_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rename) = self.tab_rename.take() else { return };
        let name = rename.field.text.trim().to_string();
        if let Some(tab) = self.panes.get_mut(&rename.target).and_then(|p| p.tabs.iter_mut().find(|t| t.id == rename.tab)) {
            tab.name = (!name.is_empty()).then_some(name);
        }
        self.save_terminals();
        self.focus_active(window, cx);
        cx.notify();
    }

    pub fn tab_rename_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        match k.key.as_str() {
            "escape" => {
                self.tab_rename = None;
                self.focus_active(window, cx);
            }
            "enter" => self.commit_tab_rename(window, cx),
            _ => {
                let Some(rename) = self.tab_rename.as_mut() else { return };
                if !rename.field.key(k, cx) {
                    return;
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: u64, panes: &[u64]) -> Tab {
        let mut tab = Tab::new(id);
        for (n, pane) in panes.iter().enumerate() {
            tab.add(*pane, 100 + id * 10 + n as u64);
        }
        tab
    }

    #[test]
    fn add_focuses_the_new_pane() {
        let t = tab(1, &[2, 3]);
        assert_eq!(t.ids(), vec![2, 3]);
        assert_eq!(t.focused, Some(3));
    }

    #[test]
    fn revealing_a_pane_switches_tabs_and_exposes_it() {
        let mut panes = TargetPanes { tabs: vec![tab(1, &[2]), tab(3, &[4, 5])], ..Default::default() };
        panes.tabs[1].maximized = Some(5);

        assert!(panes.reveal_pane(4));
        assert_eq!(panes.active_tab, 1);
        assert_eq!(panes.focused(), Some(4));
        assert_eq!(panes.tabs[1].maximized, None);

        panes.tabs[1].maximized = Some(4);
        assert!(panes.reveal_pane(4));
        assert_eq!(panes.tabs[1].maximized, Some(4));
        assert!(!panes.reveal_pane(99));
        assert_eq!(panes.focused(), Some(4));
    }

    #[test]
    fn removing_the_last_pane_closes_the_tab_but_not_the_last_tab() {
        let mut panes = TargetPanes { tabs: vec![tab(1, &[2]), tab(5, &[6])], active_tab: 1, ..Default::default() };
        panes.remove_pane(6);
        assert_eq!(panes.tabs.len(), 1);
        assert_eq!(panes.active_tab, 0);
        panes.remove_pane(2);
        assert_eq!(panes.tabs.len(), 1);
        assert!(panes.tabs[0].tree.is_none());
    }

    #[test]
    fn removing_a_tab_keeps_the_active_one() {
        let mut panes = TargetPanes { tabs: vec![tab(1, &[2]), tab(3, &[4]), tab(5, &[6])], active_tab: 2, ..Default::default() };
        panes.remove_tab_at(0);
        assert_eq!(panes.tab().map(|t| t.id), Some(5));
        panes.remove_tab_at(1);
        assert_eq!(panes.tab().map(|t| t.id), Some(3));
    }

    #[test]
    fn moving_a_tab_keeps_the_active_one() {
        let mut panes = TargetPanes { tabs: vec![tab(1, &[2]), tab(3, &[4]), tab(5, &[6])], active_tab: 0, ..Default::default() };
        panes.move_tab(0, 2);
        assert_eq!(panes.tabs.iter().map(|t| t.id).collect::<Vec<_>>(), vec![3, 5, 1]);
        assert_eq!(panes.tab().map(|t| t.id), Some(1));
        panes.move_tab(2, 9);
        assert_eq!(panes.tabs.iter().map(|t| t.id).collect::<Vec<_>>(), vec![3, 5, 1]);
        panes.move_tab(1, 0);
        assert_eq!(panes.tabs.iter().map(|t| t.id).collect::<Vec<_>>(), vec![5, 3, 1]);
        assert_eq!(panes.active_tab, 2);
    }

    #[test]
    fn merging_keeps_every_pane_in_one_tab() {
        let mut panes = TargetPanes { tabs: vec![tab(1, &[2, 3]), tab(4, &[5])], active_tab: 1, ..Default::default() };
        let mut n = 50;
        panes.merge_tabs(|| {
            n += 1;
            n
        });
        assert_eq!(panes.tabs.len(), 1);
        // 5 splits the largest pane, 2, so it comes after it.
        assert_eq!(panes.tabs[0].ids(), vec![2, 5, 3]);
        assert_eq!(panes.active_tab, 0);
    }

    #[test]
    fn colors_are_saved_by_name() {
        let t = Tab { color: Some(TabColor::Teal), ..Tab::new(1) };
        let json = serde_json::to_value(&t).unwrap();
        assert_eq!(json["color"], "teal");
        assert_eq!(serde_json::from_value::<Tab>(json).unwrap(), t);
    }

    #[test]
    fn remove_clears_focus_and_maximize() {
        let mut t = tab(1, &[2, 3]);
        t.maximized = Some(3);
        assert!(t.remove(3));
        assert_eq!(t.focused, Some(2));
        assert_eq!(t.maximized, None);
        assert!(!t.remove(9));
    }
}
