//! Draggable dividers between the Git view panels.

use super::Superior;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, CursorStyle, DragMoveEvent, Stateful, Div, Window};

/// Drag payload: which panel width the divider changes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GitDivider {
    /// Changes / History list on the left.
    List,
    /// Changed files list in the commit detail.
    Files,
}

struct NoPreview;

impl Render for NoPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

const MIN_PANEL: f32 = 180.0;
/// Room kept for the panel right of the divider.
const MIN_REST: f32 = 280.0;

impl Superior {
    /// A thin vertical handle; drag it to resize the panel at its left.
    pub(super) fn git_divider(&self, which: GitDivider) -> AnyElement {
        let id = match which {
            GitDivider::List => "git-divider-list",
            GitDivider::Files => "git-divider-files",
        };
        div()
            .id(id)
            .flex_none()
            .w(px(5.0))
            .h_full()
            .ml(px(-3.0))
            .mr(px(-2.0))
            .cursor(CursorStyle::ResizeColumn)
            .hover(|s| s.bg(theme::accent_bg()))
            .on_drag(which, |_, _, _, cx| cx.new(|_| NoPreview))
            .into_any_element()
    }

    /// Make `container` follow drags of `which`; the panel starts at its left edge.
    pub(super) fn git_resizable(&self, container: Stateful<Div>, which: GitDivider, cx: &mut Context<Self>) -> Stateful<Div> {
        container
            .on_drag_move(cx.listener(move |this, event: &DragMoveEvent<GitDivider>, _, cx| {
                if *event.drag(cx) != which {
                    return;
                }
                let b = event.bounds;
                let max = (f32::from(b.size.width) - MIN_REST).max(MIN_PANEL);
                let width = f32::from(event.event.position.x - b.origin.x).clamp(MIN_PANEL, max);
                let s = &mut this.state.settings;
                match which {
                    GitDivider::List => s.git_list_width = width,
                    GitDivider::Files => s.git_files_width = width,
                }
                cx.notify();
            }))
            .on_drop(cx.listener(|this, _: &GitDivider, _, _| this.save()))
    }
}
