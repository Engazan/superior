//! Drag the right edge of the sidebar to change its width (kept in state).

use super::Superior;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, CursorStyle, DragMoveEvent, Window};

pub const MIN_WIDTH: f32 = 200.0;
pub const MAX_WIDTH: f32 = 440.0;

/// Drag payload of the sidebar edge.
#[derive(Clone, Copy)]
pub struct SidebarEdge;

/// An empty drag preview: the resized edge shows the drag.
pub(super) struct NoPreview;

impl Render for NoPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl Superior {
    /// A thin handle on the sidebar's right border.
    pub(super) fn sidebar_divider(&self) -> AnyElement {
        div()
            .id("sidebar-edge")
            .absolute()
            .top_0()
            .bottom_0()
            .right(px(-3.0))
            .w(px(6.0))
            .cursor(CursorStyle::ResizeColumn)
            .hover(|s| s.bg(theme::accent_bg()))
            .on_drag(SidebarEdge, |_, _, _, cx| cx.new(|_| NoPreview))
            .into_any_element()
    }

    /// Follow a drag of the edge; the container starts at the window's left.
    pub(super) fn on_sidebar_drag(&mut self, event: &DragMoveEvent<SidebarEdge>, cx: &mut Context<Self>) {
        let width = f32::from(event.event.position.x - event.bounds.origin.x).clamp(MIN_WIDTH, MAX_WIDTH);
        if (width - self.state.sidebar_width).abs() >= 1.0 {
            self.state.sidebar_width = width;
            cx.notify();
        }
    }
}
