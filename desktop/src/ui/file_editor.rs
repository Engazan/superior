use super::{AppMode, Superior};
use crate::{
    file_content::{self, FileContent, Snapshot},
    file_types::{self, FileType},
    output_links::{workspace_relative, FileLinks, OutputLink, SystemOpen},
    state::Target,
};
use gpui::{
    prelude::*, Context, Entity, Image, PromptLevel, SharedString, Subscription, Task, Window,
};
use gpui_component::input::{EditorState, Position};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

gpui::actions!(superior, [SaveFile]);

#[derive(Default)]
pub(super) struct FileEditor {
    pub(super) documents: HashMap<PathBuf, Document>,
    exit_prompt: bool,
    exit_confirmed: bool,
}

pub(super) struct Document {
    pub(super) relative: PathBuf,
    pub(super) content: Option<Content>,
    pub(super) task: Option<Task<()>>,
    pub(super) error: Option<String>,
    position: Option<Position>,
}

pub(super) enum Content {
    Text {
        input: Entity<EditorState>,
        saved: SharedString,
        snapshot: Snapshot,
        file_type: FileType,
        _subscription: Subscription,
    },
    Image(Arc<Image>),
    Unsupported(&'static str),
}

impl Document {
    pub(super) fn dirty(&self, cx: &gpui::App) -> bool {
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
        self.documents
            .get(root)
            .is_none_or(|doc| !doc.dirty(cx) && (doc.content.is_none() || doc.task.is_none()))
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

    pub(super) fn editor_root(&self) -> Option<PathBuf> {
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
        self.open_file_at(path, None, window, cx);
    }

    pub(super) fn open_output_link(
        &mut self,
        target: &Target,
        link: &OutputLink,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (path, position) = match link {
            OutputLink::Web(url) => {
                cx.open_url(url.as_str());
                return;
            }
            OutputLink::Pane(uuid) => {
                if self.find_session(uuid).is_some() {
                    self.open_peek(uuid, window, cx);
                }
                return;
            }
            OutputLink::File { path, position } => (path, position),
        };
        let Some(root) = self.state.target_path(target) else {
            return;
        };
        if self.state.settings.file_links == FileLinks::System {
            self.open_with_system(&root, path, cx);
            return;
        }
        let relative = workspace_relative(&root, path);
        let file = relative.filter(|path| {
            crate::project_files::checked_path(&root, path).is_ok_and(|path| {
                std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file())
            })
        });
        // Files outside the workspace open in the default app.
        let Some(file) = file else {
            self.open_with_system(&root, path, cx);
            return;
        };
        if self.state.active_target().as_ref() != Some(target) {
            self.select_target(target, window, cx);
        }
        if self.available_mode(AppMode::Files) != AppMode::Files {
            self.open_with_system(&root, path, cx);
            return;
        }
        self.notice = None;
        let position = position.map(|(line, character)| Position { line, character });
        self.open_file_at(file, position, window, cx);
    }

    /// Opens `path` in the default app of the system, if it does not run.
    fn open_with_system(&mut self, root: &Path, path: &Path, cx: &mut Context<Self>) {
        match crate::output_links::system_openable(root, path) {
            Ok(SystemOpen::Open(file)) => {
                self.notice = None;
                cx.open_with_system(&file);
            }
            Ok(SystemOpen::Reveal(folder)) => {
                self.notice = None;
                cx.reveal_path(&folder);
            }
            Err(reason) => {
                self.notice = Some(format!("Cannot open {}: the file {reason}.", path.display()));
            }
        }
        cx.notify();
    }

    pub(super) fn open_file_at(
        &mut self,
        path: PathBuf,
        position: Option<Position>,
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
        self.note_recent_file(&root, &path);
        if let Some(doc) = self.file_editor.documents.get_mut(&root) {
            if doc.relative == path {
                if let Some(position) = position {
                    if let Some(Content::Text { input, .. }) = &doc.content {
                        input.update(cx, |input, cx| {
                            input.set_cursor_position(position, window, cx)
                        });
                    } else if doc.task.is_some() {
                        doc.position = Some(position);
                    }
                }
                return;
            }
            if doc.dirty(cx) {
                doc.error = Some("Save or discard your edits before opening another file.".into());
                cx.notify();
                return;
            }
        }
        self.load_editor_file(root, path, position, window, cx);
    }

    fn load_editor_file(
        &mut self,
        root: PathBuf,
        relative: PathBuf,
        position: Option<Position>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let file_type = file_types::file_type(&relative);
        let full_root = root.clone();
        let full_path = relative.clone();
        let read = cx
            .background_executor()
            .spawn(async move { file_content::load(&full_root, &full_path) });
        let key = root.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = read.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let position = this
                    .file_editor
                    .documents
                    .get_mut(&key)
                    .and_then(|doc| doc.position.take());
                let position = position.filter(|_| {
                    this.mode == AppMode::Files && this.editor_root().as_ref() == Some(&key)
                });
                let content = match result {
                    Ok(FileContent::Text { content, snapshot }) => {
                        let saved: SharedString = content.into();
                        let input = cx.new(|cx| {
                            EditorState::new(window, cx)
                                .language(file_type.syntax)
                                .line_number(true)
                                .soft_wrap(false)
                                .default_value(saved.clone())
                        });
                        if let Some(position) = position {
                            input.update(cx, |input, cx| {
                                input.set_cursor_position(position, window, cx)
                            });
                        }
                        let subscription = cx.subscribe(
                            &input,
                            |_, _, _: &gpui_component::input::InputEvent, cx| cx.notify(),
                        );
                        Ok(Content::Text {
                            input,
                            saved,
                            snapshot,
                            file_type,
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
                position,
            },
        );
        cx.notify();
    }

    pub(super) fn save_editor_file(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn reload_editor_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
            self.load_editor_file(root, path, None, window, cx);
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
                        this.load_editor_file(root, path, None, window, cx);
                    }
                });
            }
        })
        .detach();
    }
}
