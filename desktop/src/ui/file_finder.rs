//! File finder window (Shift Shift, Cmd+P): find a file of the active
//! workspace by name and open it in Files. Type to filter, `name:42` goes
//! to a line; ↑/↓ move, Enter opens, Esc clears or closes.

use super::text_field::TextField;
use super::Superior;
use crate::file_finder::{self, Hit};
use crate::theme;
use crate::workspace_layout::AppMode;
use gpui::{
    div, prelude::*, px, AnyElement, Context, FocusHandle, FontWeight, HighlightStyle, KeyDownEvent, MouseButton, ScrollHandle, StyledText, Window,
};
use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Rows the window shows.
const LIMIT: usize = 100;
/// An index older than this is read again when the window opens.
const FRESH: Duration = Duration::from_secs(30);
/// Recent files kept per workspace.
const RECENT: usize = 20;

pub struct FileIndex {
    pub files: Arc<Vec<String>>,
    pub built: Instant,
    pub truncated: bool,
}

pub struct FileFinder {
    root: PathBuf,
    pub focus: FocusHandle,
    query: TextField,
    selected: usize,
    scroll: ScrollHandle,
    hits: Vec<Hit>,
    /// Bumped per search, so a late answer never replaces a newer one.
    request: u64,
    indexing: bool,
}

/// Byte ranges of the chars at `positions`, joined where they touch.
fn ranges(text: &str, positions: &[usize], offset: usize) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for (ix, (byte, ch)) in text.char_indices().enumerate() {
        if positions.contains(&(ix + offset)) {
            let range = byte..byte + ch.len_utf8();
            match out.last_mut() {
                Some(last) if last.end == range.start => last.end = range.end,
                _ => out.push(range),
            }
        }
    }
    out
}

impl Superior {
    pub fn toggle_file_finder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.file_finder.is_some() {
            return self.close_file_finder(window, cx);
        }
        let Some(root) = self.editor_root() else {
            self.notice = Some("Open a workspace to find its files.".into());
            return cx.notify();
        };
        if self.available_mode(AppMode::Files) != AppMode::Files {
            self.notice = Some("Turn on Files in Settings → Layout to find files.".into());
            return cx.notify();
        }
        self.palette = None;
        self.launcher = None;
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let stale = self.file_index.get(&root).is_none_or(|i| i.built.elapsed() > FRESH);
        self.file_finder = Some(FileFinder {
            root: root.clone(),
            focus,
            query: TextField::default(),
            selected: 0,
            scroll: ScrollHandle::new(),
            hits: Vec::new(),
            request: 0,
            indexing: stale,
        });
        if stale {
            self.index_files(root, cx);
        }
        self.search_files(cx);
        cx.notify();
    }

    pub fn close_file_finder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.file_finder = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Read the file list of `root` in the background, then search again.
    fn index_files(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        let list = root.clone();
        let task = cx.background_executor().spawn(async move { file_finder::list_files(&list) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok((files, truncated)) => {
                        this.file_index.insert(root.clone(), FileIndex { files: Arc::new(files), built: Instant::now(), truncated });
                    }
                    Err(err) => this.notice = Some(format!("Cannot list the files: {err}")),
                }
                if let Some(f) = this.file_finder.as_mut().filter(|f| f.root == root) {
                    f.indexing = false;
                    this.search_files(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Match the query against the index in the background.
    fn search_files(&mut self, cx: &mut Context<Self>) {
        let Some(finder) = self.file_finder.as_mut() else { return };
        let Some(index) = self.file_index.get(&finder.root) else { return };
        finder.request += 1;
        let request = finder.request;
        let root = finder.root.clone();
        let files = index.files.clone();
        let (query, _) = file_finder::parse_query(&finder.query.text);
        let mut recent: Vec<String> = self.recent_files.get(&root).map(|r| r.iter().cloned().collect()).unwrap_or_default();
        // The open file goes last: an empty query offers the one before it.
        if let Some(open) = self.file_editor.documents.get(&root).map(|d| d.relative.to_string_lossy().replace('\\', "/")) {
            if recent.first() == Some(&open) {
                let first = recent.remove(0);
                recent.push(first);
            }
        }
        let task = cx.background_executor().spawn(async move { file_finder::search(&files, &query, &recent, LIMIT) });
        cx.spawn(async move |this, cx| {
            let hits = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(f) = this.file_finder.as_mut().filter(|f| f.request == request) {
                    f.hits = hits;
                    f.selected = f.selected.min(f.hits.len().saturating_sub(1));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Remember a file opened in Files, for the finder's empty list.
    pub(super) fn note_recent_file(&mut self, root: &std::path::Path, path: &std::path::Path) {
        let path = path.to_string_lossy().replace('\\', "/");
        let list = self.recent_files.entry(root.to_path_buf()).or_default();
        list.retain(|p| p != &path);
        list.push_front(path);
        list.truncate(RECENT);
    }

    fn open_found_file(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(finder) = self.file_finder.as_ref() else { return };
        let Some(hit) = finder.hits.get(index).cloned() else { return };
        let (_, line) = file_finder::parse_query(&finder.query.text);
        let path = PathBuf::from(&hit.path);
        self.close_file_finder(window, cx);
        self.reveal_in_file_tree(&path, cx);
        let position = line.map(|(line, col)| gpui_component::input::Position { line: line - 1, character: col - 1 });
        self.open_file_at(path, position, window, cx);
    }

    fn file_finder_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(finder) = self.file_finder.as_mut() else { return };
        let count = finder.hits.len();
        let k = &event.keystroke;
        match k.key.as_str() {
            "escape" if !finder.query.text.is_empty() => {
                finder.query.text.clear();
                finder.selected = 0;
                self.search_files(cx);
            }
            "escape" => return self.close_file_finder(window, cx),
            "up" if count > 0 => finder.selected = (finder.selected + count - 1) % count,
            "down" | "tab" if count > 0 => finder.selected = (finder.selected + 1) % count,
            "enter" => {
                let ix = finder.selected;
                return self.open_found_file(ix, window, cx);
            }
            _ => {
                if !finder.query.key(k, cx) {
                    return;
                }
                finder.selected = 0;
                self.search_files(cx);
            }
        }
        if let Some(f) = self.file_finder.as_ref() {
            f.scroll.scroll_to_item(f.selected);
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn render_file_finder(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let finder = self.file_finder.as_ref()?;
        let index = self.file_index.get(&finder.root);
        let total = index.map_or(0, |i| i.files.len());
        let marks: HashMap<PathBuf, char> = self.file_explorer.as_ref().filter(|t| t.root() == finder.root).map(|t| t.marks().clone()).unwrap_or_default();
        let accent = HighlightStyle { color: Some(theme::accent()), font_weight: Some(FontWeight::BOLD), ..Default::default() };
        let rows: Vec<AnyElement> = finder
            .hits
            .iter()
            .enumerate()
            .map(|(ix, hit)| {
                let split = hit.path.rfind('/').map_or(0, |i| i + 1);
                let (dir, name) = hit.path.split_at(split);
                let name_offset = hit.path[..split].chars().count();
                let name_text = StyledText::new(name.to_string()).with_highlights(ranges(name, &hit.positions, name_offset).into_iter().map(|r| (r, accent)));
                let dir = dir.trim_end_matches('/');
                let dir_text = StyledText::new(dir.to_string()).with_highlights(ranges(dir, &hit.positions, 0).into_iter().map(|r| (r, accent)));
                let mark = marks.get(&PathBuf::from(&hit.path)).copied();
                let is_selected = ix == finder.selected;
                div()
                    .id(("file-hit", ix))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .when(is_selected, |el| el.bg(theme::accent_bg()))
                    .when(!is_selected, |el| el.hover(|s| s.bg(theme::hover())))
                    .on_click(cx.listener(move |this, _, window, cx| this.open_found_file(ix, window, cx)))
                    .child(crate::icons::icon(
                        if crate::file_types::file_type(std::path::Path::new(&hit.path)).syntax == "text" { "file" } else { "file-code" },
                        13.0,
                        theme::fg_muted(),
                    ))
                    .child(div().flex_none().max_w(px(320.0)).truncate().font_weight(FontWeight::MEDIUM).child(name_text))
                    .child(div().flex_1().min_w_0().truncate().text_xs().text_color(theme::fg_muted()).child(dir_text))
                    .children(mark.map(super::git_view::status_badge))
                    .into_any_element()
            })
            .collect();
        let status = if finder.indexing && total == 0 {
            "Indexing…".to_string()
        } else {
            let more = if index.is_some_and(|i| i.truncated) { "+" } else { "" };
            format!("{} of {total}{more} files{}", finder.hits.len(), if finder.indexing { " · updating…" } else { "" })
        };
        let empty = finder.hits.is_empty() && !(finder.indexing && total == 0);
        let panel = div()
            .id("file-finder")
            .w(px(680.0))
            .max_h(px(520.0))
            .flex()
            .flex_col()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::edge())
            .rounded_xl()
            .shadow_lg()
            .overflow_hidden()
            .track_focus(&finder.focus)
            .on_key_down(cx.listener(Self::file_finder_key))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().px_4().py_3().border_b_1().border_color(theme::edge()).child(finder.query.render_field("Find a file by name (name:42 goes to line 42)", true)))
            .child(
                div()
                    .id("file-hits")
                    .track_scroll(&finder.scroll)
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .p_1()
                    .overflow_y_scroll()
                    .children(rows)
                    .when(empty, |el| el.child(div().p_4().text_color(theme::fg_muted()).child("No file matches."))),
            )
            .child(
                div()
                    .flex()
                    .gap_3()
                    .px_4()
                    .py_2()
                    .border_t_1()
                    .border_color(theme::edge())
                    .bg(theme::bar())
                    .text_xs()
                    .text_color(theme::fg_muted())
                    .child("↑↓ move")
                    .child("Enter open")
                    .child("Esc close")
                    .child(div().flex_1())
                    .child(status),
            );
        Some(
            div()
                .id("file-finder-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .justify_center()
                .pt(px(96.0))
                .bg(theme::backdrop())
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.close_file_finder(window, cx)))
                .child(panel)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::ranges;

    #[test]
    fn highlight_ranges_join_touching_chars() {
        assert_eq!(ranges("main.rs", &[0, 1, 2, 5], 0), vec![0..3, 5..6]);
        assert_eq!(ranges("mod.rs", &[4, 5], 4), vec![0..2]);
        assert_eq!(ranges("čaj", &[1], 0), vec![2..3]);
    }
}
