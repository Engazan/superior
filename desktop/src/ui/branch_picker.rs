//! Branch switcher opened from the top bar. ↑/↓ move, Enter switches, Esc closes.

use super::Superior;
use crate::git::{self, BranchInfo};
use crate::icons::icon;
use crate::state::Target;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, FocusHandle, KeyDownEvent, MouseButton, Window};

pub struct BranchPicker {
    pub target: Target,
    pub branches: Option<Result<Vec<BranchInfo>, String>>,
    pub selected: usize,
    pub focus: FocusHandle,
}

impl Superior {
    pub fn open_branch_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.state.active_target() else { return };
        let Some(path) = self.state.target_path(&target) else { return };
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.branch_picker = Some(BranchPicker { target, branches: None, selected: 0, focus });
        let task = cx.background_executor().spawn(async move { git::list_branches(&path) });
        cx.spawn(async move |this, cx| {
            let list = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(picker) = this.branch_picker.as_mut() {
                    picker.selected = list.as_ref().ok().and_then(|b| b.iter().position(|b| b.current)).unwrap_or(0);
                    picker.branches = Some(list);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn close_branch_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.branch_picker = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    fn pick_branch(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picker) = self.branch_picker.take() else { return };
        let branch = picker.branches.and_then(|b| b.ok()).and_then(|b| b.into_iter().nth(index));
        if let Some(branch) = branch.filter(|b| !b.current) {
            self.run_git(&picker.target, "Switch branch", move |p| git::switch(p, &branch), cx);
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    fn branch_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self
            .branch_picker
            .as_ref()
            .and_then(|p| p.branches.as_ref())
            .and_then(|b| b.as_ref().ok())
            .map_or(0, Vec::len);
        let Some(picker) = self.branch_picker.as_mut() else { return };
        match event.keystroke.key.as_str() {
            "escape" => self.close_branch_picker(window, cx),
            "up" if count > 0 => picker.selected = (picker.selected + count - 1) % count,
            "down" if count > 0 => picker.selected = (picker.selected + 1) % count,
            "enter" => {
                let ix = picker.selected;
                self.pick_branch(ix, window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn render_branch_picker(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let picker = self.branch_picker.as_ref()?;
        let selected = picker.selected;
        let body: AnyElement = match &picker.branches {
            None => div().p_3().text_xs().text_color(theme::fg_muted()).child("Loading branches…").into_any_element(),
            Some(Err(err)) => div().p_3().text_xs().text_color(theme::danger()).child(err.clone()).into_any_element(),
            Some(Ok(list)) => {
                let rows = list.iter().enumerate().map(|(ix, b)| {
                    div()
                        .id(("branch-row", ix))
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .py_1p5()
                        .rounded_md()
                        .cursor_pointer()
                        .when(ix == selected, |el| el.bg(theme::hover()))
                        .hover(|s| s.bg(theme::hover()))
                        .on_click(cx.listener(move |this, _, window, cx| this.pick_branch(ix, window, cx)))
                        .child(div().w(px(14.0)).children(b.current.then(|| icon("check", 13.0, theme::status()))))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(if b.remote { theme::fg_muted() } else { theme::fg() })
                                .child(b.name.clone()),
                        )
                        .when(b.remote, |el| el.child(div().text_xs().text_color(theme::fg_muted()).child("remote")))
                });
                div().id("branch-list").flex().flex_col().p_1().flex_1().min_h_0().overflow_y_scroll().children(rows).into_any_element()
            }
        };
        let panel = div()
            .id("branch-picker")
            .w(px(420.0))
            .max_h(px(480.0))
            .flex()
            .flex_col()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::edge())
            .rounded_lg()
            .shadow_lg()
            .overflow_hidden()
            .track_focus(&picker.focus)
            .on_key_down(cx.listener(Self::branch_key))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .py_3()
                    .border_b_1()
                    .border_color(theme::edge())
                    .child(icon("branch", 14.0, theme::fg_muted()))
                    .child("Switch branch"),
            )
            .child(body);
        Some(
            div()
                .id("branch-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .justify_center()
                .pt(px(80.0))
                .bg(theme::backdrop())
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.close_branch_picker(window, cx)))
                .child(panel)
                .into_any_element(),
        )
    }
}
