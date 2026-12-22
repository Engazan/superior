//! Right-click menu of a tab: rename, move, background colour, close.
//! Also the colours a tab can have.

use super::widgets::Tooltip;
use super::Superior;
use crate::state::Target;
use crate::theme;
use serde::{Deserialize, Serialize};
use gpui::{deferred, div, prelude::*, px, AnyElement, Context, MouseButton, Pixels, Point, Window};

/// Background colour of a tab, saved by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TabColor {
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Purple,
    Pink,
}

impl TabColor {
    pub const ALL: [TabColor; 8] = [
        TabColor::Red,
        TabColor::Orange,
        TabColor::Yellow,
        TabColor::Green,
        TabColor::Teal,
        TabColor::Blue,
        TabColor::Purple,
        TabColor::Pink,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TabColor::Red => "Red",
            TabColor::Orange => "Orange",
            TabColor::Yellow => "Yellow",
            TabColor::Green => "Green",
            TabColor::Teal => "Teal",
            TabColor::Blue => "Blue",
            TabColor::Purple => "Purple",
            TabColor::Pink => "Pink",
        }
    }

    fn rgb(self) -> u32 {
        match self {
            TabColor::Red => 0xe5534b,
            TabColor::Orange => 0xe8833a,
            TabColor::Yellow => 0xd4a72c,
            TabColor::Green => 0x3fb950,
            TabColor::Teal => 0x2bb5a8,
            TabColor::Blue => 0x4c8df6,
            TabColor::Purple => 0xa371f7,
            TabColor::Pink => 0xdb61a2,
        }
    }

    /// The full colour, for swatches.
    pub fn solid(self) -> gpui::Hsla {
        crate::theme::c(self.rgb())
    }

    /// `#rrggbb`, for a paired phone.
    pub fn hex(self) -> String {
        format!("#{:06x}", self.rgb())
    }

    /// Tab background: stronger on the active tab, so the text stays readable.
    pub fn background(self, active: bool) -> gpui::Hsla {
        gpui::Hsla { a: if active { 0.34 } else { 0.18 }, ..self.solid() }
    }
}

pub struct TabMenu {
    pub target: Target,
    pub tab: u64,
    pub position: Point<Pixels>,
}

#[derive(Clone, Copy)]
enum Action {
    Rename,
    MoveLeft,
    MoveRight,
    Close,
}

impl Superior {
    pub(super) fn open_tab_menu(&mut self, target: &Target, tab: u64, mut position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        // Keep the menu inside the window.
        let size = window.viewport_size();
        position.x = position.x.min(size.width - px(220.0));
        position.y = position.y.min(size.height - px(220.0));
        self.tab_menu = Some(TabMenu { target: target.clone(), tab, position });
        cx.notify();
    }

    fn run_tab_menu_action(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let Some(TabMenu { target, tab, .. }) = self.tab_menu.take() else { return };
        let Some(panes) = self.panes.get(&target) else { return };
        let Some(ix) = panes.tab_index(tab) else { return };
        match action {
            Action::Rename => {
                let current = self.tab_label(&target, tab, cx);
                self.start_tab_rename(&target, tab, current, window, cx);
            }
            Action::MoveLeft => self.move_tab(&target, tab, ix.saturating_sub(1), cx),
            Action::MoveRight => self.move_tab(&target, tab, ix + 1, cx),
            Action::Close => self.request_close_tab(&target, tab, window, cx),
        }
        cx.notify();
    }

    fn pick_tab_color(&mut self, color: Option<TabColor>, cx: &mut Context<Self>) {
        let Some(TabMenu { target, tab, .. }) = self.tab_menu.take() else { return };
        self.set_tab_color(&target, tab, color, cx);
    }

    pub(super) fn render_tab_menu(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.tab_menu.as_ref()?;
        let panes = self.panes.get(&menu.target)?;
        let ix = panes.tab_index(menu.tab)?;
        let current = panes.tabs[ix].color;
        let last = panes.tabs.len() - 1;
        let items: Vec<(&'static str, String, Action, bool, bool)> = vec![
            ("Rename…", Some(self.key_hint("rename-tab")).filter(|h| !h.is_empty()).unwrap_or_else(|| "Double-click".into()), Action::Rename, false, true),
            ("Move left", self.key_hint("move-tab-left"), Action::MoveLeft, false, ix > 0),
            ("Move right", self.key_hint("move-tab-right"), Action::MoveRight, false, ix < last),
            ("Close tab", self.key_hint("close-tab"), Action::Close, true, true),
        ];
        let row = |n: usize, (label, hint, action, danger, enabled): (&'static str, String, Action, bool, bool), cx: &mut Context<Self>| {
            div()
                .id(("tab-menu", n))
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .px_2p5()
                .py_1()
                .rounded_md()
                .text_color(match (enabled, danger) {
                    (false, _) => theme::fg_muted(),
                    (true, true) => theme::danger(),
                    (true, false) => theme::fg(),
                })
                .when(enabled, |el| {
                    el.cursor_pointer()
                        .hover(|s| s.bg(if danger { theme::danger_bg() } else { theme::hover() }))
                        .on_click(cx.listener(move |this, _, window, cx| this.run_tab_menu_action(action, window, cx)))
                })
                .child(label)
                .child(div().text_xs().text_color(theme::fg_muted()).child(hint))
        };
        let mut items = items.into_iter().enumerate();
        let top: Vec<_> = items.by_ref().take(3).map(|(n, item)| row(n, item, cx)).collect();
        let close: Vec<_> = items.map(|(n, item)| row(n, item, cx)).collect();

        let swatch = |id: usize, color: Option<TabColor>, cx: &mut Context<Self>| {
            let selected = current == color;
            div()
                .id(("tab-color", id))
                .flex()
                .items_center()
                .justify_center()
                .size(px(20.0))
                .rounded_full()
                .cursor_pointer()
                .border_2()
                .border_color(if selected { theme::fg() } else { gpui::transparent_black() })
                .hover(|s| s.border_color(theme::fg_dim()))
                .tooltip(Tooltip::text(color.map_or("No colour", TabColor::label)))
                .on_click(cx.listener(move |this, _, _, cx| this.pick_tab_color(color, cx)))
                .child(match color {
                    Some(c) => div().size(px(14.0)).rounded_full().bg(c.solid()),
                    None => div()
                        .size(px(14.0))
                        .rounded_full()
                        .border_1()
                        .border_color(theme::fg_muted())
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(theme::fg_muted())
                        .text_xs()
                        .child("∅"),
                })
        };
        let swatches: Vec<_> = std::iter::once(None)
            .chain(TabColor::ALL.into_iter().map(Some))
            .enumerate()
            .map(|(n, color)| swatch(n, color, cx))
            .collect();

        let panel = div()
            .absolute()
            .left(menu.position.x)
            .top(menu.position.y)
            .w(px(220.0))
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
            .children(top)
            .child(
                div()
                    .mt_1()
                    .pt_1()
                    .border_t_1()
                    .border_color(theme::edge())
                    .child(div().px_2p5().py_1().text_xs().text_color(theme::fg_muted()).child("Colour"))
                    .child(div().flex().flex_wrap().gap_0p5().px_2().pb_1().children(swatches)),
            )
            .child(div().mt_1().pt_1().border_t_1().border_color(theme::edge()).children(close));
        let dismiss = |this: &mut Self, cx: &mut Context<Self>| {
            this.tab_menu = None;
            cx.notify();
        };
        Some(
            deferred(
                div()
                    .id("tab-menu-backdrop")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| dismiss(this, cx)))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |this, _, _, cx| dismiss(this, cx)))
                    .child(panel),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}
