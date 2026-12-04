//! "New worktree" dialog with a one-line branch name input, and worktree removal.

use super::text_field::TextField;
use super::Superior;
use crate::git;
use crate::state::Target;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, FocusHandle, KeyDownEvent, MouseButton, Window};

pub struct WorktreeDialog {
    pub workspace: String,
    pub branch: TextField,
    pub error: Option<String>,
    pub busy: bool,
    pub focus: FocusHandle,
}

impl Superior {
    pub fn open_worktree_dialog(&mut self, workspace: &str, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        window.focus(&focus);
        self.worktree_dialog = Some(WorktreeDialog {
            workspace: workspace.to_string(),
            branch: TextField::with_space('-'),
            error: None,
            busy: false,
            focus,
        });
        cx.notify();
    }

    fn close_worktree_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.worktree_dialog = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    fn create_worktree(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.worktree_dialog.as_mut() else { return };
        let branch = dialog.branch.text.trim().to_string();
        if !git::valid_branch(&branch) {
            dialog.error = Some("Enter a valid branch name, for example feat/login.".into());
            cx.notify();
            return;
        }
        let Some(repo) = self.state.workspace(&dialog.workspace).map(|w| w.path.clone()) else { return };
        dialog.busy = true;
        dialog.error = None;
        let workspace = dialog.workspace.clone();
        let task = cx.background_executor().spawn({
            let branch = branch.clone();
            async move { git::add_worktree(&repo, &branch) }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(path) => {
                        this.state.add_worktree(&workspace, branch, path);
                        this.save();
                        this.refresh_branches();
                        this.worktree_dialog = None;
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

    /// `git worktree remove`; git refuses when the worktree has changes.
    pub fn remove_worktree(&mut self, target: &Target, cx: &mut Context<Self>) {
        let Some(wt_id) = target.worktree.clone() else { return };
        let Some(ws) = self.state.workspace(&target.workspace) else { return };
        let Some(path) = ws.worktrees.iter().find(|w| w.id == wt_id).map(|w| w.path.clone()) else { return };
        let repo = ws.path.clone();
        let target = target.clone();
        let task = cx.background_executor().spawn(async move { git::remove_worktree(&repo, &path) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        this.stop_terminals(|pane_target| *pane_target == target, cx);
                        this.state.remove_worktree(&target.workspace, &wt_id);
                        this.save();
                        this.refresh_branches();
                    }
                    Err(err) => this.notice = Some(format!("Cannot remove worktree: {err}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn worktree_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        match k.key.as_str() {
            "escape" => return self.close_worktree_dialog(window, cx),
            "enter" => return self.create_worktree(cx),
            _ => {}
        }
        let Some(dialog) = self.worktree_dialog.as_mut().filter(|d| !d.busy) else { return };
        if !dialog.branch.key(k, || cx.read_from_clipboard().and_then(|c| c.text())) {
            return;
        }
        dialog.error = None;
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn render_worktree_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.worktree_dialog.as_ref()?;
        let project = self.state.workspace(&dialog.workspace).map(|w| w.name.clone()).unwrap_or_default();
        let input = dialog.branch.render("feat/my-change");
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
            .child(div().text_xs().text_color(theme::fg_muted()).child(format!(
                "Creates a separate checkout of {project}. An existing branch is checked out; a new name creates a branch from HEAD."
            )))
            .child(input)
            .children(dialog.error.clone().map(|e| div().text_xs().text_color(theme::danger()).child(e)))
            .child(div().text_xs().text_color(theme::fg_muted()).child(if dialog.busy {
                "Creating…"
            } else {
                "Enter creates, Esc cancels."
            }));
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
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.close_worktree_dialog(window, cx)))
                .child(panel)
                .into_any_element(),
        )
    }
}
