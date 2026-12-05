//! Top bar git controls: "Init git", or the current branch (click to switch)
//! plus one sync button that offers Fetch, then Pull or Push as needed.

use super::widgets::Tooltip;
use super::{AppMode, Superior};
use crate::git::{self, SyncAction, SyncStatus};
use crate::gitdata::{self, FileCounts};
use crate::icons::icon;
use crate::state::Target;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, MouseButton, Task};

#[derive(Default)]
pub struct GitState {
    /// `None` when the folder is not a git repository.
    pub status: Option<SyncStatus>,
    pub loaded: bool,
    pub busy: bool,
    status_task: Option<Task<()>>,
    file_counts: Option<FileCounts>,
    counting_files: bool,
}

impl Superior {
    pub(super) fn git_enabled(&self, target: &Target) -> bool {
        self.state.workspace(&target.workspace).is_some_and(|ws| self.state.layout_for(ws).is_enabled(AppMode::Git))
    }

    /// Read branch and ahead/behind counts in the background.
    pub fn refresh_git(&mut self, target: &Target, cx: &mut Context<Self>) {
        if !self.git_enabled(target) {
            return;
        }
        let Some(path) = self.state.target_path(target) else { return };
        let entry = self.git.entry(target.clone()).or_default();
        let target = target.clone();
        let task = cx.background_executor().spawn(async move { git::sync_status(&path) });
        entry.status_task = Some(cx.spawn(async move |this, cx| {
            let status = task.await;
            let _ = this.update(cx, |this, cx| {
                let Some(entry) = this.git.get_mut(&target) else { return };
                entry.status_task = None;
                let changed = !entry.loaded || entry.status != status;
                let branch_changed = entry.status.as_ref().map(|s| &s.branch) != status.as_ref().map(|s| &s.branch);
                entry.status = status;
                entry.loaded = true;
                if branch_changed {
                    this.refresh_branches();
                }
                this.refresh_git_file_counts(&target, cx);
                if changed {
                    cx.notify();
                }
            });
        }));
    }

    pub(super) fn poll_active_git(&mut self, cx: &mut Context<Self>) {
        if self.mode != super::AppMode::Agents || self.view != super::MainView::Terminals {
            return;
        }
        let Some(target) = self.state.active_target() else { return };
        if self.git.get(&target).is_some_and(|state| state.busy || state.status_task.is_some()) {
            return;
        }
        self.refresh_git(&target, cx);
    }

    fn refresh_git_file_counts(&mut self, target: &Target, cx: &mut Context<Self>) {
        if !self.git_enabled(target) {
            return;
        }
        let Some(path) = self.state.target_path(target) else { return };
        let Some(state) = self.git.get_mut(target) else { return };
        if state.counting_files || state.status.is_none() {
            return;
        }
        state.counting_files = true;
        let target = target.clone();
        let task = cx.background_executor().spawn(async move { gitdata::file_counts(&path).ok() });
        cx.spawn(async move |this, cx| {
            let counts = task.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.git.get_mut(&target) else { return };
                state.counting_files = false;
                if state.file_counts != counts {
                    state.file_counts = counts;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn refresh_active_git(&mut self, cx: &mut Context<Self>) {
        if let Some(target) = self.state.active_target() {
            self.refresh_git(&target, cx);
        }
    }

    /// Run a git command off the main thread, then refresh the state.
    pub fn run_git<F>(&mut self, target: &Target, what: &'static str, op: F, cx: &mut Context<Self>)
    where
        F: FnOnce(&std::path::Path) -> Result<(), String> + Send + 'static,
    {
        let Some(path) = self.state.target_path(target) else { return };
        self.git.entry(target.clone()).or_default().busy = true;
        cx.notify();
        let target = target.clone();
        let task = cx.background_executor().spawn(async move { op(&path) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.git.entry(target.clone()).or_default().busy = false;
                if let Err(err) = result {
                    this.notice = Some(format!("{what} failed: {}", err.lines().last().unwrap_or(&err)));
                }
                this.refresh_git(&target, cx);
                this.refresh_branches();
                if this.mode == super::AppMode::Git {
                    this.reload_git_view(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn sync_click(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.state.active_target() else { return };
        let Some(status) = self.git.get(&target).and_then(|g| g.status.clone()) else { return };
        match status.action() {
            Some(SyncAction::Fetch) => self.run_git(&target, "Fetch", |p| git::fetch(p), cx),
            Some(SyncAction::Pull) => self.run_git(&target, "Pull", |p| git::pull(p), cx),
            Some(SyncAction::Push) => self.run_git(&target, "Push", move |p| git::push(p, &status), cx),
            None => {}
        }
    }

    pub(super) fn render_git_controls(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let target = self.state.active_target()?;
        let state = self.git.get(&target).filter(|g| g.loaded)?;
        let busy = state.busy;
        let stop = |el: gpui::Stateful<gpui::Div>| el.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let pill = |id: &'static str| {
            div()
                .id(id)
                .flex()
                .flex_none()
                .items_center()
                .gap_1p5()
                .h(px(26.0))
                .px_2()
                .rounded_md()
                .text_xs()
                .text_color(theme::fg_dim())
                .cursor_pointer()
                .hover(|s| s.bg(theme::hover()).text_color(theme::fg()))
        };

        let Some(status) = state.status.clone() else {
            let init_target = target.clone();
            return Some(
                stop(pill("git-init"))
                    .border_1()
                    .border_color(theme::edge())
                    .child(icon("branch", 13.0, theme::fg_muted()))
                    .child(if busy { "Initializing…" } else { "Init git" })
                    .on_click(cx.listener(move |this, _, _, cx| this.run_git(&init_target, "git init", |p| git::init(p), cx)))
                    .into_any_element(),
            );
        };

        let branch_label = status.branch.clone().unwrap_or_else(|| "detached".into());
        let branch = stop(pill("git-branch"))
            .child(icon("branch", 13.0, theme::fg_muted()))
            .child(div().max_w(px(220.0)).truncate().child(branch_label))
            .child(div().text_color(theme::fg_muted()).child("▾"))
            .on_click(cx.listener(|this, _, window, cx| this.open_branch_picker(window, cx)));

        let sync = status.action().map(|action| {
            let (name, count, tip) = match action {
                SyncAction::Fetch => ("fetch", 0, "Fetch from remote".to_string()),
                SyncAction::Pull => ("pull", status.behind, format!("Pull {} commit(s)", status.behind)),
                SyncAction::Push if !status.has_upstream => ("push", 0, "Publish branch".to_string()),
                SyncAction::Push => ("push", status.ahead, format!("Push {} commit(s)", status.ahead)),
            };
            let color = if busy {
                theme::fg_muted()
            } else if action == SyncAction::Fetch {
                theme::fg_dim()
            } else {
                theme::accent()
            };
            stop(pill("git-sync"))
                .tooltip(Tooltip::text(if busy { "Working…".to_string() } else { tip }))
                .child(icon(name, 14.0, color))
                .when(count > 0, |el| el.child(div().text_color(color).child(count.to_string())))
                .when(!busy, |el| el.on_click(cx.listener(|this, _, _, cx| this.sync_click(cx))))
        });

        let file_counts = state.file_counts.map(|counts| {
            let total = counts.changed + counts.deleted;
            let unit = if total == 1 { "file" } else { "files" };
            div()
                .id("git-file-counts")
                .flex()
                .flex_none()
                .items_center()
                .gap_1p5()
                .px_1()
                .text_xs()
                .tooltip(Tooltip::text(format!(
                    "{total} uncommitted {unit}. + Added or changed. − Deleted."
                )))
                .child(
                    div()
                        .text_color(if counts.changed == 0 { theme::fg_muted() } else { theme::status() })
                        .child(format!("+{}", counts.changed)),
                )
                .child(
                    div()
                        .text_color(if counts.deleted == 0 { theme::fg_muted() } else { theme::danger() })
                        .child(format!("−{}", counts.deleted)),
                )
        });

        Some(div().flex().items_center().gap_1().child(branch).children(sync).children(file_counts).into_any_element())
    }
}
