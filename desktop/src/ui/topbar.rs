//! Custom top bar: sidebar toggle, git branch + sync, and "+" for a new terminal.
//! On macOS it replaces the native title bar; the traffic lights sit on top of it.

use super::{AppMode, MainView, Superior};
use crate::icons::{forge_mark, icon};
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, MouseButton, Pixels, WindowControlArea};

pub const TOPBAR_HEIGHT: Pixels = px(38.0);

/// Room for the macOS traffic lights.
fn leading_inset() -> Pixels {
    if cfg!(target_os = "macos") {
        px(78.0)
    } else {
        px(8.0)
    }
}

fn icon_button(id: &'static str, glyph: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(26.0))
        .rounded_md()
        .text_color(theme::fg_dim())
        .cursor_pointer()
        .hover(|s| s.bg(theme::hover()).text_color(theme::fg()))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(glyph)
}

impl Superior {
    /// Settings page: only a way back and the title.
    fn render_settings_topbar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("topbar")
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .h(TOPBAR_HEIGHT)
            .pl(leading_inset())
            .pr_2()
            .bg(theme::bar())
            .border_b_1()
            .border_color(theme::edge())
            .window_control_area(WindowControlArea::Drag)
            .on_click(|event, window, _| {
                if event.click_count() == 2 {
                    window.titlebar_double_click();
                }
            })
            .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
            .child(
                div().absolute().inset_0().flex().items_center().justify_center().text_color(theme::fg_dim()).child("Settings"),
            )
            .child(
                icon_button("settings-back", "←")
                    .w_auto()
                    .px_2()
                    .gap_1()
                    .child(div().text_xs().child("Back"))
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_settings(window, cx))),
            )
            .into_any_element()
    }

    pub(super) fn render_topbar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.view == MainView::Settings {
            return self.render_settings_topbar(cx);
        }
        let toggle_glyph = if self.state.sidebar_collapsed { "▢" } else { "◧" };
        let agents = self.mode == AppMode::Agents;
        let forge = self.active_forge().map(|(integration, _)| integration.forge);
        let git = if agents { self.render_git_controls(cx) } else { None };
        let segment = |id: &'static str, glyph: &'static str, active: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .w(px(40.0))
                .h(px(24.0))
                .rounded_md()
                .cursor_pointer()
                .when(active, |el| el.bg(theme::panel()).shadow_sm())
                .when(!active, |el| el.hover(|s| s.bg(theme::edge())))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(icon(glyph, 14.0, if active { theme::accent() } else { theme::fg_muted() }))
        };
        let segmented = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .right_0()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .flex()
                    .gap_0p5()
                    .p_0p5()
                    .rounded_lg()
                    .bg(theme::hover())
                    .child(
                        segment("mode-agents", "terminal", agents)
                            .tooltip(super::widgets::Tooltip::text("Agents"))
                            .on_click(cx.listener(|this, _, window, cx| this.set_mode(AppMode::Agents, window, cx))),
                    )
                    .child(
                        segment("mode-git", "branch", self.mode == AppMode::Git)
                            .tooltip(super::widgets::Tooltip::text("Git"))
                            .on_click(cx.listener(|this, _, window, cx| this.set_mode(AppMode::Git, window, cx))),
                    )
                    .children(forge.map(|forge| {
                        let active = self.mode == AppMode::Dashboard;
                        div()
                            .id("mode-dashboard")
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(40.0))
                            .h(px(24.0))
                            .rounded_md()
                            .cursor_pointer()
                            .when(active, |el| el.bg(theme::panel()).shadow_sm())
                            .when(!active, |el| el.hover(|s| s.bg(theme::edge())))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .tooltip(super::widgets::Tooltip::text(format!("{} dashboard", forge.label())))
                            .on_click(cx.listener(|this, _, window, cx| this.set_mode(AppMode::Dashboard, window, cx)))
                            .child(forge_mark(forge, 14.0, if active { theme::accent() } else { theme::fg_muted() }))
                    })),
            );
        div()
            .id("topbar")
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(TOPBAR_HEIGHT)
            .pl(leading_inset())
            .pr_2()
            .bg(theme::bar())
            .border_b_1()
            .border_color(theme::edge())
            .window_control_area(WindowControlArea::Drag)
            // macOS: double-click zooms or minimizes, per the system setting.
            .on_click(|event, window, _| {
                if event.click_count() == 2 {
                    window.titlebar_double_click();
                }
            })
            .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
            .child(
                icon_button("toggle-sidebar", toggle_glyph)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
            )
            .children(git)
            .child(segmented)
            .child(div().flex_1())
            .when(agents, |el| {
                el.child(
                    icon_button("new-terminal", "+")
                        .text_base()
                        .on_click(cx.listener(|this, _, window, cx| this.open_launcher(window, cx))),
                )
            })
            .child(self.render_profile_button(cx))
            .into_any_element()
    }
}
