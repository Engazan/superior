//! Right-click menu of the Changes list: discard or reveal one file, or
//! stash or discard every change (on the "N changed files" line).

use super::Superior;
use crate::gitdata::{self, FileChange};
use crate::theme;
use gpui::{
    anchored, deferred, div, prelude::*, px, AnyElement, ClipboardItem, Context, Edges, MouseButton, Pixels, Point, PromptLevel, Window,
};

pub struct ChangeMenu {
    /// The file (index in the list); `None` is every change.
    pub file: Option<usize>,
    pub position: Point<Pixels>,
}

#[derive(Clone, Copy)]
enum Action {
    Discard,
    Reveal,
    CopyPath,
    StashAll,
    DiscardAll,
}

impl Superior {
    pub(super) fn open_change_menu(&mut self, file: Option<usize>, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.git_view.change_menu = Some(ChangeMenu { file, position });
        cx.notify();
    }

    fn run_change_action(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.git_view.change_menu.take() else { return };
        let Some((_, repo)) = self.active_repo() else { return };
        let file = menu.file.and_then(|ix| self.git_view.changes.get(ix)).cloned();
        match (action, file) {
            (Action::Discard, Some(file)) => self.confirm_discard(file, window, cx),
            (Action::Reveal, Some(file)) => {
                // A deleted file is not there: show its folder.
                let path = repo.join(&file.path);
                let shown = if path.exists() { path } else { path.parent().map(|p| p.to_path_buf()).unwrap_or(repo) };
                super::super::reveal::path_in_file_manager(&shown, window, cx);
            }
            (Action::CopyPath, Some(file)) => cx.write_to_clipboard(ClipboardItem::new_string(repo.join(&file.path).display().to_string())),
            (Action::StashAll, _) => self.run_change_job("Stash", move |repo| gitdata::stash_all(repo, "Stashed from Superior"), cx),
            (Action::DiscardAll, _) => self.confirm_discard_all(window, cx),
            _ => {}
        }
        cx.notify();
    }

    fn confirm_discard(&mut self, file: FileChange, window: &mut Window, cx: &mut Context<Self>) {
        let new = matches!(file.status, '?' | 'A');
        let question = if new { format!("Delete the new file {}?", file.path) } else { format!("Discard the changes to {}?", file.path) };
        let detail = if new { "The file is not in the last commit, so it is deleted. This cannot be undone." } else { "The file goes back to the last commit. This cannot be undone." };
        let answer = window.prompt(PromptLevel::Warning, &question, Some(detail), &["Cancel", "Discard"], cx);
        cx.spawn(async move |this, cx| {
            if answer.await.ok() == Some(1) {
                let _ = this.update(cx, |this, cx| this.run_change_job("Discard", move |repo| gitdata::discard(repo, &file), cx));
            }
        })
        .detach();
    }

    fn confirm_discard_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.git_view.changes.len();
        let question = format!("Discard all {count} changed file{}?", if count == 1 { "" } else { "s" });
        let detail = "Changed files go back to the last commit and new files are deleted. Ignored files stay. This cannot be undone; Stash all keeps the changes.";
        let answer = window.prompt(PromptLevel::Warning, &question, Some(detail), &["Cancel", "Discard all"], cx);
        cx.spawn(async move |this, cx| {
            if answer.await.ok() == Some(1) {
                let _ = this.update(cx, |this, cx| this.run_change_job("Discard", gitdata::discard_all, cx));
            }
        })
        .detach();
    }

    /// Run a git change in the background, then read the repository again.
    fn run_change_job<F>(&mut self, what: &'static str, job: F, cx: &mut Context<Self>)
    where
        F: FnOnce(&std::path::Path) -> Result<(), String> + Send + 'static,
    {
        let Some((target, repo)) = self.active_repo() else { return };
        let task = cx.background_executor().spawn(async move { job(&repo) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Err(err) = result {
                    this.notice = Some(format!("{what} failed: {}", err.lines().last().unwrap_or(&err)));
                }
                this.git_view.selected_change = None;
                this.refresh_git(&target, cx);
                this.reload_git_view(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn render_change_menu(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.git_view.change_menu.as_ref()?;
        let (title, items): (String, Vec<(&'static str, Action, bool)>) = match menu.file.and_then(|ix| self.git_view.changes.get(ix)) {
            Some(file) => (
                file.path.clone(),
                vec![
                    (super::super::reveal::LABEL, Action::Reveal, false),
                    ("Copy path", Action::CopyPath, false),
                    (if matches!(file.status, '?' | 'A') { "Delete file…" } else { "Discard changes…" }, Action::Discard, true),
                ],
            ),
            None => (
                format!("{} changed files", self.git_view.changes.len()),
                vec![("Stash all changes", Action::StashAll, false), ("Discard all changes…", Action::DiscardAll, true)],
            ),
        };
        let rows = items.into_iter().enumerate().map(|(ix, (label, action, danger))| {
            div()
                .flex_none()
                .when(danger, |el| el.mt_1().pt_1().border_t_1().border_color(theme::edge()))
                .child(
                    div()
                        .id(("change-menu", ix))
                        .px_2p5()
                        .py_1()
                        .rounded_md()
                        .cursor_pointer()
                        .text_color(if danger { theme::danger() } else { theme::fg() })
                        .hover(|s| s.bg(if danger { theme::danger_bg() } else { theme::hover() }))
                        .on_click(cx.listener(move |this, _, window, cx| this.run_change_action(action, window, cx)))
                        .child(label),
                )
        });
        let margin = px(8.0);
        let panel = div()
            .id("change-menu-panel")
            .w(px(260.0).min((window.viewport_size().width - margin * 2.0).max(px(0.0))))
            .flex()
            .flex_col()
            .p_1()
            .rounded_lg()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::edge())
            .shadow_lg()
            .text_sm()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().flex_none().px_2p5().pt_1().pb_1p5().text_xs().text_color(theme::fg_muted()).truncate().child(title))
            .children(rows);
        let close = |this: &mut Self, cx: &mut Context<Self>| {
            this.git_view.change_menu = None;
            cx.notify();
        };
        Some(
            deferred(
                div()
                    .id("change-menu-backdrop")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| close(this, cx)))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |this, _, _, cx| close(this, cx)))
                    .child(anchored().position(menu.position).snap_to_window_with_margin(Edges::all(margin)).child(panel)),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}
