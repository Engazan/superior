//! Commands without their own action type: the actions of the right-click
//! menus, the modes and git sync. Each has an id in `shortcuts::COMMANDS`,
//! so Settings → Keyboard shortcuts can give it keys. A command acts on the
//! active workspace, worktree, tab or terminal.

use super::Superior;
use crate::git::{self, SyncAction};
use crate::state::Target;
use crate::workspace_layout::AppMode;
use gpui::{ClipboardItem, Context, Window};

/// Run the command with this id (from `shortcuts::COMMANDS`).
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = superior, no_json)]
pub struct RunCommand(pub &'static str);

impl Superior {
    pub(super) fn run_command(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.state.active_target();
        let path = target.as_ref().and_then(|t| self.state.target_path(t));
        match id {
            "open-folder" => self.open_folder_dialog(cx),
            "new-worktree" => {
                if let Some(t) = target {
                    self.open_worktree_dialog(&t.workspace, window, cx);
                }
            }
            "rename-workspace" => {
                if let Some(t) = target {
                    // The name is edited in the sidebar: show it first.
                    if self.state.sidebar_collapsed {
                        self.toggle_sidebar(cx);
                    }
                    self.start_workspace_rename(&t.workspace, window, cx);
                }
            }
            "reveal-workspace" => {
                if let Some(path) = path {
                    super::reveal::path_in_file_manager(&path, window, cx);
                }
            }
            "copy-workspace-path" => {
                if let Some(path) = path {
                    cx.write_to_clipboard(ClipboardItem::new_string(path.display().to_string()));
                }
            }
            "remove-worktree" => {
                if let Some(t) = target.filter(|t| t.worktree.is_some()) {
                    self.remove_worktree(&t, false, window, cx);
                }
            }
            "workspace-layout" => {
                if let Some(t) = target {
                    self.show_settings(super::settings::SettingsSection::Layout, window, cx);
                    self.layout_workspace_id = Some(t.workspace);
                }
            }
            "command-palette" => self.toggle_palette(window, cx),
            "find-file" => self.toggle_file_finder(window, cx),
            "open-shortcuts" => self.show_settings(super::settings::SettingsSection::Shortcuts, window, cx),
            "rename-tab" | "move-tab-left" | "move-tab-right" => self.tab_command(id, window, cx),
            "maximize-pane" | "toggle-chat" => self.pane_command(id, window, cx),
            "arrange-panes" => {
                if let Some(target) = self.state.active_target() {
                    self.arrange_panes(&target, cx);
                }
            }
            "git-fetch" | "git-pull" | "git-push" => self.git_command(id, cx),
            mode => {
                let mode = match mode {
                    "mode-agents" => AppMode::Agents,
                    "mode-git" => AppMode::Git,
                    "mode-dashboard" => AppMode::Dashboard,
                    "mode-files" => AppMode::Files,
                    "mode-projects" => AppMode::Projects,
                    _ => return,
                };
                // A mode that the layout hides or that needs a forge stays closed.
                if self.available_mode(mode) == mode {
                    self.set_mode(mode, window, cx);
                }
            }
        }
        cx.notify();
    }

    /// Open Settings at `section`; an open Settings page stays open.
    pub(super) fn show_settings(&mut self, section: super::settings::SettingsSection, window: &mut Window, cx: &mut Context<Self>) {
        if self.view != super::MainView::Settings {
            self.toggle_settings(window, cx);
        }
        self.settings_section = section;
    }

    fn tab_command(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.state.active_target() else { return };
        let Some(panes) = self.panes.get(&target) else { return };
        let (ix, last) = (panes.active_tab, panes.tabs.len().saturating_sub(1));
        let Some(tab) = panes.tab().map(|t| t.id) else { return };
        match id {
            "rename-tab" => {
                let current = self.tab_label(&target, tab, cx);
                self.start_tab_rename(&target, tab, current, window, cx);
            }
            "move-tab-left" if ix > 0 => self.move_tab(&target, tab, ix - 1, cx),
            "move-tab-right" if ix < last => self.move_tab(&target, tab, ix + 1, cx),
            _ => {}
        }
    }

    /// Maximize or show the chat of the focused terminal.
    fn pane_command(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.state.active_target() else { return };
        let Some(pane) = self.panes.get(&target).and_then(|p| p.tab()).and_then(|t| t.maximized.or(t.focused)) else { return };
        if id == "maximize-pane" {
            self.toggle_maximize(&target, pane, window, cx);
        } else {
            self.toggle_chat(&target, pane, window, cx);
        }
    }

    /// Lay out the panes of the target's active tab as an even grid.
    pub(super) fn arrange_panes(&mut self, target: &Target, cx: &mut Context<Self>) {
        let count = self.panes.get(target).and_then(|p| p.tab()).map_or(0, |t| t.ids().len());
        let mut ids = (0..count).map(|_| self.next_id()).collect::<Vec<_>>().into_iter();
        let area = self.pane_area.get();
        let Some(panes) = self.panes.get_mut(target) else { return };
        let Some(tab) = panes.tabs.get_mut(panes.active_tab) else { return };
        tab.arrange(area, || ids.next().unwrap_or_default());
        self.save_terminals();
        cx.notify();
    }

    /// Fetch, pull or push the active workspace or worktree.
    fn git_command(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(target) = self.state.active_target() else { return };
        // Only a branch with a remote syncs; push also needs something to push.
        let Some(status) = self.git.get(&target).and_then(|g| g.status.clone()).filter(|s| s.has_remote && s.branch.is_some()) else {
            return;
        };
        match id {
            "git-fetch" => self.run_git(&target, "Fetch", git::fetch, cx),
            "git-pull" => self.run_git(&target, "Pull", git::pull, cx),
            _ if status.ahead > 0 || status.action() == Some(SyncAction::Push) => {
                self.run_git(&target, "Push", move |p| git::push(p, &status), cx)
            }
            _ => {}
        }
    }
}
