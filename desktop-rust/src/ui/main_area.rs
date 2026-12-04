//! Center area: the active terminal, settings, or an empty state.

use super::widgets::{button, outlined};
use super::Superior;
use crate::theme;
use gpui::{div, prelude::*, AnyElement, Context, Window};

impl Superior {
    pub(super) fn render_main(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let notice = self.notice.clone().map(|text| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .px_3()
                .py_1()
                .bg(theme::danger_bg())
                .text_color(theme::danger())
                .text_xs()
                .child(text)
                .child(button("dismiss-notice", "×").on_click(cx.listener(|this, _, _, cx| {
                    this.notice = None;
                    cx.notify();
                })))
        });
        let body = if self.state.active().is_none() {
            self.empty_state(
                "Open a folder to start",
                "A workspace is a project folder. Its terminals and agents run inside it.",
                outlined("empty-open", "Open folder…")
                    .on_click(cx.listener(|this, _, window, cx| this.add_workspace_dialog(window, cx)))
                    .into_any_element(),
            )
        } else if let Some(panes) = self.state.active_target().and_then(|t| self.render_panes(&t, window, cx)) {
            div().flex_1().min_h_0().bg(theme::c(theme::term_bg())).child(panes).into_any_element()
        } else {
            self.empty_state(
                "No terminals here yet",
                "Click + in the top bar to start a shell or an agent.",
                outlined("empty-launch", "New terminal…")
                    .on_click(cx.listener(|this, _, window, cx| this.open_launcher(window, cx)))
                    .into_any_element(),
            )
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .children(notice)
            .child(body)
            .into_any_element()
    }

    fn empty_state(&self, title: &str, hint: &str, action: AnyElement) -> AnyElement {
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .bg(theme::c(theme::term_bg()))
            .child(div().text_lg().child(title.to_string()))
            .child(div().text_color(theme::fg_muted()).child(hint.to_string()))
            .child(div().pt_2().child(action))
            .into_any_element()
    }
}
