//! Tiled terminal panes: each pane has a header (drag to move, × to close);
//! dividers between panes drag to resize.

use super::{file_explorer::FileDrag, widgets::Tooltip, AppMode, MainView, Superior};
use crate::agents::{otel, Provider};
use crate::icons::{icon, provider_icon, terminal_icon};
use crate::panes::{Axis, Direction, PaneNode};
use crate::state::Target;
use crate::theme;
use gpui::{
    deferred, div, prelude::*, px, relative, AnyElement, Context, CursorStyle, DragMoveEvent, MouseButton, Pixels,
    Point, SharedString, Bounds, Window,
};

const DIVIDER_SIZE: f32 = 5.0;
const COMPACT_HEADER_WIDTH: f32 = 340.0;
const ICON_ONLY_HEADER_WIDTH: f32 = 82.0;
const MENU_WIDTH: f32 = 264.0;

pub(super) struct PaneMenu {
    target: Target,
    pane: u64,
    position: Point<Pixels>,
    focus: gpui::FocusHandle,
}

/// A tooltip with the command's keys, when it has some: "Maximize  ⇧⌘↩".
fn with_key(label: &str, key: &str) -> String {
    if key.is_empty() { label.to_string() } else { format!("{label}  {key}") }
}

fn split_widths(width: f32, axis: Axis, ratio: f32) -> (f32, f32) {
    match axis {
        Axis::Horizontal => (width * ratio, (width * (1.0 - ratio) - DIVIDER_SIZE).max(0.0)),
        Axis::Vertical => (width, width),
    }
}

/// Drag payload for moving a pane.
#[derive(Clone)]
pub struct DraggedPane {
    pub id: u64,
    pub title: SharedString,
}

/// Drag payload for a split divider.
#[derive(Clone)]
pub struct DraggedDivider {
    pub split: u64,
    pub axis: Axis,
}

pub(super) struct DragPreview(pub SharedString);

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1()
            .rounded_md()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::accent())
            .text_xs()
            .text_color(theme::fg())
            .child(self.0.clone())
    }
}

struct NoPreview;

impl Render for NoPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// The edge of `bounds` nearest to `position`.
pub fn drop_side(bounds: Bounds<Pixels>, position: Point<Pixels>) -> Option<Direction> {
    if !bounds.contains(&position) {
        return None;
    }
    let x = f32::from(position.x - bounds.origin.x) / f32::from(bounds.size.width).max(1.0);
    let y = f32::from(position.y - bounds.origin.y) / f32::from(bounds.size.height).max(1.0);
    let sides = [(x, Direction::Left), (1.0 - x, Direction::Right), (y, Direction::Top), (1.0 - y, Direction::Bottom)];
    sides.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, d)| d)
}

fn otel_status(session: &super::Session) -> (gpui::Hsla, &'static str) {
    match session.otel_status {
            otel::Status::Active => (theme::danger(), "OpenTelemetry is active"),
            otel::Status::Managed => (theme::danger(), "OpenTelemetry is active in managed settings"),
            otel::Status::Configured => (theme::danger(), "OpenTelemetry is configured in this profile"),
            otel::Status::Off => (theme::fg_muted(), "No OpenTelemetry exporter configured"),
            otel::Status::Checking => (theme::fg_muted(), "Checking OpenTelemetry settings…"),
            otel::Status::Unknown if session.provider == Some(Provider::Claude) => {
                (theme::fg_muted(), "OpenTelemetry status unknown. Run /status to check for an organization collector.")
            }
            otel::Status::Unknown => (theme::fg_muted(), "Could not verify OpenTelemetry settings"),
            otel::Status::Shell => (theme::fg_muted(), "No agent profile"),
    }
}

impl Superior {
    pub(super) fn render_panes(&mut self, target: &Target, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let panes = self.panes.get(target)?;
        let tab = panes.tab()?;
        let tree = match tab.maximized.filter(|id| panes.session(*id).is_some()) {
            Some(id) => PaneNode::Leaf(id),
            None => tab.tree.clone()?,
        };
        let sidebar = if self.state.sidebar_collapsed { super::sidebar::RAIL_WIDTH } else { self.state.sidebar_width };
        let right = if self.right_sidebar_open() { self.state.right_sidebar_width } else { 0.0 };
        let width = (f32::from(window.viewport_size().width) - sidebar - right - 8.0).max(0.0);
        let area = self.pane_area.clone();
        // Measures the area, so new panes split the largest pane well.
        let measure = gpui::canvas(
            move |bounds, _, _| area.set((f32::from(bounds.size.width), f32::from(bounds.size.height))),
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        Some(div().relative().size_full().p_1().child(measure).child(self.render_node(target, &tree, width, window, cx)).into_any_element())
    }

    fn render_node(&mut self, target: &Target, node: &PaneNode, width: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match node {
            PaneNode::Leaf(id) => self.render_pane(target, *id, width, window, cx),
            PaneNode::Split { id, axis, ratio, first, second } => {
                let (split, axis, ratio) = (*id, *axis, *ratio);
                let row = axis == Axis::Horizontal;
                let (first_width, second_width) = split_widths(width, axis, ratio);
                let first = self.render_node(target, first, first_width, window, cx);
                let second = self.render_node(target, second, second_width, window, cx);
                let first_box = div().flex_none().overflow_hidden().child(first);
                let first_box = if row { first_box.h_full().w(relative(ratio)) } else { first_box.w_full().h(relative(ratio)) };
                let divider = div()
                    .id(("divider", split))
                    .flex_none()
                    .when(row, |d| d.w(px(DIVIDER_SIZE)).h_full().cursor(CursorStyle::ResizeColumn))
                    .when(!row, |d| d.h(px(DIVIDER_SIZE)).w_full().cursor(CursorStyle::ResizeRow))
                    .hover(|s| s.bg(theme::accent_bg()))
                    .on_drag(DraggedDivider { split, axis }, |_, _, _, cx| cx.new(|_| NoPreview));
                div()
                    .id(("split", split))
                    .flex()
                    .when(row, |d| d.flex_row())
                    .when(!row, |d| d.flex_col())
                    .size_full()
                    .on_drag_move(cx.listener(move |this, event: &DragMoveEvent<DraggedDivider>, _, cx| {
                        let drag = event.drag(cx);
                        if drag.split != split {
                            return;
                        }
                        let b = event.bounds;
                        let pos = event.event.position;
                        let ratio = match drag.axis {
                            Axis::Horizontal => f32::from(pos.x - b.origin.x) / f32::from(b.size.width).max(1.0),
                            Axis::Vertical => f32::from(pos.y - b.origin.y) / f32::from(b.size.height).max(1.0),
                        };
                        this.set_ratio(split, ratio, cx);
                    }))
                    .child(first_box)
                    .child(divider)
                    .child(div().flex_1().min_w_0().min_h_0().overflow_hidden().child(second))
                    .into_any_element()
            }
        }
    }

    fn render_pane(&mut self, target: &Target, id: u64, width: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(panes) = self.panes.get(target) else { return div().into_any_element() };
        let Some(session) = panes.session(id) else { return div().into_any_element() };
        let Some(tab) = panes.tab() else { return div().into_any_element() };
        let several = tab.ids().len() > 1;
        let focused = tab.focused == Some(id) && several && tab.maximized.is_none();
        let confirming = self.confirm_close == Some(id);
        let maximized = tab.maximized == Some(id);
        // Other panes of the tab that the maximized pane hides.
        let hidden = if maximized { tab.ids().len().saturating_sub(1) } else { 0 };
        let term = session.term.clone();
        let peeked = self.peek.as_deref() == Some(session.uuid.as_str());
        let t = term.read(cx);
        let (title, detail) = session.titles(&t.title);
        let detail = self.fallback_label(&session.uuid).or(detail);
        let profile = session.profile.clone();
        let exited = t.exited.is_some();
        let offline = session.offline;
        let activity = session.provider.map(|_| super::sidebar::activity_style(session.activity(cx)));
        let profile_icon = match session.provider {
            Some(p) => provider_icon(p, 13.0),
            None => terminal_icon(13.0),
        };
        let (otel_color, otel_tooltip) = otel_status(session);
        let compact = width < COMPACT_HEADER_WIDTH;
        let icon_only = width < ICON_ONLY_HEADER_WIDTH;
        let handoff_pane = session.uuid.clone();
        let menu_target = target.clone();
        let hint = self.drop_hint.filter(|(pane, _)| *pane == id).map(|(_, side)| side);
        let close_target = target.clone();
        let max_target = target.clone();
        let chat_target = target.clone();
        let (max_key, chat_key) = (self.key_hint("maximize-pane"), self.key_hint("toggle-chat"));
        let has_chat = !offline && session.chat.is_some();
        let show_chat = has_chat && session.show_chat;
        let drop_terminal = term.clone();
        let recovery = offline.then(|| {
            let recovery_target = target.clone();
            let shell_target = target.clone();
            div().size_full().flex().flex_col().items_center().justify_center().gap_2()
                .child(div().text_sm().text_color(theme::fg_muted()).child("Terminal session is offline"))
                .child(div().flex().items_center().gap_2()
                    .child(super::widgets::outlined(("recover-pane", id), session.recovery_label())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.recover_pane(&recovery_target, id, false, window, cx);
                        })))
                    .when(session.recovery_label() != "Open shell", |el| {
                        el.child(super::widgets::button(("recover-pane-shell", id), "Open shell")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.recover_pane(&shell_target, id, true, window, cx);
                            })))
                    }))
                .into_any_element()
        });
        let chat = if show_chat { self.render_chat(target, id, window, cx) } else { None };
        let body = if peeked {
            // One terminal has one size: peek shows it now.
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(theme::fg_muted())
                .child("Shown in peek")
                .into_any_element()
        } else {
            recovery.or(chat).unwrap_or_else(|| term.into_any_element())
        };

        let header = div()
            .id(("pane-header", id))
            .flex()
            .flex_none()
            .items_center()
            .when(!compact, |el| el.gap_2().pl_2().pr_1())
            .when(compact && !icon_only, |el| el.gap_1().pl_1p5().pr_1())
            .h(px(28.0))
            .bg(if focused || hidden > 0 { theme::accent_bg() } else { theme::bar() })
            .border_b_1()
            .border_color(theme::edge())
            .text_xs()
            .cursor(CursorStyle::OpenHand)
            .on_drag(DraggedPane { id, title: title.clone() }, |d, _, _, cx| {
                let title = d.title.clone();
                cx.new(|_| DragPreview(title))
            });

        let header: AnyElement = if compact {
            let menu = div()
                .id(("pane-more", id))
                .flex()
                .items_center()
                .justify_center()
                .min_w_0()
                .h_full()
                .when(icon_only, |el| el.flex_1())
                .when(!icon_only, |el| el.w(px(24.0)).flex_none())
                .rounded_sm()
                .cursor_pointer()
                .hover(|style| style.bg(theme::hover()))
                .tooltip(Tooltip::text("Terminal details and actions"))
                .when(!icon_only, |el| el.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()))
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_pane_menu(&menu_target, id, event.position(), window, cx);
                }))
                .child("⋯");
            header
                .when(!icon_only, |el| el.child(profile_icon).child(
                    div().flex_1().min_w_0().truncate().child(title)
                ))
                .when(!icon_only, |el| el.children(activity.map(|(color, label)| {
                    div().id(("pane-activity", id)).flex_none().size(px(6.0)).rounded_full()
                        .bg(color).tooltip(Tooltip::text(label))
                })))
                .child(menu)
                .into_any_element()
        } else {
            header
            .child(profile_icon)
            .child(
                div()
                    .flex()
                    .gap_1p5()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_color(if exited {
                        theme::fg_muted()
                    } else if focused {
                        theme::fg()
                    } else {
                        theme::fg_dim()
                    })
                    .child(div().min_w_0().truncate().font_weight(gpui::FontWeight::MEDIUM).child(title))
                    .children(detail.map(|d| div().min_w_0().truncate().text_color(theme::fg_muted()).child(format!("·  {d}")))),
            )
            .children(activity.map(|(color, label)| {
                div().flex_none().text_color(color).child(label)
            }))
            .when(hidden > 0, |el| {
                let restore_target = target.clone();
                el.child(
                    div()
                        .id(("pane-maximized", id))
                        .flex_none()
                        .px_1p5()
                        .rounded_sm()
                        .cursor_pointer()
                        .bg(gpui::Hsla { a: 0.18, ..theme::accent() })
                        .text_color(theme::accent())
                        .hover(|s| s.bg(gpui::Hsla { a: 0.3, ..theme::accent() }))
                        .tooltip(Tooltip::text(with_key("Restore layout", &max_key)))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.toggle_maximize(&restore_target, id, window, cx);
                        }))
                        .child(format!("Maximized · {hidden} hidden")),
                )
            })
            .when(has_chat && self.intelligence_options(&target.workspace).handoff, |el| el.child(
                div().id(("pane-handoff",id)).p_1().cursor_pointer().tooltip(Tooltip::text("Handoff"))
                    .on_mouse_down(MouseButton::Left, |_,_,cx|cx.stop_propagation())
                    .on_click(cx.listener(move |this,_,window,cx| {
                        cx.stop_propagation();
                        this.open_handoffs(&handoff_pane, window, cx);
                    })).child(icon("arrow-right-left",14.0,theme::fg_dim()))
            ))
            .children(profile.and_then(|p| self.usage_meters(&p, ("pane-usage", id), cx)))
            .child(
                div()
                    .id(("pane-otel", id))
                    .flex_none()
                    .p_1()
                    .tooltip(super::widgets::Tooltip::text(otel_tooltip))
                    .child(icon("incognito", 14.0, otel_color)),
            )
            .when(several, |el| {
                el.child(
                    div()
                        .id(("pane-maximize", id))
                        .p_1()
                        .rounded_sm()
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::hover()))
                        .tooltip(super::widgets::Tooltip::text(with_key(if maximized { "Restore layout" } else { "Maximize" }, &max_key)))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.toggle_maximize(&max_target, id, window, cx);
                        }))
                        .child(crate::icons::icon(if maximized { "restore" } else { "maximize" }, 12.0, theme::fg_muted())),
                )
            })
            .when(has_chat, |el| {
                el.child(
                    div()
                        .id(("pane-chat", id))
                        .p_1()
                        .rounded_sm()
                        .cursor_pointer()
                        .when(show_chat, |el| el.bg(theme::accent_bg()))
                        .hover(|s| s.bg(theme::hover()))
                        .tooltip(super::widgets::Tooltip::text(with_key(if show_chat { "Show terminal" } else { "Show chat" }, &chat_key)))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.toggle_chat(&chat_target, id, window, cx);
                        }))
                        .child(crate::icons::icon(
                            if show_chat { "terminal" } else { "chat" },
                            12.0,
                            if show_chat { theme::accent() } else { theme::fg_muted() },
                        )),
                )
            })
            .child(
                div()
                    .id(("pane-close", id))
                    .px_1p5()
                    .rounded_sm()
                    .cursor_pointer()
                    .when(confirming, |el| el.bg(theme::danger_bg()).text_color(theme::danger()).text_xs())
                    .when(!confirming, |el| el.text_color(theme::fg_muted()).hover(|s| s.text_color(theme::fg()).bg(theme::hover())))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.request_close(&close_target, id, window, cx);
                    }))
                    .tooltip(Tooltip::text(if confirming { "Stop the working agent and close" } else { "Close terminal" }))
                    .child(if confirming { "Stop" } else { "×" }),
            )
                .into_any_element()
        };

        let overlay = hint.map(|side| {
            let zone = div().absolute().bg(gpui::Hsla { a: 0.18, ..theme::accent() }).border_2().border_color(theme::accent());
            match side {
                Direction::Left => zone.top_0().left_0().h_full().w(relative(0.5)),
                Direction::Right => zone.top_0().right_0().h_full().w(relative(0.5)),
                Direction::Top => zone.top_0().left_0().w_full().h(relative(0.5)),
                Direction::Bottom => zone.bottom_0().left_0().w_full().h(relative(0.5)),
            }
        });

        div()
            .id(("pane", id))
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .rounded_md()
            .overflow_hidden()
            .map(|el| if hidden > 0 { el.border_2().border_color(theme::accent()) } else { el.border_1() })
            .when(hidden == 0, |el| {
                el.border_color(if focused { gpui::Hsla { a: 0.7, ..theme::accent() } } else { theme::edge() })
            })
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| this.mark_focused(id, cx)))
            .on_drag_move(cx.listener(move |this, event: &DragMoveEvent<DraggedPane>, _, cx| {
                let source = event.drag(cx).id;
                let side = drop_side(event.bounds, event.event.position).filter(|_| source != id);
                match side {
                    Some(side) if this.drop_hint != Some((id, side)) => {
                        this.drop_hint = Some((id, side));
                        cx.notify();
                    }
                    None if this.drop_hint.is_some_and(|(pane, _)| pane == id) => {
                        this.drop_hint = None;
                        cx.notify();
                    }
                    _ => {}
                }
            }))
            .on_drop(cx.listener(move |this, dragged: &DraggedPane, _, cx| {
                if let Some((pane, side)) = this.drop_hint.take() {
                    if pane == id {
                        this.move_pane(dragged.id, id, side, cx);
                    }
                }
                cx.notify();
            }))
            .when(!offline && !show_chat && !exited, |el| {
                el.drag_over::<FileDrag>(|style, _, _, _| style.border_color(theme::accent()))
                    .on_drop(cx.listener(move |this, file: &FileDrag, window, cx| {
                        let path = file.path();
                        if path.to_str().is_none_or(|text| text.chars().any(char::is_control)) {
                            return;
                        }
                        cx.stop_propagation();
                        drop_terminal.update(cx, |term, _| term.paste_paths(&[path]));
                        this.mark_focused(id, cx);
                        crate::terminal::focus(&drop_terminal, window, cx);
                    }))
            })
            .child(header)
            .child(div().flex_1().min_h_0().child(body))
            .children(overlay)
            .into_any_element()
    }
}

impl Superior {
    fn open_pane_menu(&mut self, target: &Target, pane: u64, mut position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let size = window.viewport_size();
        position.x = (position.x - px(MENU_WIDTH - 16.0)).clamp(px(4.0), (size.width - px(MENU_WIDTH + 4.0)).max(px(4.0)));
        position.y = (position.y + px(12.0)).clamp(px(4.0), (size.height - px(270.0)).max(px(4.0)));
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.pane_menu = Some(PaneMenu { target: target.clone(), pane, position, focus });
        cx.notify();
    }

    fn dismiss_pane_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pane_menu = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    pub(super) fn render_pane_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.pane_menu.as_ref()?;
        if self.mode != AppMode::Agents || self.view != MainView::Terminals || self.state.active_target().as_ref() != Some(&menu.target) {
            return None;
        }

        let id = menu.pane;
        let panes = self.panes.get(&menu.target)?;
        let tab = panes.tab()?;
        if !tab.contains(id) {
            return None;
        }
        let session = panes.session(id)?;
        let (title, detail) = session.titles(&session.term.read(cx).title);
        let activity = session.provider.map(|_| super::sidebar::activity_style(session.activity(cx)));
        let (otel_color, otel_label) = otel_status(session);
        let confirming = self.confirm_close == Some(id);
        let maximized = tab.maximized == Some(id);
        let has_chat = !session.offline && session.chat.is_some();
        let show_chat = has_chat && session.show_chat;
        let handoff_pane = session.uuid.clone();
        let max_target = menu.target.clone();
        let chat_target = menu.target.clone();
        let close_target = menu.target.clone();
        let arrange_target = menu.target.clone();
        let row = |action, label, glyph| {
            div()
                .id(action)
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .rounded_sm()
                .cursor_pointer()
                .hover(|style| style.bg(theme::hover()))
                .child(icon(glyph, 13.0, theme::fg_muted()))
                .child(label)
        };
        let details = div()
            .flex()
            .flex_col()
            .gap_1()
            .px_2()
            .py_1()
            .child(div().truncate().font_weight(gpui::FontWeight::SEMIBOLD).child(title))
            .children(detail.map(|detail| div().truncate().text_xs().text_color(theme::fg_muted()).child(detail)))
            .children(activity.map(|(color, label)| div().text_xs().text_color(color).child(label)))
            .when(session.provider.is_some(), |el| el.child(
                div().flex().items_center().gap_1p5().text_xs().text_color(otel_color)
                    .child(icon("incognito", 12.0, otel_color)).child(otel_label),
            ))
            .children(session.profile.as_ref().and_then(|profile| self.usage_meters(profile, ("pane-menu-usage", id), cx)));
        let panel = div()
            .absolute()
            .left(menu.position.x)
            .top(menu.position.y)
            .w(px(MENU_WIDTH))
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
            .child(details)
            .child(div().mx_1().my_1().border_t_1().border_color(theme::edge()))
            .when(tab.ids().len() > 1, |el| el.child(
                row("compact-pane-maximize", if maximized { "Restore layout" } else { "Maximize" },
                    if maximized { "restore" } else { "maximize" })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.dismiss_pane_menu(window, cx);
                        this.toggle_maximize(&max_target, id, window, cx);
                    })),
            ))
            .when(tab.ids().len() > 2, |el| el.child(
                row("compact-pane-arrange", "Arrange as grid", "layout").on_click(cx.listener(move |this, _, window, cx| {
                    this.dismiss_pane_menu(window, cx);
                    this.arrange_panes(&arrange_target, cx);
                })),
            ))
            .when(has_chat && self.intelligence_options(&menu.target.workspace).handoff, |el| el.child(
                row("compact-handoff", "Handoff…", "arrow-right-left").on_click(cx.listener(move |this, _, window, cx| {
                    this.dismiss_pane_menu(window, cx);
                    this.open_handoffs(&handoff_pane, window, cx);
                })),
            ))
            .when(has_chat, |el| el.child(
                row("compact-pane-chat", if show_chat { "Show terminal" } else { "Show chat" },
                    if show_chat { "terminal" } else { "chat" })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.dismiss_pane_menu(window, cx);
                        this.toggle_chat(&chat_target, id, window, cx);
                    })),
            ))
            .child(
                div()
                    .id("compact-pane-close")
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .cursor_pointer()
                    .text_color(theme::danger())
                    .hover(|style| style.bg(theme::danger_bg()))
                    .child(if confirming { "Stop agent and close" } else { "Close terminal" })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.request_close(&close_target, id, window, cx);
                        if this.confirm_close != Some(id) {
                            this.dismiss_pane_menu(window, cx);
                        }
                    })),
            );
        Some(deferred(
            div()
                .id("pane-menu-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .track_focus(&menu.focus)
                .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.dismiss_pane_menu(window, cx);
                    }
                }))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.dismiss_pane_menu(window, cx)))
                .on_mouse_down(MouseButton::Right, cx.listener(|this, _, window, cx| this.dismiss_pane_menu(window, cx)))
                .child(panel),
        ).with_priority(2).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px, size};

    #[test]
    fn five_columns_get_compact_headers_and_stacked_panes_keep_their_width() {
        let mut remaining = 1_000.0;
        for columns in (2..=5).rev() {
            let (left, right) = split_widths(remaining, Axis::Horizontal, 1.0 / columns as f32);
            assert!(left < COMPACT_HEADER_WIDTH);
            assert!((left + DIVIDER_SIZE + right - remaining).abs() < 0.01);
            remaining = right;
        }
        assert!(remaining < COMPACT_HEADER_WIDTH);
        assert_eq!(split_widths(remaining, Axis::Vertical, 0.2), (remaining, remaining));
    }

    #[test]
    fn nearest_edge_wins() {
        let b = Bounds::new(point(px(0.0), px(0.0)), size(px(100.0), px(100.0)));
        assert_eq!(drop_side(b, point(px(DIVIDER_SIZE), px(50.0))), Some(Direction::Left));
        assert_eq!(drop_side(b, point(px(95.0), px(50.0))), Some(Direction::Right));
        assert_eq!(drop_side(b, point(px(50.0), px(3.0))), Some(Direction::Top));
        assert_eq!(drop_side(b, point(px(50.0), px(99.0))), Some(Direction::Bottom));
        assert_eq!(drop_side(b, point(px(150.0), px(50.0))), None);
    }
}
