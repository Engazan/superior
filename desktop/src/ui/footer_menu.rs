//! Order of the accounts in the footer (drag a chip onto another) and the
//! menu at the right end of the footer that shows or hides each account.

use super::widgets::toggle;
use super::Superior;
use crate::icons::provider_icon;
use crate::state::AgentProfile;
use crate::theme;
use gpui::{deferred, div, prelude::*, px, AnyElement, Context, FontWeight, MouseButton, SharedString};

/// Drag payload for a footer chip.
#[derive(Clone)]
pub struct DraggedAccount {
    pub id: String,
    pub label: SharedString,
}

/// Profiles in footer order: ids in `order` first, the rest as they come.
pub fn ordered<'a>(profiles: &'a [AgentProfile], order: &[String]) -> Vec<&'a AgentProfile> {
    let mut out: Vec<&AgentProfile> = order.iter().filter_map(|id| profiles.iter().find(|p| &p.id == id)).collect();
    out.extend(profiles.iter().filter(|p| !order.contains(&p.id)));
    out
}

/// Move `id` to the place of `onto` in the full order of `ids`.
pub fn moved(ids: Vec<String>, id: &str, onto: &str) -> Vec<String> {
    let (Some(from), Some(to)) = (ids.iter().position(|x| x == id), ids.iter().position(|x| x == onto)) else { return ids };
    let mut ids = ids;
    let item = ids.remove(from);
    ids.insert(to, item);
    ids
}

impl Superior {
    /// Drop the chip of `id` on the chip of `onto`.
    pub(super) fn move_footer_account(&mut self, id: &str, onto: &str, cx: &mut Context<Self>) {
        if id == onto {
            return;
        }
        let ids = ordered(&self.state.profiles, &self.state.footer_order).into_iter().map(|p| p.id.clone()).collect();
        self.state.footer_order = moved(ids, id, onto);
        self.save();
        cx.notify();
    }

    pub(super) fn toggle_footer_menu(&mut self, cx: &mut Context<Self>) {
        self.footer_menu ^= true;
        cx.notify();
    }

    fn set_footer_account(&mut self, id: &str, show: bool, cx: &mut Context<Self>) {
        if let Some(profile) = self.state.profiles.iter_mut().find(|p| p.id == id) {
            profile.show_usage = show;
        }
        self.save();
        if show {
            self.refresh_usage(crate::usage_cache::Refresh::Due, cx);
        }
        cx.notify();
    }

    pub(super) fn render_footer_menu(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.footer_menu {
            return None;
        }
        let profiles: Vec<AgentProfile> = ordered(&self.state.profiles, &self.state.footer_order).into_iter().cloned().collect();
        let shown = profiles.iter().filter(|p| p.show_usage && p.provider.has_usage()).count();
        let rows = profiles.into_iter().enumerate().map(|(ix, p)| {
            let has_usage = p.provider.has_usage();
            let id = p.id.clone();
            let on = p.show_usage && has_usage;
            div()
                .id(("footer-account", ix))
                .flex()
                .items_center()
                .gap_2p5()
                .px_2()
                .py_1p5()
                .rounded_md()
                .when(has_usage, |el| {
                    el.cursor_pointer()
                        .hover(|s| s.bg(theme::hover()))
                        .on_click(cx.listener(move |this, _, _, cx| this.set_footer_account(&id, !on, cx)))
                })
                .child(provider_icon(p.provider, 14.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().text_color(if has_usage { theme::fg() } else { theme::fg_muted() }).child(p.label()))
                        .when(!has_usage, |el| el.child(div().text_xs().text_color(theme::fg_muted()).child("No usage data"))),
                )
                .when(has_usage, |el| el.child(toggle(("footer-account-toggle", ix), on)))
        });
        let panel = div()
            .absolute()
            .right(px(8.0))
            .bottom(px(34.0))
            .w(px(300.0))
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
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_2()
                    .pt_1()
                    .pb_1p5()
                    .text_xs()
                    .text_color(theme::fg_muted())
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("ACCOUNTS IN FOOTER"))
                    .child(format!("{shown} shown")),
            )
            .children(rows)
            .child(
                div()
                    .mt_1()
                    .px_2()
                    .pt_1p5()
                    .pb_1()
                    .border_t_1()
                    .border_color(theme::edge())
                    .text_xs()
                    .text_color(theme::fg_muted())
                    .child("Drag an account in the footer to change the order."),
            );
        Some(
            deferred(
                div()
                    .id("footer-menu-backdrop")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.footer_menu = false;
                        cx.notify();
                    }))
                    .child(panel),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::Provider;
    use std::path::PathBuf;

    fn profile(id: &str) -> AgentProfile {
        AgentProfile { id: id.into(), provider: Provider::Claude, name: id.into(), dir: PathBuf::new(), builtin: false, show_usage: true, model: None }
    }

    #[test]
    fn footer_order_puts_known_ids_first() {
        let profiles = [profile("a"), profile("b"), profile("c")];
        let ids = |v: Vec<&AgentProfile>| v.into_iter().map(|p| p.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(ordered(&profiles, &[])), ["a", "b", "c"]);
        assert_eq!(ids(ordered(&profiles, &["c".into(), "gone".into()])), ["c", "a", "b"]);
    }

    #[test]
    fn moving_takes_the_place_of_the_target() {
        let ids = || vec!["a".to_string(), "b".into(), "c".into()];
        assert_eq!(moved(ids(), "a", "c"), ["b", "c", "a"]);
        assert_eq!(moved(ids(), "c", "a"), ["c", "a", "b"]);
        assert_eq!(moved(ids(), "x", "a"), ["a", "b", "c"]);
    }
}
