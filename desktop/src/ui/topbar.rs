//! Custom top bar: sidebar toggle, git branch + sync, "+" for a new terminal,
//! and at the far right a toggle of the right sidebar when it holds a module.
//! On macOS it replaces the native title bar; the traffic lights sit on top of it.

use super::{file_explorer::FileDrag, AppMode, MainView, Superior};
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

/// A "+" drawn with two bars. A text "+" sits off center: font metrics push it.
fn plus_glyph(size: Pixels, stroke: Pixels, color: gpui::Hsla) -> gpui::Div {
    let offset = (size - stroke) / 2.0;
    div()
        .relative()
        .size(size)
        .child(div().absolute().left_0().top(offset).w(size).h(stroke).rounded_full().bg(color))
        .child(div().absolute().top_0().left(offset).h(size).w(stroke).rounded_full().bg(color))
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
            .bg(theme::bar_fill())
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
        let git = if agents && self.workspace_panels().contains(&AppMode::Git) {
            self.render_git_controls(cx)
        } else {
            None
        };
        let panels = self.workspace_panels().iter().filter_map(|&panel| {
            let active = self.mode == panel;
            let color = if active { theme::accent() } else { theme::fg_muted() };
            let (id, glyph, label) = match panel {
                AppMode::Agents => ("mode-agents", icon("terminal", 14.0, color), panel.label().to_string()),
                AppMode::Git => ("mode-git", icon("branch", 14.0, color), panel.label().to_string()),
                AppMode::Files => ("mode-files", icon("folder", 14.0, color), panel.label().to_string()),
                AppMode::Projects => {
                    forge?;
                    ("mode-projects", icon("project", 14.0, color), panel.label().to_string())
                }
                AppMode::Dashboard => {
                    let forge = forge?;
                    ("mode-dashboard", forge_mark(forge, 14.0, color), format!("{} dashboard", forge.label()))
                }
            };
            Some(div()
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
                .when(panel == AppMode::Agents && self.mode == AppMode::Files, |el| {
                    el.on_drag_move(cx.listener(|this, event: &gpui::DragMoveEvent<FileDrag>, window, cx| {
                        if event.bounds.contains(&event.event.position) {
                            this.set_mode(AppMode::Agents, window, cx);
                        }
                    }))
                })
                .tooltip(super::widgets::Tooltip::text(label))
                .on_click(cx.listener(move |this, _, window, cx| this.set_mode(panel, window, cx)))
                .child(glyph))
        });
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
                    .children(panels),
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
            .bg(theme::bar_fill())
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
                let tip = match self.key_hint("new-terminal") {
                    k if k.is_empty() => "New terminal".to_string(),
                    k => format!("New terminal ({k})"),
                };
                el.child(
                    div()
                        .id("new-terminal")
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(24.0))
                        .rounded_lg()
                        .bg(theme::accent_fill())
                        .cursor_pointer()
                        .hover(|s| s.bg(gpui::Hsla { a: 0.22, ..theme::accent() }))
                        .active(|s| s.bg(gpui::Hsla { a: 0.32, ..theme::accent() }))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .tooltip(super::widgets::Tooltip::text(tip))
                        .child(plus_glyph(px(10.0), px(2.0), theme::accent()))
                        .on_click(cx.listener(|this, _, window, cx| this.open_launcher(window, cx))),
                )
            })
            .child(self.render_profile_button(cx))
            .when(self.has_right_modules(), |el| {
                let open = self.right_sidebar_open();
                let tip = if open { "Hide the right sidebar" } else { "Show the right sidebar" };
                el.child(
                    icon_button("toggle-right-sidebar", if open { "◨" } else { "▢" })
                        .tooltip(super::widgets::Tooltip::text(tip))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_right_sidebar(cx))),
                )
            })
            .into_any_element()
    }
}
