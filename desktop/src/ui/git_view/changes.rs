//! Changes tab: changed files, the selected file's diff and the commit box.

use super::{DiffState, Superior};
use crate::gitdata::{self, FileChange};
use crate::icons::icon;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, Hsla, KeyDownEvent, MouseButton, Window};

pub fn status_color(status: char) -> Hsla {
    match status {
        'A' | '?' => theme::status(),
        'D' => theme::danger(),
        'U' => theme::warn(),
        _ => theme::c(0xd29922),
    }
}

/// "docs/ordering/" muted, "01-use-cases.md" normal.
pub fn path_label(path: &str) -> gpui::Div {
    let (dir, name) = match path.rfind('/') {
        Some(i) => (&path[..=i], &path[i + 1..]),
        None => ("", path),
    };
    div()
        .flex()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .child(div().flex_shrink_1().min_w_0().truncate().text_color(theme::fg_muted()).child(dir.to_string()))
        .child(div().flex_none().child(name.to_string()))
}

pub fn status_badge(status: char) -> gpui::Div {
    let color = status_color(status);
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(16.0))
        .rounded_sm()
        .border_1()
        .border_color(color)
        .text_color(color)
        .text_size(px(10.0))
        .child(if status == '?' { "+".to_string() } else { status.to_string() })
}

impl Superior {
    fn select_change(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.git_view.selected_change = Some(ix);
        self.load_change_diff(cx);
        cx.notify();
    }

    fn commit(&mut self, cx: &mut Context<Self>) {
        let Some((target, path)) = self.active_repo() else { return };
        let title = self.git_view.summary.text.trim().to_string();
        if title.is_empty() || self.git_view.changes.is_empty() || self.git_view.committing {
            return;
        }
        let body = self.git_view.description.text.clone();
        self.git_view.committing = true;
        let task = cx.background_executor().spawn(async move { gitdata::commit_all(&path, &title, &body) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.git_view.committing = false;
                match result {
                    Ok(()) => {
                        this.git_view.summary.text.clear();
                        this.git_view.description.text.clear();
                    }
                    Err(err) => this.notice = Some(format!("Commit failed: {}", err.lines().last().unwrap_or(&err))),
                }
                this.refresh_git(&target, cx);
                this.reload_git_view(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn commit_box_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        let in_summary = self.git_view.summary_focus.is_focused(window);
        if k.key == "enter" && (k.modifiers.platform || k.modifiers.control || in_summary) {
            self.commit(cx);
        } else if k.key == "tab" {
            let next = if in_summary { &self.git_view.description_focus } else { &self.git_view.summary_focus };
            window.focus(next, cx);
        } else {
            let field = if in_summary { &mut self.git_view.summary } else { &mut self.git_view.description };
            if !field.key(k, cx) {
                return;
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn render_changes_list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.git_view.selected_change;
        let rows = self.git_view.changes.iter().enumerate().map(|(ix, f): (usize, &FileChange)| {
            div()
                .id(("change", ix))
                .flex()
                .w_full()
                .items_center()
                .gap_2()
                .px_3()
                .py_1()
                .border_b_1()
                .border_color(theme::edge())
                .cursor_pointer()
                .when(selected == Some(ix), |el| el.bg(theme::hover()))
                .hover(|s| s.bg(theme::hover()))
                .on_click(cx.listener(move |this, _, _, cx| this.select_change(ix, cx)))
                .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                    this.select_change(ix, cx);
                    this.open_change_menu(Some(ix), e.position, cx);
                }))
                .child(div().flex_1().min_w_0().child(path_label(&f.path)))
                .child(status_badge(f.status))
        });
        let count = self.git_view.changes.len();
        let branch = self
            .state
            .active_target()
            .and_then(|t| self.git.get(&t))
            .and_then(|g| g.status.as_ref())
            .and_then(|s| s.branch.clone())
            .unwrap_or_else(|| "HEAD".into());
        let can_commit = count > 0 && !self.git_view.summary.text.trim().is_empty() && !self.git_view.committing;
        let summary_focused = self.git_view.summary_focus.is_focused(window);
        let description_focused = self.git_view.description_focus.is_focused(window);

        let commit_box = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap_2()
            .p_3()
            .border_t_1()
            .border_color(theme::edge())
            .on_key_down(cx.listener(Self::commit_box_key))
            .child(
                div()
                    .id("commit-summary")
                    .track_focus(&self.git_view.summary_focus)
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| window.focus(&this.git_view.summary_focus, cx)))
                    .child(self.git_view.summary.render_field("Summary (required)", summary_focused)),
            )
            .child(
                div()
                    .id("commit-description")
                    .track_focus(&self.git_view.description_focus)
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| window.focus(&this.git_view.description_focus, cx)))
                    .child(self.git_view.description.render_field("Description", description_focused)),
            )
            .child(
                div()
                    .id("commit-button")
                    .flex()
                    .justify_center()
                    .py_1p5()
                    .rounded_md()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .when(can_commit, |el| {
                        el.bg(theme::accent())
                            .text_color(theme::panel())
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| this.commit(cx)))
                    })
                    .when(!can_commit, |el| el.bg(theme::hover()).text_color(theme::fg_muted()))
                    .child(if self.git_view.committing { "Committing…".to_string() } else { format!("Commit to {branch}") }),
            );

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .id("changes-count")
                    .px_3()
                    .py_1p5()
                    .text_xs()
                    .text_color(theme::fg_muted())
                    .border_b_1()
                    .border_color(theme::edge())
                    // Right-click: stash or discard every change.
                    .when(count > 0, |el| {
                        el.on_mouse_down(MouseButton::Right, cx.listener(|this, e: &gpui::MouseDownEvent, _, cx| this.open_change_menu(None, e.position, cx)))
                    })
                    .child(format!("{count} changed file{}", if count == 1 { "" } else { "s" })),
            )
            .child(div().id("changes-list").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().children(rows).when(
                count == 0,
                |el| el.child(div().p_4().text_color(theme::fg_muted()).child("No local changes.")),
            ))
            .child(commit_box)
            .into_any_element()
    }

    pub(super) fn render_change_detail(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let file = self.git_view.selected_change.and_then(|i| self.git_view.changes.get(i)).cloned();
        let Some(file) = file else {
            return div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .text_color(theme::fg_muted())
                .child(icon("check", 28.0, theme::status()))
                .child("No local changes")
                .into_any_element();
        };
        let diff = if matches!(self.git_view.diff, DiffState::Empty) { None } else { Some(()) };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(self.render_diff_toolbar(&file.path, cx))
            .children(diff.map(|_| self.render_diff(cx)))
            .into_any_element()
    }
}
