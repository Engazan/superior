//! Workspace images (or initials) and drag and drop sorting in the sidebar.

use super::Superior;
use crate::state::Workspace;
use crate::theme;
use crate::workspace_image;
use gpui::{
    div, img, prelude::*, px, AnyElement, Context, FontWeight, ObjectFit, PathPromptOptions, SharedString, StyledImage,
    Window,
};

/// Drag payload for sorting workspaces.
#[derive(Clone)]
pub struct DraggedWorkspace {
    pub id: String,
    pub name: SharedString,
}

/// Drag preview: the workspace name in a small pill.
pub struct WorkspacePreview(SharedString);

impl Render for WorkspacePreview {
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

pub fn drag_payload(ws: &Workspace) -> DraggedWorkspace {
    DraggedWorkspace { id: ws.id.clone(), name: ws.name.clone().into() }
}

pub fn drag_preview(drag: &DraggedWorkspace, cx: &mut gpui::App) -> gpui::Entity<WorkspacePreview> {
    cx.new(|_| WorkspacePreview(drag.name.clone()))
}

/// The workspace image, or two initials in a rounded square.
pub fn avatar(ws: &Workspace, size: f32, active: bool) -> AnyElement {
    let radius = px((size * 0.22).round());
    if let Some(path) = ws.image.clone().filter(|p| p.is_file()) {
        return img(path)
            .flex_none()
            .size(px(size))
            .rounded(radius)
            .object_fit(ObjectFit::Cover)
            .into_any_element();
    }
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded(radius)
        .text_size(px((size * 0.42).round()))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if active { theme::accent() } else { theme::fg_dim() })
        .bg(if active { theme::accent_bg() } else { theme::hover() })
        .child(workspace_image::initials(&ws.name))
        .into_any_element()
}

impl Superior {
    /// Put the dragged workspace at the position of `target`.
    pub(super) fn drop_workspace(&mut self, dragged: &DraggedWorkspace, target: &str, cx: &mut Context<Self>) {
        let Some(to) = self.state.visible_ids().iter().position(|id| id == target) else { return };
        self.state.move_workspace(&dragged.id, to);
        self.save();
        cx.notify();
    }

    /// Ask for an image file and use a copy of it for the workspace.
    pub(super) fn pick_workspace_image(&mut self, id: &str, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Use as workspace image".into()),
        });
        let id = id.to_string();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let Some(source) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| {
                match workspace_image::store(&id, &source) {
                    Ok(path) => {
                        if let Some(ws) = this.state.workspace_mut(&id) {
                            if let Some(old) = ws.image.replace(path) {
                                workspace_image::discard(&old);
                            }
                        }
                        this.notice = None;
                        this.save();
                    }
                    Err(err) => this.notice = Some(err),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn clear_workspace_image(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(old) = self.state.workspace_mut(id).and_then(|ws| ws.image.take()) {
            workspace_image::discard(&old);
            self.save();
            cx.notify();
        }
    }
}
