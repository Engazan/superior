//! Files mode: the file tree on the left and the open file on the right,
//! with a path header, the editor with syntax colors, and a status bar.

use super::{
    file_editor::{Content, SaveFile},
    widgets::{button, Tooltip},
    Superior,
};
use crate::{
    file_types::{self, FileType},
    icons::icon,
    theme,
};
use gpui::{
    div, img, prelude::*, px, AnyElement, Context, FontWeight, ImageSource, ObjectFit, Stateful,
};
use gpui_component::input::{Editor, RopeExt};
use std::path::Path;

const EXPLORER_WIDTH: f32 = 272.0;

fn tint(file_type: FileType) -> gpui::Hsla {
    file_type
        .tint
        .map_or(theme::fg_dim(), |(dark, light)| theme::pick(dark, light))
}

/// A square button with an icon and a tooltip.
fn tool_button(id: &'static str, glyph: &'static str, tip: &'static str) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(26.0))
        .rounded_md()
        .cursor_pointer()
        .hover(|s| s.bg(theme::hover()))
        .tooltip(Tooltip::text(tip))
        .child(icon(glyph, 14.0, theme::fg_dim()))
}

/// The folders of a path, muted, then the file name.
fn breadcrumb(path: &Path) -> impl IntoElement {
    let name = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned();
    let folders = path
        .parent()
        .map(|parent| {
            parent
                .iter()
                .map(|part| part.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap_1()
        .overflow_hidden()
        .children(folders.into_iter().map(|folder| {
            div()
                .flex()
                .flex_shrink_1()
                .min_w_0()
                .gap_1()
                .text_color(theme::fg_muted())
                .child(div().truncate().child(folder))
                .child("/")
        }))
        .child(
            div()
                .flex_none()
                .font_weight(FontWeight::MEDIUM)
                .child(name),
        )
}

fn status_item(text: impl Into<gpui::SharedString>) -> impl IntoElement {
    div().flex_none().child(text.into())
}

fn editor_message(title: &'static str, detail: Option<&'static str>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .items_center()
        .justify_center()
        .gap_2()
        .text_color(theme::fg_muted())
        .child(icon("file", 28.0, theme::edge()))
        .child(div().text_color(theme::fg_dim()).child(title))
        .children(detail.map(|detail| div().text_xs().child(detail)))
        .into_any_element()
}

impl Superior {
    pub(super) fn render_files_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let sidebar = self.render_file_explorer(cx);
        if sidebar.is_none() {
            self.file_explorer = None;
        }
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .children(sidebar.map(|sidebar| {
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .min_h_0()
                    .w(px(EXPLORER_WIDTH))
                    .bg(theme::panel())
                    .border_r_1()
                    .border_color(theme::edge())
                    .child(sidebar)
            }))
            .child(self.render_file_editor(cx))
            .into_any_element()
    }

    fn render_file_editor(&self, cx: &Context<Self>) -> AnyElement {
        let surface = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .bg(theme::bar());
        let Some((root, doc)) = self
            .editor_root()
            .and_then(|root| self.file_editor.documents.get(&root).map(|doc| (root, doc)))
        else {
            let message = if self.state.active().is_some() {
                editor_message("No file is open", Some("Select a file in the tree to open it."))
            } else {
                editor_message("No workspace", Some("Open a workspace to browse its files."))
            };
            return surface.child(message).into_any_element();
        };
        let dirty = doc.dirty(cx);
        let busy = doc.task.is_some();
        let file_type = match &doc.content {
            Some(Content::Text { file_type, .. }) => *file_type,
            _ => file_types::file_type(&doc.relative),
        };
        let is_text = matches!(doc.content, Some(Content::Text { .. }));
        let disk_path = root.join(&doc.relative);
        let save_hint = self.key_hint("save-file");

        let header = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(px(38.0))
            .pl_3()
            .pr_2()
            .bg(theme::panel())
            .border_b_1()
            .border_color(theme::edge())
            .child(icon(
                if is_text && file_type.tint.is_some() { "file-code" } else { "file" },
                15.0,
                tint(file_type),
            ))
            .child(breadcrumb(&doc.relative))
            .when(dirty, |el| {
                el.child(
                    div()
                        .id("editor-unsaved")
                        .flex_none()
                        .size(px(8.0))
                        .rounded_full()
                        .bg(theme::warn())
                        .tooltip(Tooltip::text("Unsaved changes")),
                )
            })
            .child(div().flex_1())
            .when(is_text && (busy || dirty), |el| {
                let label = if busy {
                    "Saving…".to_string()
                } else if save_hint.is_empty() {
                    "Save".to_string()
                } else {
                    format!("Save  {save_hint}")
                };
                el.child(
                    button("save-editor-file", label)
                        .text_xs()
                        .text_color(theme::accent())
                        .bg(theme::accent_bg())
                        .when(!busy, |button| {
                            button.on_click(cx.listener(|this, _, _, cx| this.save_editor_file(cx)))
                        }),
                )
            })
            .when(!busy, |el| {
                el.child(
                    tool_button("reload-editor-file", "restore", "Reload from disk").on_click(
                        cx.listener(|this, _, window, cx| this.reload_editor_file(window, cx)),
                    ),
                )
            })
            .child(
                tool_button("open-editor-file-externally", "external", "Open in the default app")
                    .on_click(move |_, _, cx| {
                        if let Ok(url) = url::Url::from_file_path(&disk_path) {
                            cx.open_url(url.as_str());
                        }
                    }),
            );

        let content = match &doc.content {
            Some(Content::Text { input, .. }) => div()
                .size_full()
                .pt_1()
                .font_family(self.state.settings.font_family.clone())
                .text_size(px(self.state.settings.font_size))
                .child(Editor::new(input).appearance(false).h_full().disabled(busy))
                .into_any_element(),
            Some(Content::Image(image)) => div()
                .size_full()
                .p_6()
                .child(
                    div()
                        .size_full()
                        .p_2()
                        .rounded_lg()
                        .border_1()
                        .border_color(theme::edge())
                        .bg(theme::panel())
                        .child(
                            img(ImageSource::Image(image.clone()))
                                .size_full()
                                .object_fit(ObjectFit::Contain),
                        ),
                )
                .into_any_element(),
            Some(Content::Unsupported(message)) => editor_message(message, None),
            None if busy => editor_message("Loading file…", None),
            None => editor_message("File unavailable", None),
        };

        let mut status: Vec<AnyElement> = Vec::new();
        if let Some(Content::Text { input, snapshot, .. }) = &doc.content {
            let lines = input.read(cx).text().lines_len();
            status.push(status_item(format!("{lines} {}", if lines == 1 { "line" } else { "lines" })).into_any_element());
            status.push(status_item(if snapshot.crlf() { "CRLF" } else { "LF" }).into_any_element());
            status.push(status_item(if snapshot.bom() { "UTF-8 with BOM" } else { "UTF-8" }).into_any_element());
        }
        let status_bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_4()
            .h(px(24.0))
            .px_3()
            .text_xs()
            .text_color(theme::fg_muted())
            .bg(theme::panel())
            .border_t_1()
            .border_color(theme::edge())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(div().size(px(7.0)).rounded_full().bg(tint(file_type)))
                    .child(file_type.label),
            )
            .child(div().flex_1())
            .when(busy, |el| el.child(status_item(if doc.content.is_some() { "Saving…" } else { "Loading…" })))
            .children(status);

        surface
            .id("native-file-editor")
            .key_context("FileEditor")
            .on_action(cx.listener(|this, _: &SaveFile, _, cx| this.save_editor_file(cx)))
            .child(header)
            .children(doc.error.as_ref().map(|message| {
                div()
                    .flex_none()
                    .px_3()
                    .py_2()
                    .text_xs()
                    .text_color(theme::danger())
                    .bg(theme::danger_bg())
                    .child(message.clone())
            }))
            .child(div().flex_1().min_h_0().overflow_hidden().child(content))
            .child(status_bar)
            .into_any_element()
    }
}
