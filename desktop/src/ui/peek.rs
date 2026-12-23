//! Peek: an agent's live terminal over the current tab, without moving to
//! its workspace. "Open" goes to its pane; ✕ or a click outside closes peek.
//! Idea from herdr-app's peek (Apache-2.0).

use super::widgets::{button, outlined};
use super::Superior;
use crate::icons::provider_icon;
use crate::theme;
use gpui::{div, prelude::*, px, relative, AnyElement, Context, FontWeight, MouseButton, Window};

impl Superior {
    pub(super) fn open_peek(&mut self, uuid: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.find_session(uuid) else { return };
        let term = session.term.clone();
        self.peek = Some(uuid.to_string());
        crate::terminal::focus(&term, window, cx);
        cx.notify();
    }

    pub(super) fn close_peek(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.peek.take().is_some() {
            self.focus_active(window, cx);
            cx.notify();
        }
    }

    pub(super) fn render_peek(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let uuid = self.peek.clone()?;
        let Some(session) = self.find_session(&uuid) else {
            self.peek = None;
            return None;
        };
        let term = session.term.clone();
        let activity = session.activity(cx);
        let (title, detail) = session.titles(&term.read(cx).title);
        let provider = session.provider;
        let role = self.agent_team.get(&uuid).and_then(|(_, role)| role.clone());
        let (color, state) = super::sidebar::activity_style(activity);
        let open_uuid = uuid.clone();
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(px(36.0))
            .px_3()
            .bg(theme::bar())
            .border_b_1()
            .border_color(theme::edge())
            .children(provider.map(|p| provider_icon(p, 14.0)))
            .child(div().font_weight(FontWeight::MEDIUM).child(title))
            .children(role.map(|r| div().text_xs().px_1p5().rounded_md().bg(theme::accent_bg()).child(r)))
            .child(div().flex_1().min_w_0().truncate().text_xs().text_color(theme::fg_muted()).children(detail))
            .child(div().flex().items_center().gap_1().text_xs().text_color(color).child(div().size_1p5().rounded_full().bg(color)).child(state))
            .child(outlined("peek-open", "Open").on_click(cx.listener(move |this, _, window, cx| {
                this.peek = None;
                this.focus_session(&open_uuid, window, cx);
            })))
            .child(button("peek-close", "✕").on_click(cx.listener(|this, _, window, cx| this.close_peek(window, cx))));
        let panel = div()
            .id("peek")
            .w(relative(0.82))
            .h(relative(0.82))
            .flex()
            .flex_col()
            .bg(theme::c(theme::term_bg()))
            .border_1()
            .border_color(theme::edge())
            .rounded_xl()
            .overflow_hidden()
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(bar)
            .child(div().flex_1().min_h_0().p_2().child(term));
        Some(
            div()
                .id("peek-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::backdrop())
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.close_peek(window, cx)))
                .child(panel)
                .into_any_element(),
        )
    }
}
