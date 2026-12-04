use super::{widgets::outlined, AppMode, Superior};
use crate::{
    file_content::{self, FileContent, Snapshot},
    icons::icon,
    theme,
};
use gpui::{
    div, img, prelude::*, px, AnyElement, Context, Entity, Image, ImageSource, ObjectFit,
    PromptLevel, SharedString, Subscription, Task, Window,
};
use gpui_component::input::{Input, InputState};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

gpui::actions!(superior, [SaveFile]);

#[derive(Default)]
pub(super) struct FileEditor {
    documents: HashMap<PathBuf, Document>,
    exit_prompt: bool,
    exit_confirmed: bool,
}

struct Document {
    relative: PathBuf,
    content: Option<Content>,
    task: Option<Task<()>>,
    error: Option<String>,
}

enum Content {
    Text {
        input: Entity<InputState>,
        saved: SharedString,
        snapshot: Snapshot,
        _subscription: Subscription,
    },
    Image(Arc<Image>),
    Unsupported(&'static str),
}

impl Document {
    fn dirty(&self, cx: &gpui::App) -> bool {
        match &self.content {
            Some(Content::Text { input, saved, .. }) => {
                input.read(cx).text().bytes().ne(saved.bytes())
            }
            _ => false,
        }
    }
}

impl FileEditor {
    pub(super) fn can_close_checkout(&self, root: &Path, cx: &gpui::App) -> bool {
        self.documents.get(root).is_none_or(|doc| {
            !doc.dirty(cx) && (doc.content.is_none() || doc.task.is_none())
        })
    }

    pub(super) fn close_checkout(&mut self, root: &Path) {
        self.documents.remove(root);
    }

    pub(super) fn has_unsaved(&self, cx: &gpui::App) -> bool {
        self.documents.values().any(|doc| doc.dirty(cx))
    }

    pub(super) fn saving_path(&self, root: &Path, path: &Path) -> bool {
        self.documents.get(root).is_some_and(|doc| {
            doc.content.is_some() && doc.task.is_some() && doc.relative.starts_with(path)
        })
    }

    pub(super) fn relocate(&mut self, root: &Path, from: &Path, to: &Path) {
        let Some(doc) = self.documents.get_mut(root) else {
            return;
        };
        let Ok(suffix) = doc.relative.strip_prefix(from) else {
            return;
        };
        if doc.content.is_none() {
            // A read already in flight still refers to the previous name.
            self.documents.remove(root);
        } else {
            doc.relative = if suffix.as_os_str().is_empty() {
                to.to_owned()
            } else {
                to.join(suffix)
            };
        }
    }
}

impl Superior {
    pub(super) fn confirm_file_editor_exit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.file_editor.exit_confirmed || !self.file_editor.has_unsaved(cx) {
            return true;
        }
        if !self.file_editor.exit_prompt {
            self.file_editor.exit_prompt = true;
            let answer = window.prompt(
                PromptLevel::Warning,
                "Quit with unsaved edits?",
                Some("Save your changes before quitting to keep them."),
                &["Cancel", "Quit without saving"],
                cx,
            );
            cx.spawn(async move |this, cx| {
                let approved = answer.await.ok() == Some(1);
                let _ = this.update(cx, |this, cx| {
                    this.file_editor.exit_prompt = false;
                    if approved {
                        this.file_editor.exit_confirmed = true;
                        cx.quit();
                    }
                });
            })
            .detach();
        }
        false
    }

    fn editor_root(&self) -> Option<PathBuf> {
        self.state
            .active_target()
            .and_then(|target| self.state.target_path(&target))
    }

    pub(super) fn open_in_file_editor(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.available_mode(AppMode::Files) != AppMode::Files {
            return;
        }
        if self.mode != AppMode::Files {
            self.set_mode(AppMode::Files, window, cx);
        }
        let Some(root) = self.editor_root() else {
            return;
        };
        if let Some(doc) = self.file_editor.documents.get_mut(&root) {
            if doc.relative == path {
                return;
            }
            if doc.dirty(cx) {
                doc.error = Some("Save or discard your edits before opening another file.".into());
                cx.notify();
                return;
            }
        }
        self.load_editor_file(root, path, window, cx);
    }

    fn load_editor_file(
        &mut self,
        root: PathBuf,
        relative: PathBuf,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let full_root = root.clone();
        let full_path = relative.clone();
        let read = cx
            .background_executor()
            .spawn(async move { file_content::load(&full_root, &full_path) });
        let key = root.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = read.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let content = match result {
                    Ok(FileContent::Text { content, snapshot }) => {
                        let saved: SharedString = content.into();
                        let input = cx.new(|cx| {
                            InputState::new(window, cx)
                                .code_editor("text")
                                .line_number(true)
                                .soft_wrap(false)
                                .default_value(saved.clone())
                        });
                        let subscription = cx.subscribe(
                            &input,
                            |_, _, _: &gpui_component::input::InputEvent, cx| cx.notify(),
                        );
                        Ok(Content::Text {
                            input,
                            saved,
                            snapshot,
                            _subscription: subscription,
                        })
                    }
                    Ok(FileContent::Image(format, bytes)) => {
                        Ok(Content::Image(Arc::new(Image::from_bytes(format, bytes))))
                    }
                    Ok(FileContent::Unsupported(message)) => Ok(Content::Unsupported(message)),
                    Err(error) => Err(error.to_string()),
                };
                if let Some(doc) = this.file_editor.documents.get_mut(&key) {
                    doc.task = None;
                    match content {
                        Ok(content) => doc.content = Some(content),
                        Err(error) => doc.error = Some(error),
                    }
                    cx.notify();
                }
            });
        });
        self.file_editor.documents.insert(
            root,
            Document {
                relative,
                content: None,
                task: Some(task),
                error: None,
            },
        );
        cx.notify();
    }

    fn save_editor_file(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.editor_root() else {
            return;
        };
        let Some(doc) = self.file_editor.documents.get_mut(&root) else {
            return;
        };
        if doc.task.is_some() || !doc.dirty(cx) {
            return;
        }
        if self
            .file_explorer
            .as_ref()
            .is_some_and(|tree| tree.is_busy())
        {
            doc.error = Some("Wait for the file operation to finish before saving.".into());
            cx.notify();
            return;
        }
        let Some(Content::Text {
            input, snapshot, ..
        }) = &doc.content
        else {
            return;
        };
        let saved = input.read(cx).value();
        let expected = snapshot.bytes.clone();
        let bytes = snapshot.encode(&saved);
        let path = doc.relative.clone();
        let key = root.clone();
        doc.error = None;
        let write = cx.background_executor().spawn(async move {
            file_content::save(&root, &path, &expected, &bytes)?;
            Ok::<_, std::io::Error>(bytes)
        });
        doc.task = Some(cx.spawn(async move |this, cx| {
            let result = write.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(doc) = this.file_editor.documents.get_mut(&key) {
                    doc.task = None;
                    match result {
                        Ok(bytes) => {
                            if let Some(Content::Text {
                                saved: baseline,
                                snapshot,
                                ..
                            }) = &mut doc.content
                            {
                                *baseline = saved;
                                snapshot.bytes = bytes;
                            }
                        }
                        Err(error) => doc.error = Some(error.to_string()),
                    }
                    cx.notify();
                }
                if this.editor_root().as_ref() == Some(&key) {
                    this.load_file_marks(cx);
                }
            });
        }));
        cx.notify();
    }

    fn reload_editor_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.editor_root() else {
            return;
        };
        let Some(doc) = self
            .file_editor
            .documents
            .get(&root)
            .filter(|doc| doc.task.is_none())
        else {
            return;
        };
        let path = doc.relative.clone();
        if !doc.dirty(cx) {
            self.load_editor_file(root, path, window, cx);
            return;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            "Discard unsaved edits?",
            Some("The editor will reload this file from disk."),
            &["Cancel", "Discard"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await.ok() == Some(1) {
                let _ = this.update_in(cx, |this, window, cx| {
                    if this
                        .file_editor
                        .documents
                        .get(&root)
                        .is_some_and(|doc| doc.relative == path && doc.task.is_none())
                    {
                        this.load_editor_file(root, path, window, cx);
                    }
                });
            }
        })
        .detach();
    }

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
                    .w(px(272.0))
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
                "Select a file to open it."
            } else {
                "Open a workspace to browse files."
            };
            return surface.child(editor_message(message)).into_any_element();
        };
        let dirty = doc.dirty(cx);
        let supported_text = matches!(doc.content, Some(Content::Text { .. }));
        let busy = doc.task.is_some();
        let disk_path = root.join(&doc.relative);
        let header = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(theme::edge())
            .child(icon("file", 15.0, theme::fg_dim()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(doc.relative.display().to_string()),
            )
            .when(dirty, |el| {
                el.child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(theme::warn())
                        .child("Unsaved"),
                )
            })
            .when(!busy, |el| {
                el.child(outlined("reload-editor-file", "Reload").on_click(
                    cx.listener(|this, _, window, cx| this.reload_editor_file(window, cx)),
                ))
            })
            .child(
                outlined("open-editor-file-externally", "Open externally").on_click(
                    move |_, _, cx| {
                        if let Ok(url) = url::Url::from_file_path(&disk_path) {
                            cx.open_url(url.as_str());
                        }
                    },
                ),
            )
            .when(supported_text && (busy || dirty), |el| {
                el.child(
                    outlined("save-editor-file", if busy { "Saving…" } else { "Save" }).when(
                        !busy,
                        |button| {
                            button.on_click(cx.listener(|this, _, _, cx| this.save_editor_file(cx)))
                        },
                    ),
                )
            });
        let content = match &doc.content {
            Some(Content::Text { input, .. }) => div()
                .size_full()
                .font_family(self.state.settings.font_family.clone())
                .text_size(px(self.state.settings.font_size))
                .child(Input::new(input).appearance(false).h_full().disabled(busy))
                .into_any_element(),
            Some(Content::Image(image)) => div()
                .size_full()
                .p_4()
                .child(
                    img(ImageSource::Image(image.clone()))
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                )
                .into_any_element(),
            Some(Content::Unsupported(message)) => editor_message(message),
            None if busy => editor_message("Loading file…"),
            None => editor_message("File unavailable"),
        };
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
            .into_any_element()
    }
}

fn editor_message(message: &'static str) -> AnyElement {
    div()
        .flex()
        .flex_1()
        .size_full()
        .items_center()
        .justify_center()
        .text_color(theme::fg_muted())
        .child(message)
        .into_any_element()
}
