//! Side modules: small panels that the workspace layout puts in the left or
//! the right sidebar. In the Agents mode the left modules join the workspace
//! sidebar, where the user drags a module's top edge to change its height.
//! In other modes they get their own column. The right sidebar shows only
//! when it holds a module; the top bar button hides it.

use super::{sidebar_resize::NoPreview, widgets::Tooltip, Superior};
use crate::{
    icons::icon,
    theme,
    workspace_layout::{PanelPosition, SideModule},
};
use gpui::{
    div, prelude::*, px, AnyElement, Context, CursorStyle, Div, DragMoveEvent, FontWeight,
    MouseButton, MouseDownEvent,
};

pub const RIGHT_SIDEBAR_MIN: f32 = 200.0;
pub const RIGHT_SIDEBAR_MAX: f32 = 480.0;
pub const MODULE_MIN: f32 = 72.0;
pub const MODULE_MAX: f32 = 640.0;
const MODULE_HEIGHT: f32 = 180.0;

/// Drag payload of the right sidebar's left edge.
#[derive(Clone, Copy)]
pub struct RightSidebarEdge;

/// Drag payload of a module's top edge in the workspace sidebar.
#[derive(Clone, Copy)]
pub struct ModuleEdge(SideModule);

impl Superior {
    fn layout_modules(&self, position: PanelPosition) -> &[SideModule] {
        let Some(workspace) = self.state.active() else {
            return &[];
        };
        let layout = self.state.layout_for(workspace);
        match position {
            PanelPosition::Left => layout.left_modules(),
            PanelPosition::Right => layout.right_modules(),
            PanelPosition::Disabled => &[],
        }
    }

    pub(super) fn has_right_modules(&self) -> bool {
        !self.layout_modules(PanelPosition::Right).is_empty()
    }

    pub(super) fn right_sidebar_open(&self) -> bool {
        !self.state.right_sidebar_hidden && self.has_right_modules()
    }

    pub(super) fn toggle_right_sidebar(&mut self, cx: &mut Context<Self>) {
        self.state.right_sidebar_hidden ^= true;
        self.save();
        cx.notify();
    }

    /// The number a module shows next to its name; 0 shows none.
    fn module_count(&self, module: SideModule, cx: &gpui::App) -> usize {
        match module {
            SideModule::WaitingAgents => self.waiting_count(cx),
        }
    }

    fn module_body(&self, module: SideModule, cx: &Context<Self>) -> AnyElement {
        match module {
            SideModule::WaitingAgents => self.render_waiting_list(cx),
        }
    }

    fn module_height(&self, module: SideModule) -> f32 {
        self.state
            .module_heights
            .get(&module)
            .copied()
            .unwrap_or(MODULE_HEIGHT)
    }

    /// Header and body of one module.
    fn render_module(&self, module: SideModule, cx: &Context<Self>) -> Div {
        let count = self.module_count(module, cx);
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1p5()
                    .px_3()
                    .py_2()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(icon(module.icon(), 12.0, theme::fg_muted()))
                    .child(module.label())
                    .when(count > 0, |el| {
                        el.child(div().text_color(theme::warn()).child(count.to_string()))
                    }),
            )
            .child(self.module_body(module, cx))
    }

    /// A thin handle on a module's top border; drag it to change the height.
    fn module_edge(&self, module: SideModule, cx: &Context<Self>) -> AnyElement {
        let height = self.module_height(module);
        div()
            .id(("module-edge", module as usize))
            .absolute()
            .left_0()
            .right_0()
            .top(px(-3.0))
            .h(px(6.0))
            .cursor(CursorStyle::ResizeRow)
            .hover(|s| s.bg(theme::accent_bg()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, _| {
                    this.module_resize = Some((f32::from(event.position.y), height));
                }),
            )
            .on_drag(ModuleEdge(module), |_, _, _, cx| cx.new(|_| NoPreview))
            .into_any_element()
    }

    /// Left modules at the bottom of the open workspace sidebar.
    pub(super) fn render_sidebar_modules(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        self.layout_modules(PanelPosition::Left)
            .iter()
            .map(|&module| {
                self.render_module(module, cx)
                    .relative()
                    .flex_shrink_1()
                    .h(px(self.module_height(module)))
                    .border_t_1()
                    .border_color(theme::edge())
                    .child(self.module_edge(module, cx))
                    .into_any_element()
            })
            .collect()
    }

    /// Left modules as icons in the collapsed rail; a click opens the sidebar.
    pub(super) fn render_rail_modules(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        self.layout_modules(PanelPosition::Left)
            .iter()
            .map(|&module| {
                let count = self.module_count(module, cx);
                let color = if count == 0 {
                    theme::fg_muted()
                } else {
                    theme::warn()
                };
                div()
                    .id(("rail-module", module as usize))
                    .flex()
                    .flex_none()
                    .relative()
                    .items_center()
                    .justify_center()
                    .size(px(32.0))
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::hover()))
                    .tooltip(Tooltip::text(format!(
                        "{} · {count}. Expand sidebar.",
                        module.label()
                    )))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx)))
                    .child(icon(module.icon(), 15.0, color))
                    .when(count > 0, |el| {
                        el.child(
                            div()
                                .absolute()
                                .top_0()
                                .right_0()
                                .size(px(6.0))
                                .rounded_full()
                                .bg(color),
                        )
                    })
                    .into_any_element()
            })
            .collect()
    }

    /// Modules that share the height of a sidebar column.
    fn module_column(&self, modules: &[SideModule], cx: &Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_none()
            .min_h_0()
            .relative()
            .bg(theme::panel_fill())
            .border_color(theme::edge())
            .children(modules.iter().enumerate().map(|(ix, &module)| {
                self.render_module(module, cx)
                    .flex_1()
                    .when(ix > 0, |el| el.border_t_1().border_color(theme::edge()))
            }))
    }

    /// The left modules in their own column, for modes without the
    /// workspace sidebar. It shares the width of the workspace sidebar.
    pub(super) fn render_left_module_column(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let modules = self.layout_modules(PanelPosition::Left);
        if modules.is_empty() || self.state.sidebar_collapsed {
            return None;
        }
        Some(
            self.module_column(modules, cx)
                .w(px(self.state.sidebar_width))
                .border_r_1()
                .child(self.sidebar_divider())
                .into_any_element(),
        )
    }

    pub(super) fn render_right_sidebar(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.right_sidebar_open() {
            return None;
        }
        let edge = div()
            .id("right-sidebar-edge")
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(-3.0))
            .w(px(6.0))
            .cursor(CursorStyle::ResizeColumn)
            .hover(|s| s.bg(theme::accent_bg()))
            .on_drag(RightSidebarEdge, |_, _, _, cx| cx.new(|_| NoPreview));
        Some(
            self.module_column(self.layout_modules(PanelPosition::Right), cx)
                .w(px(self.state.right_sidebar_width))
                .border_l_1()
                .child(edge)
                .into_any_element(),
        )
    }

    /// Follow a drag of the right sidebar's edge; the container ends at the
    /// window's right.
    pub(super) fn on_right_sidebar_drag(
        &mut self,
        event: &DragMoveEvent<RightSidebarEdge>,
        cx: &mut Context<Self>,
    ) {
        let right = event.bounds.origin.x + event.bounds.size.width;
        let width = f32::from(right - event.event.position.x)
            .clamp(RIGHT_SIDEBAR_MIN, RIGHT_SIDEBAR_MAX);
        if (width - self.state.right_sidebar_width).abs() >= 1.0 {
            self.state.right_sidebar_width = width;
            cx.notify();
        }
    }

    /// Follow a drag of a module's top edge: up makes the module taller.
    pub(super) fn on_module_drag(
        &mut self,
        event: &DragMoveEvent<ModuleEdge>,
        cx: &mut Context<Self>,
    ) {
        let Some((start_y, start_height)) = self.module_resize else {
            return;
        };
        let ModuleEdge(module) = *event.drag(cx);
        let height = (start_height + start_y - f32::from(event.event.position.y))
            .clamp(MODULE_MIN, MODULE_MAX);
        if (height - self.module_height(module)).abs() >= 1.0 {
            self.state.module_heights.insert(module, height);
            cx.notify();
        }
    }
}
