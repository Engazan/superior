//! Create and remove worktrees.

use super::settings_kit::{seg, segs};
use super::text_field::TextField;
use super::widgets::{outlined, Tooltip};
use super::Superior;
use crate::git::{self, BranchInfo, WorktreeBranch};
use crate::state::Target;
use crate::theme;
use gpui::{
    div, prelude::*, px, AnyElement, Context, FocusHandle, KeyDownEvent, MouseButton, PromptLevel,
    ScrollHandle, Window,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum BranchMode {
    New,
    Existing,
}

pub struct WorktreeDialog {
    workspace: String,
    mode: BranchMode,
    branch: TextField,
    filter: TextField,
    branches: Option<Result<Vec<BranchInfo>, String>>,
    loading_branches: bool,
    selected: Option<usize>,
    scroll: ScrollHandle,
    error: Option<String>,
    busy: bool,
    focus: FocusHandle,
}

impl WorktreeDialog {
    fn visible_branches(&self) -> impl Iterator<Item = (usize, &BranchInfo)> {
        let query = self.filter.text.trim().to_lowercase();
        self.branches
            .as_ref()
            .and_then(|branches| branches.as_ref().ok())
            .into_iter()
            .flatten()
            .enumerate()
            .filter(move |(_, branch)| query.is_empty() || branch.name.to_lowercase().contains(&query))
    }

    fn selected_branch(&self) -> Option<&BranchInfo> {
        self.visible_branches()
            .find(|(ix, branch)| Some(*ix) == self.selected && !branch.checked_out)
            .map(|(_, branch)| branch)
    }
}

impl Superior {
    pub fn open_worktree_dialog(
        &mut self,
        workspace: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .worktree_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.busy)
        {
            return;
        }
        let focus = cx.focus_handle();
        window.focus(&focus);
        self.worktree_dialog = Some(WorktreeDialog {
            workspace: workspace.to_string(),
            mode: BranchMode::New,
            branch: TextField::with_space('-'),
            filter: TextField::default(),
            branches: None,
            loading_branches: false,
            selected: None,
            scroll: ScrollHandle::new(),
            error: None,
            busy: false,
            focus,
        });
        cx.notify();
    }

    fn close_worktree_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .worktree_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.busy)
        {
            return;
        }
        self.worktree_dialog = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    fn set_worktree_branch_mode(
        &mut self,
        mode: BranchMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dialog) = self.worktree_dialog.as_mut().filter(|dialog| !dialog.busy) else {
            return;
        };
        if dialog.mode == mode {
            return;
        }
        dialog.mode = mode;
        dialog.error = None;
        window.focus(&dialog.focus);
        cx.notify();
        if mode == BranchMode::Existing
            && !dialog.loading_branches
            && !dialog.branches.as_ref().is_some_and(Result::is_ok)
        {
            let Some(repo) = self
                .state
                .workspace(&dialog.workspace)
                .map(|w| w.path.clone())
            else {
                return;
            };
            dialog.branches = None;
            dialog.loading_branches = true;
            let focus = dialog.focus.clone();
            let task = cx
                .background_executor()
                .spawn(async move { git::list_branches(&repo) });
            cx.spawn(async move |this, cx| {
                let branches = task.await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(dialog) = this
                        .worktree_dialog
                        .as_mut()
                        .filter(|dialog| dialog.focus == focus)
                    {
                        dialog.selected = None;
                        dialog.loading_branches = false;
                        dialog.branches = Some(branches);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    fn create_worktree(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.worktree_dialog.as_mut().filter(|dialog| !dialog.busy) else {
            return;
        };
        let branch = match dialog.mode {
            BranchMode::New => {
                let name = dialog.branch.text.trim();
                if !git::valid_branch(name) {
                    dialog.error =
                        Some("Enter a valid branch name, for example feat/login.".into());
                    cx.notify();
                    return;
                }
                WorktreeBranch::New(name.to_string())
            }
            BranchMode::Existing => {
                let Some(branch) = dialog.selected_branch() else {
                    return;
                };
                WorktreeBranch::Existing(branch.clone())
            }
        };
        let Some(repo) = self
            .state
            .workspace(&dialog.workspace)
            .map(|w| w.path.clone())
        else {
            return;
        };
        dialog.busy = true;
        dialog.error = None;
        let workspace = dialog.workspace.clone();
        let name = branch.local_name().to_owned();
        let task = cx
            .background_executor()
            .spawn(async move { git::add_worktree(&repo, &branch) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(path) => {
                        this.worktree_dialog = None;
                        if let Some(target) = this.state.add_worktree(&workspace, name, path) {
                            this.select_target(&target, window, cx);
                        }
                        this.refresh_branches();
                    }
                    Err(err) => {
                        if let Some(d) = this.worktree_dialog.as_mut() {
                            d.busy = false;
                            d.error = Some(err);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// `git worktree remove`. When the worktree has modified or untracked
    /// files, ask before deleting them with `--force`.
    pub fn remove_worktree(&mut self, target: &Target, force: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(wt_id) = target.worktree.clone() else { return };
        let Some(ws) = self.state.workspace(&target.workspace) else { return };
        let Some(worktree) = ws.worktrees.iter().find(|w| w.id == wt_id) else { return };
        let (path, branch) = (worktree.path.clone(), worktree.branch.clone());
        let repo = ws.path.clone();
        let target = target.clone();
        let task = cx.background_executor().spawn(async move { git::remove_worktree(&repo, &path, force) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(()) => {
                        this.stop_terminals(|pane_target| *pane_target == target, cx);
                        this.state.remove_worktree(&target.workspace, &wt_id);
                        this.save();
                        this.refresh_branches();
                    }
                    Err(git::RemoveWorktreeError::Changes) => {
                        let answer = window.prompt(
                            PromptLevel::Warning,
                            &format!("Remove the worktree {branch} with its changes?"),
                            Some("It has modified or untracked files. Removing it deletes them. Commits on the branch stay."),
                            &["Cancel", "Remove with changes"],
                            cx,
                        );
                        cx.spawn_in(window, async move |this, cx| {
                            if answer.await.ok() == Some(1) {
                                let _ = this.update_in(cx, |this, window, cx| this.remove_worktree(&target, true, window, cx));
                            }
                        })
                        .detach();
                    }
                    Err(git::RemoveWorktreeError::Failed(err)) => this.notice = Some(format!("Cannot remove worktree: {err}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn worktree_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        cx.stop_propagation();
        match k.key.as_str() {
            "escape" => return self.close_worktree_dialog(window, cx),
            "enter" => return self.create_worktree(window, cx),
            _ => {}
        }
        let Some(dialog) = self.worktree_dialog.as_mut().filter(|d| !d.busy) else {
            return;
        };
        if dialog.mode == BranchMode::Existing && matches!(k.key.as_str(), "up" | "down") {
            let available: Vec<_> = dialog
                .visible_branches()
                .enumerate()
                .filter_map(|(row, (ix, branch))| (!branch.checked_out).then_some((row, ix)))
                .collect();
            if !available.is_empty() {
                let prev = available
                    .iter()
                    .position(|(_, ix)| dialog.selected == Some(*ix));
                let next = match (k.key.as_str(), prev) {
                    ("up", Some(prev)) => prev.saturating_sub(1),
                    ("up", None) => available.len() - 1,
                    (_, Some(prev)) => (prev + 1).min(available.len() - 1),
                    (_, None) => 0,
                };
                let (row, ix) = available[next];
                dialog.selected = Some(ix);
                dialog.scroll.scroll_to_item(row);
                dialog.error = None;
                cx.notify();
            }
            return;
        }
        let input = match dialog.mode {
            BranchMode::New => &mut dialog.branch,
            BranchMode::Existing => &mut dialog.filter,
        };
        if !input.key(k, || cx.read_from_clipboard().and_then(|c| c.text())) {
            return;
        }
        if dialog.mode == BranchMode::Existing {
            dialog.selected = None;
            dialog.scroll.scroll_to_item(0);
        }
        dialog.error = None;
        cx.notify();
    }

    pub(super) fn render_worktree_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.worktree_dialog.as_ref()?;
        let project = self
            .state
            .workspace(&dialog.workspace)
            .map(|w| w.name.clone())
            .unwrap_or_default();
        let modes = segs(
            [
                (BranchMode::New, "New branch"),
                (BranchMode::Existing, "Existing branch"),
            ]
            .into_iter()
            .map(|(mode, label)| {
                seg(label, label, dialog.mode == mode).on_click(cx.listener(
                    move |this, _, window, cx| this.set_worktree_branch_mode(mode, window, cx),
                ))
            }),
        );
        let input = match dialog.mode {
            BranchMode::New => div()
                .flex()
                .flex_col()
                .gap_1p5()
                .child(dialog.branch.render("feat/my-change"))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::fg_muted())
                        .child("Start from the workspace checkout’s HEAD."),
                ),
            BranchMode::Existing => self.render_worktree_branches(dialog, cx),
        };
        let can_create = !dialog.busy
            && match dialog.mode {
                BranchMode::New => !dialog.branch.text.trim().is_empty(),
                BranchMode::Existing => dialog.selected_branch().is_some(),
            };
        let panel = div()
            .id("worktree-dialog")
            .w(px(440.0))
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::edge())
            .rounded_lg()
            .shadow_lg()
            .track_focus(&dialog.focus)
            .on_key_down(cx.listener(Self::worktree_key))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().child("New worktree"))
            .child(
                div()
                    .text_xs()
                    .text_color(theme::fg_muted())
                    .child(format!("Create a separate checkout of {project}.")),
            )
            .child(modes)
            .child(input)
            .children(
                dialog
                    .error
                    .clone()
                    .map(|e| div().text_xs().text_color(theme::danger()).child(e)),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        outlined("worktree-cancel", "Cancel")
                            .when(dialog.busy, |el| el.opacity(0.5))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_worktree_dialog(window, cx)
                            })),
                    )
                    .child(
                        outlined(
                            "worktree-create",
                            if dialog.busy {
                                "Creating…"
                            } else {
                                "Create worktree"
                            },
                        )
                        .when(can_create, |el| {
                            el.border_color(theme::accent())
                                .text_color(theme::fg())
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.create_worktree(window, cx)
                                }))
                        })
                        .when(!can_create, |el| el.opacity(0.5)),
                    ),
            );
        Some(
            div()
                .id("worktree-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::backdrop())
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.close_worktree_dialog(window, cx)),
                )
                .child(panel)
                .into_any_element(),
        )
    }

    fn render_worktree_branches(&self, dialog: &WorktreeDialog, cx: &Context<Self>) -> gpui::Div {
        let message = |text: String| {
            div()
                .px_2()
                .py_2()
                .text_xs()
                .text_color(theme::fg_muted())
                .child(text)
        };
        let list = match &dialog.branches {
            None => message("Loading branches…".into()).into_any_element(),
            Some(Err(error)) => div()
                .text_xs()
                .text_color(theme::danger())
                .child(error.clone())
                .into_any_element(),
            Some(Ok(_)) => {
                let mut branches = dialog.visible_branches().peekable();
                if branches.peek().is_none() {
                    message("No matching branches.".into()).into_any_element()
                } else {
                    div()
                        .id("worktree-branch-list")
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .max_h(px(190.0))
                        .overflow_y_scroll()
                        .track_scroll(&dialog.scroll)
                        .children(branches.map(|(ix, branch)| {
                            let selected = dialog.selected == Some(ix);
                            div()
                                .id(("worktree-branch", ix))
                                .flex()
                                .flex_none()
                                .items_center()
                                .gap_2()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .when(selected, |row| row.bg(theme::accent_bg()))
                                .tooltip(Tooltip::text(branch.name.clone()))
                                .when(!branch.checked_out && !dialog.busy, |row| {
                                    row.cursor_pointer()
                                        .hover(|s| s.bg(theme::hover()))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            if let Some(dialog) =
                                                this.worktree_dialog.as_mut().filter(|d| !d.busy)
                                            {
                                                dialog.selected = Some(ix);
                                                dialog.error = None;
                                                window.focus(&dialog.focus);
                                                cx.notify();
                                            }
                                        }))
                                })
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .when(branch.checked_out, |name| {
                                            name.text_color(theme::fg_muted())
                                        })
                                        .child(branch.name.clone()),
                                )
                                .children((branch.checked_out || branch.remote).then(|| {
                                    div().text_xs().text_color(theme::fg_muted()).child(
                                        if branch.checked_out {
                                            "Checked out"
                                        } else {
                                            "Remote"
                                        },
                                    )
                                }))
                        }))
                        .into_any_element()
                }
            }
        };
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(dialog.filter.render("Filter branches"))
            .child(list)
    }
}
