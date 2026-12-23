use super::{
    text_field::TextField,
    widgets::{button, outlined, Tooltip},
    Superior,
};
use crate::{
    icons::icon,
    project_files::{self, Action, Entry},
    theme,
};
use gpui::{
    deferred, div, prelude::*, px, AnyElement, ClipboardItem, Context, FocusHandle, KeyDownEvent,
    MouseButton, Pixels, Point, ScrollHandle, Task, Window,
};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

const MAX_ROWS: usize = 2000;

#[derive(Clone)]
pub(super) struct FileDrag {
    root: PathBuf,
    path: PathBuf,
}

impl FileDrag {
    pub fn path(&self) -> PathBuf {
        self.root.join(&self.path)
    }
}

pub(super) struct FileExplorer {
    root: PathBuf,
    git_enabled: bool,
    marks: HashMap<PathBuf, char>,
    folders: HashMap<PathBuf, Vec<Entry>>,
    expanded: HashSet<PathBuf>,
    reads: HashMap<PathBuf, Task<()>>,
    status: Option<Task<()>>,
    operation: Option<Task<()>>,
    selected: Option<PathBuf>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    menu: Option<FileMenu>,
    editor: Option<NameEditor>,
    error: Option<String>,
}

struct FileMenu {
    entry: Option<Entry>,
    position: Point<Pixels>,
}

#[derive(Clone)]
enum NameAction {
    Create { folder: PathBuf, directory: bool },
    Rename(PathBuf),
}

impl NameAction {
    fn title(&self) -> &'static str {
        match self {
            Self::Create {
                directory: true, ..
            } => "New folder",
            Self::Create {
                directory: false, ..
            } => "New file",
            Self::Rename(_) => "Rename",
        }
    }
}

struct NameEditor {
    action: NameAction,
    field: TextField,
    focus: FocusHandle,
}

impl FileExplorer {
    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    /// Git marks (M, A, ?) by path relative to the root.
    pub(super) fn marks(&self) -> &HashMap<PathBuf, char> {
        &self.marks
    }

    pub(super) fn is_busy(&self) -> bool {
        self.operation.is_some()
    }

    fn new(root: PathBuf, git_enabled: bool, focus: FocusHandle) -> Self {
        Self {
            root,
            git_enabled,
            focus,
            scroll: ScrollHandle::new(),
            marks: HashMap::new(),
            folders: HashMap::new(),
            expanded: HashSet::new(),
            reads: HashMap::new(),
            status: None,
            operation: None,
            selected: None,
            menu: None,
            editor: None,
            error: None,
        }
    }

    fn rows(&self) -> Vec<(usize, &Entry)> {
        fn append<'a>(
            tree: &'a FileExplorer,
            directory: &Path,
            depth: usize,
            rows: &mut Vec<(usize, &'a Entry)>,
        ) {
            if let Some(entries) = tree.folders.get(directory) {
                for entry in entries {
                    if rows.len() == MAX_ROWS {
                        break;
                    }
                    rows.push((depth, entry));
                    if tree.expanded.contains(&entry.path) {
                        append(tree, &entry.path, depth + 1, rows);
                    }
                }
            }
        }

        let mut rows = Vec::new();
        append(self, Path::new(""), 0, &mut rows);
        rows
    }
}

impl Superior {
    /// Open the folders of `path` (relative) in the tree and select it.
    pub(super) fn reveal_in_file_tree(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(tree) = self.file_explorer.as_mut() else { return };
        let folders: Vec<PathBuf> = path.ancestors().skip(1).filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf).collect();
        let mut load = Vec::new();
        for folder in folders.into_iter().rev() {
            if tree.expanded.insert(folder.clone()) && !tree.folders.contains_key(&folder) {
                load.push(folder);
            }
        }
        tree.selected = Some(path.to_path_buf());
        for folder in load {
            self.load_file_directory(folder, cx);
        }
    }

    fn load_file_directory(&mut self, directory: PathBuf, cx: &mut Context<Self>) {
        let Some(tree) = self.file_explorer.as_mut() else {
            return;
        };
        let root = tree.root.clone();
        let relative = directory.clone();
        let io = cx
            .background_executor()
            .spawn(async move { project_files::read_dir(&root, &relative) });
        let path = directory.clone();
        tree.reads.insert(
            directory,
            cx.spawn(async move |this, cx| {
                let result = io.await;
                let _ = this.update(cx, |this, cx| {
                    let Some(tree) = this.file_explorer.as_mut() else {
                        return;
                    };
                    match result {
                        Ok(entries) => {
                            tree.folders.insert(path.clone(), entries);
                        }
                        Err(error) => {
                            tree.folders.remove(&path);
                            tree.expanded.remove(&path);
                            tree.error = Some(error.to_string());
                        }
                    }
                    tree.reads.remove(&path);
                    cx.notify();
                });
            }),
        );
    }

    pub(super) fn load_file_marks(&mut self, cx: &mut Context<Self>) {
        let Some(tree) = self.file_explorer.as_mut().filter(|tree| tree.git_enabled) else {
            return;
        };
        let root = tree.root.clone();
        let io = cx
            .background_executor()
            .spawn(async move { project_files::git_marks(&root) });
        tree.status = Some(cx.spawn(async move |this, cx| {
            let marks = io.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(tree) = this.file_explorer.as_mut() {
                    tree.marks = marks;
                    tree.status = None;
                    cx.notify();
                }
            });
        }));
    }

    fn refresh_files(&mut self, cx: &mut Context<Self>) {
        let Some(tree) = self.file_explorer.as_mut() else {
            return;
        };
        tree.error = None;
        let folders: Vec<_> = tree
            .expanded
            .iter()
            .cloned()
            .chain([PathBuf::new()])
            .collect();
        for folder in folders {
            self.load_file_directory(folder, cx);
        }
        self.load_file_marks(cx);
        cx.notify();
    }

    fn toggle_file_folder(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(tree) = self.file_explorer.as_mut() else {
            return;
        };
        if !tree.expanded.remove(&path) {
            tree.expanded.insert(path.clone());
            self.load_file_directory(path, cx);
        }
        cx.notify();
    }

    fn open_file(&self, path: &Path, cx: &mut Context<Self>) {
        let Some(tree) = self.file_explorer.as_ref() else {
            return;
        };
        if let Ok(url) = url::Url::from_file_path(tree.root.join(path)) {
            cx.open_url(url.as_str());
        }
    }

    fn drop_file_into_folder(
        &mut self,
        file: &FileDrag,
        folder: &Path,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .file_explorer
            .as_ref()
            .is_some_and(|tree| tree.root == file.root)
        {
            self.run_file_action(
                Action::Move {
                    source: file.path.clone(),
                    folder: folder.to_owned(),
                },
                window,
                cx,
            );
        }
    }

    fn run_file_action(&mut self, action: Action, window: &Window, cx: &mut Context<Self>) {
        let Some(tree) = self
            .file_explorer
            .as_mut()
            .filter(|tree| tree.operation.is_none())
        else {
            return;
        };
        tree.menu = None;
        tree.error = None;
        let root = tree.root.clone();
        let previous = match &action {
            Action::Rename { source, .. } | Action::Move { source, .. } => Some(source.clone()),
            _ => None,
        };
        if previous
            .as_ref()
            .is_some_and(|path| self.file_editor.saving_path(&root, path))
        {
            tree.error = Some("Wait for the editor to finish saving this file.".into());
            cx.notify();
            return;
        }
        let doc_root = root.clone();
        let open_new_file = matches!(
            &action,
            Action::Create {
                directory: false,
                ..
            }
        );
        let io = cx
            .background_executor()
            .spawn(async move { action.run(&root) });
        tree.operation = Some(cx.spawn_in(window, async move |this, cx| {
            let result = io.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(tree) = this.file_explorer.as_mut() else {
                    return;
                };
                tree.operation = None;
                match result {
                    Ok(path) => {
                        if tree.editor.take().is_some() && this.mode == super::AppMode::Files {
                            window.focus(&tree.focus, cx);
                        }
                        if let Some(source) = previous.as_ref().filter(|before| **before != path) {
                            this.file_editor.relocate(&doc_root, source, &path);
                            tree.expanded.retain(|p| !p.starts_with(source));
                            tree.folders.retain(|p, _| !p.starts_with(source));
                            tree.reads.retain(|p, _| !p.starts_with(source));
                        }
                        if let Some(parent) = path
                            .parent()
                            .filter(|parent| !parent.as_os_str().is_empty())
                        {
                            tree.expanded.insert(parent.to_owned());
                        }
                        tree.selected = Some(path.clone());
                        if this.mode == super::AppMode::Files {
                            this.refresh_files(cx);
                            if open_new_file {
                                this.open_in_file_editor(path, window, cx);
                            }
                        }
                    }
                    Err(error) => tree.error = Some(error.to_string()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn open_file_menu(
        &mut self,
        entry: Option<Entry>,
        mut position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tree) = self.file_explorer.as_mut() else {
            return;
        };
        position.x = position.x.min(window.viewport_size().width - px(208.0));
        position.y = position.y.min(window.viewport_size().height - px(246.0));
        tree.selected = entry.as_ref().map(|item| item.path.clone());
        tree.menu = Some(FileMenu { entry, position });
        window.focus(&tree.focus, cx);
        cx.notify();
    }

    fn edit_file_name(
        &mut self,
        action: NameAction,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tree) = self.file_explorer.as_mut() else {
            return;
        };
        tree.menu = None;
        tree.error = None;
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        tree.editor = Some(NameEditor {
            action,
            field: TextField {
                text: name,
                ..Default::default()
            },
            focus,
        });
        cx.notify();
    }

    fn cancel_file_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tree) = self
            .file_explorer
            .as_mut()
            .filter(|tree| tree.operation.is_none())
        {
            tree.editor = None;
            tree.error = None;
            window.focus(&tree.focus, cx);
            cx.notify();
        }
    }

    fn submit_file_name(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(editor) = self
            .file_explorer
            .as_ref()
            .and_then(|tree| tree.editor.as_ref())
        else {
            return;
        };
        let name = editor.field.text.clone();
        let action = match editor.action.clone() {
            NameAction::Create { folder, directory } => Action::Create {
                folder,
                name,
                directory,
            },
            NameAction::Rename(source) => Action::Rename { source, name },
        };
        self.run_file_action(action, window, cx);
    }

    fn file_tree_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tree) = self.file_explorer.as_mut() else {
            return;
        };
        let key = event.keystroke.key.as_str();
        if key == "escape" {
            if tree.menu.take().is_none() {
                self.focus_active(window, cx);
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        let rows = tree.rows();
        let index = tree
            .selected
            .as_ref()
            .and_then(|path| rows.iter().position(|(_, entry)| &entry.path == path));
        let current = index.map(|i| rows[i].1.clone());
        match key {
            "up" | "down" if !rows.is_empty() => {
                let next = match index {
                    Some(i) if key == "up" => i.saturating_sub(1),
                    Some(i) => (i + 1).min(rows.len() - 1),
                    None => 0,
                };
                tree.selected = Some(rows[next].1.path.clone());
                tree.scroll.scroll_to_item(next);
            }
            "left" => {
                let Some(entry) = current else { return };
                if !tree.expanded.remove(&entry.path) {
                    if let Some(parent) = entry
                        .path
                        .parent()
                        .filter(|path| !path.as_os_str().is_empty())
                    {
                        tree.selected = Some(parent.to_owned());
                    }
                }
            }
            "right" | "enter" => {
                let Some(entry) = current else { return };
                if entry.directory {
                    if key == "right" && tree.expanded.contains(&entry.path) {
                        if let Some(child) = tree
                            .folders
                            .get(&entry.path)
                            .and_then(|entries| entries.first())
                        {
                            tree.selected = Some(child.path.clone());
                        }
                    } else {
                        self.toggle_file_folder(entry.path, cx);
                    }
                } else if key == "enter" {
                    self.open_in_file_editor(entry.path, window, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn render_file_explorer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let target = self.state.active_target()?;
        let root = self.state.target_path(&target)?;
        let git_enabled = self.git_enabled(&target);
        if self
            .file_explorer
            .as_ref()
            .is_none_or(|tree| tree.root != root || tree.git_enabled != git_enabled)
        {
            self.file_explorer = Some(FileExplorer::new(root, git_enabled, cx.focus_handle()));
            self.refresh_files(cx);
        }
        let tree = self.file_explorer.as_ref()?;
        let rows = tree.rows();
        let empty = rows.is_empty();
        let limited = rows.len() == MAX_ROWS;
        let rows = rows
            .into_iter()
            .enumerate()
            .map(|(index, (depth, entry))| self.file_row(tree, index, depth, entry, cx));
        let loading = tree.reads.contains_key(Path::new(""));
        let root_name = tree
            .root
            .file_name()
            .unwrap_or(tree.root.as_os_str())
            .to_string_lossy()
            .into_owned();
        Some(
            div()
                .id("file-explorer")
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .track_focus(&tree.focus)
                .on_key_down(cx.listener(Self::file_tree_key))
                .child(
                    div()
                        .id("file-explorer-header")
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_1()
                        .h(px(38.0))
                        .pl_3()
                        .pr_1p5()
                        .border_b_1()
                        .border_color(theme::edge())
                        .drag_over::<FileDrag>(|style, _, _, _| style.bg(theme::accent_bg()))
                        .on_drop(cx.listener(|this, file: &FileDrag, window, cx| {
                            cx.stop_propagation();
                            this.drop_file_into_folder(file, Path::new(""), window, cx);
                        }))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                                this.open_file_menu(None, event.position, window, cx);
                            }),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .truncate()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme::fg_dim())
                                .child(root_name.to_uppercase()),
                        )
                        .child(
                            button("file-explorer-new", "+")
                                .tooltip(Tooltip::text("File and folder actions"))
                                .on_click(cx.listener(
                                    |this, event: &gpui::ClickEvent, window, cx| {
                                        this.open_file_menu(None, event.position(), window, cx);
                                    },
                                )),
                        )
                        .child(
                            button("file-explorer-refresh", "↻")
                                .tooltip(Tooltip::text("Refresh files"))
                                .on_click(cx.listener(|this, _, _, cx| this.refresh_files(cx))),
                        ),
                )
                .children(
                    tree.error
                        .as_ref()
                        .filter(|_| tree.editor.is_none())
                        .map(|error| {
                            div()
                                .px_3()
                                .py_2()
                                .text_xs()
                                .text_color(theme::danger())
                                .child(error.clone())
                        }),
                )
                .child(
                    div()
                        .id("file-explorer-list")
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&tree.scroll)
                        .px_1p5()
                        .py_1p5()
                        .children(rows)
                        .when(empty && tree.error.is_none(), |el| {
                            el.child(
                                div()
                                    .px_2()
                                    .py_2()
                                    .text_xs()
                                    .text_color(theme::fg_muted())
                                    .child(if loading {
                                        "Loading files…"
                                    } else {
                                        "This folder is empty."
                                    }),
                            )
                        })
                        .when(limited, |el| {
                            el.child(
                                div()
                                    .px_2()
                                    .py_2()
                                    .text_xs()
                                    .text_color(theme::fg_muted())
                                    .child("Collapse folders to see more entries."),
                            )
                        }),
                )
                .into_any_element(),
        )
    }

    fn file_row(
        &self,
        tree: &FileExplorer,
        index: usize,
        depth: usize,
        entry: &Entry,
        cx: &Context<Self>,
    ) -> AnyElement {
        let name = entry.name().to_string_lossy().into_owned();
        let path = entry.path.clone();
        let menu = entry.clone();
        let folder = entry.folder().to_owned();
        let directory = entry.directory;
        let expanded = tree.expanded.contains(&entry.path);
        let selected = tree.selected.as_ref() == Some(&path);
        let drag = FileDrag {
            root: tree.root.clone(),
            path: path.clone(),
        };
        let file_type = crate::file_types::file_type(&path);
        let (glyph, glyph_color) = if directory {
            (if expanded { "folder-open" } else { "folder" }, theme::accent())
        } else if entry.link {
            ("external", theme::fg_muted())
        } else if let Some((dark, light)) = file_type.tint {
            let glyph = if file_type.syntax == "text" { "file" } else { "file-code" };
            (glyph, theme::pick(dark, light))
        } else {
            ("file", theme::fg_muted())
        };
        let mark = tree.marks.get(&entry.path).copied();
        let mark_color = mark.map(|status| match status {
            'A' | '?' => theme::status(),
            'D' | 'U' => theme::danger(),
            _ => theme::warn(),
        });
        let depth = depth.min(5);
        // One thin line per parent folder, under the parent's chevron.
        let guides = (0..depth).map(|level| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(9.0 + level as f32 * 12.0))
                .w(px(1.0))
                .bg(theme::edge())
        });
        div()
            .id(("file-explorer-row", index))
            .flex()
            .flex_none()
            .items_center()
            .relative()
            .h(px(24.0))
            .pl(px(4.0 + depth as f32 * 12.0))
            .pr_1p5()
            .gap_1p5()
            .rounded_md()
            .text_xs()
            .text_color(theme::fg_dim())
            .cursor_pointer()
            .when(selected, |el| el.bg(theme::accent_bg()).text_color(theme::fg()))
            .hover(|style| style.bg(theme::hover()))
            .drag_over::<FileDrag>(|style, _, _, _| style.bg(theme::accent_bg()))
            .on_drag(drag, |file, _, _, cx| {
                let label = file
                    .path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                cx.new(|_| super::panes_view::DragPreview(label.into()))
            })
            .on_drop(cx.listener(move |this, file: &FileDrag, window, cx| {
                cx.stop_propagation();
                this.drop_file_into_folder(file, &folder, window, cx)
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                    this.open_file_menu(Some(menu.clone()), event.position, window, cx);
                    cx.stop_propagation();
                }),
            )
            .on_click(
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    if let Some(tree) = this.file_explorer.as_mut() {
                        tree.selected = Some(path.clone());
                        window.focus(&tree.focus, cx);
                    }
                    if directory && event.click_count() == 1 {
                        this.toggle_file_folder(path.clone(), cx);
                    } else if !directory {
                        this.open_in_file_editor(path.clone(), window, cx);
                    }
                    cx.notify();
                }),
            )
            .tooltip(Tooltip::text(entry.path.display().to_string()))
            .children(guides)
            .child(
                div()
                    .w(px(10.0))
                    .flex_none()
                    .text_color(theme::fg_muted())
                    .child(if directory {
                        if expanded {
                            "▾"
                        } else {
                            "▸"
                        }
                    } else {
                        ""
                    }),
            )
            .child(icon(glyph, 14.0, glyph_color))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when_some(mark_color.filter(|_| !directory), |el, color| el.text_color(color))
                    .child(name),
            )
            .children(mark.zip(mark_color).map(|(status, color)| {
                if directory {
                    div().flex_none().size(px(6.0)).mr_1().rounded_full().bg(color)
                } else {
                    div()
                        .flex_none()
                        .w(px(12.0))
                        .text_center()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(color)
                        .child(status.to_string())
                }
            }))
            .into_any_element()
    }

    pub(super) fn render_file_overlays(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if self.mode != super::AppMode::Files || self.view == super::MainView::Settings {
            return None;
        }
        let tree = self.file_explorer.as_ref()?;
        if let Some(editor) = &tree.editor {
            let panel = div()
                .id("file-name-dialog")
                .w(px(360.0))
                .flex()
                .flex_col()
                .gap_2()
                .p_4()
                .rounded_lg()
                .bg(theme::panel())
                .border_1()
                .border_color(theme::edge())
                .track_focus(&editor.focus)
                .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                    match e.keystroke.key.as_str() {
                        "escape" => this.cancel_file_name(window, cx),
                        "enter" => this.submit_file_name(window, cx),
                        _ => {
                            let Some(tree) = this
                                .file_explorer
                                .as_mut()
                                .filter(|tree| tree.operation.is_none())
                            else {
                                return;
                            };
                            let Some(editor) = tree.editor.as_mut() else {
                                return;
                            };
                            if !editor.field.key(&e.keystroke, cx) {
                                return;
                            }
                            tree.error = None;
                            cx.notify();
                        }
                    }
                    cx.stop_propagation();
                }))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(editor.action.title())
                .child(editor.field.render("Name"))
                .children(tree.error.as_ref().map(|error| {
                    div()
                        .text_color(theme::danger())
                        .text_xs()
                        .child(error.clone())
                }))
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap_1()
                        .child(outlined("cancel-file-name", "Cancel").on_click(
                            cx.listener(|this, _, window, cx| this.cancel_file_name(window, cx)),
                        ))
                        .child(
                            outlined(
                                "apply-file-name",
                                if tree.operation.is_some() {
                                    "Working…"
                                } else {
                                    "Apply"
                                },
                            )
                            .on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.submit_file_name(window, cx)
                                }),
                            ),
                        ),
                );
            return Some(
                deferred(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .justify_center()
                        .items_start()
                        .pt(px(100.0))
                        .bg(theme::backdrop())
                        .occlude()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| this.cancel_file_name(window, cx)),
                        )
                        .child(panel),
                )
                .with_priority(2)
                .into_any_element(),
            );
        }

        let menu = tree.menu.as_ref()?;
        let entry = menu.entry.clone();
        let folder = entry
            .as_ref()
            .map(|item| item.folder().to_owned())
            .unwrap_or_default();
        let path = entry
            .as_ref()
            .map(|item| item.path.clone())
            .unwrap_or_default();
        let disk_path = tree.root.join(&path);
        let directory = entry.as_ref().is_none_or(|item| item.directory);
        let mut actions = div()
            .absolute()
            .top(menu.position.y)
            .left(menu.position.x)
            .w(px(200.0))
            .flex()
            .flex_col()
            .gap_1()
            .p_1()
            .rounded_lg()
            .shadow_lg()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::edge())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        for (is_folder, label) in [(false, "New file…"), (true, "New folder…")] {
            let folder = folder.clone();
            actions = actions.child(outlined(label, label).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.edit_file_name(
                        NameAction::Create {
                            folder: folder.clone(),
                            directory: is_folder,
                        },
                        String::new(),
                        window,
                        cx,
                    );
                },
            )));
        }
        if let Some(entry) = entry {
            let source = entry.path.clone();
            let name = entry.name().to_string_lossy().into_owned();
            actions = actions.child(outlined("rename-file", "Rename…").on_click(cx.listener(
                move |this, _, window, cx| {
                    this.edit_file_name(
                        NameAction::Rename(source.clone()),
                        name.clone(),
                        window,
                        cx,
                    );
                },
            )));
            if entry.file {
                let source = entry.path.clone();
                actions = actions.child(outlined("duplicate-file", "Duplicate").on_click(
                    cx.listener(move |this, _, window, cx| {
                        this.run_file_action(
                            Action::Duplicate {
                                source: source.clone(),
                            },
                            window,
                            cx,
                        );
                    }),
                ));
            }
        }
        actions = actions
            .when(!directory, |el| {
                el.child(
                    outlined("open-file-default", "Open in default app").on_click(cx.listener({
                        let path = path.clone();
                        move |this, _, _, cx| {
                            this.open_file(&path, cx);
                            this.close_file_menu(cx);
                        }
                    })),
                )
            })
            .when(!path.as_os_str().is_empty(), |el| {
                el.child(
                    outlined("copy-relative-file-path", "Copy relative path").on_click(
                        cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(
                                path.display().to_string(),
                            ));
                            this.close_file_menu(cx);
                        }),
                    ),
                )
            })
            .child(
                outlined("reveal-explorer-file", super::reveal::LABEL).on_click(cx.listener(
                    move |this, _, window, cx| {
                        super::reveal::path_in_file_manager(&disk_path, window, cx);
                        this.close_file_menu(cx);
                    },
                )),
            );
        Some(
            deferred(
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.close_file_menu(cx)),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, _, _, cx| this.close_file_menu(cx)),
                    )
                    .child(actions),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    fn close_file_menu(&mut self, cx: &mut Context<Self>) {
        if let Some(tree) = self.file_explorer.as_mut() {
            tree.menu = None;
            cx.notify();
        }
    }
}
