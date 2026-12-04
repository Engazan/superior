//! Center area: the active terminal, settings, or an empty state.

use super::widgets::{button, outlined};
use super::Superior;
use crate::theme;
use crate::icons::{provider_icon, terminal_icon};
use gpui::{div, prelude::*, px, AnyElement, Context, Window};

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
            let quick = self.quick_launch(cx);
            self.empty_state("Start something here", "Pick a shell or an agent account. Cmd+T opens the full list.", quick)
        };
        let tabs = self.state.active_target().filter(|_| self.state.active().is_some()).and_then(|t| self.render_tab_bar(&t, cx));
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .children(notice)
            .children(tabs)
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

    /// Cards for the shell and every agent account, with the usage left.
    fn quick_launch(&self, cx: &mut Context<Self>) -> AnyElement {
        let cards = self.choices().into_iter().enumerate().map(|(ix, choice)| {
            let usage = choice.profile.as_deref().and_then(|p| self.usage_badges(p));
            let launch = choice.launch.clone();
            div()
                .id(("quick-launch", ix))
                .flex()
                .flex_none()
                .items_center()
                .gap_2p5()
                .w(px(296.0))
                .h(px(54.0))
                .px_3()
                .py_2()
                .rounded_lg()
                .border_1()
                .border_color(theme::edge())
                .bg(theme::panel())
                .cursor_pointer()
                .hover(|s| s.border_color(theme::accent()).bg(theme::hover()))
                .on_click(cx.listener(move |this, _, window, cx| this.launch(launch.clone(), window, cx)))
                .child(match choice.provider {
                    Some(p) => provider_icon(p, 18.0),
                    None => terminal_icon(18.0),
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().font_weight(gpui::FontWeight::MEDIUM).child(choice.title))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().min_w_0().truncate().text_xs().text_color(theme::fg_muted()).child(choice.detail))
                                .children(usage),
                        ),
                )
        });
        div()
            .id("quick-launch")
            .flex()
            .flex_wrap()
            .justify_center()
            .gap_2()
            .w(px(604.0))
            .max_h(px(420.0))
            .overflow_y_scroll()
            .children(cards)
            .into_any_element()
    }
}
