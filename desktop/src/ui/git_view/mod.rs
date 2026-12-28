//! Git view (GitHub Desktop style): header with repository / worktree /
//! branch pickers and the sync button; left Changes | History; right diff.

mod change_menu;
mod changes;
pub(super) use changes::status_badge;
mod diff;
mod graph;
mod header;
mod history;
mod resize;

use resize::GitDivider;

use super::text_field::TextField;
use super::Superior;
use crate::gitdata::{self, Commit, CommitDetail, DiffLine, FileChange, SplitRow};
use crate::state::Target;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, FocusHandle, ListAlignment, ListState, UniformListScrollHandle, Window};
use std::time::SystemTime;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GitTab {
    Changes,
    History,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HeaderMenu {
    Worktree,
}

pub enum DiffState {
    Empty,
    Loading,
    /// `widths`: the longest line in characters: unified, left half, right half.
    Ready { lines: Vec<DiffLine>, rows: Vec<SplitRow>, widths: [usize; 3] },
    Error(String),
}

pub struct GitView {
    pub tab: GitTab,
    pub loaded_for: Option<Target>,
    pub loading: bool,
    pub error: Option<String>,
    pub changes: Vec<FileChange>,
    pub selected_change: Option<usize>,
    pub commits: Vec<Commit>,
    /// One row per commit, and the number of lane columns.
    pub graph: (Vec<crate::git_graph::GraphRow>, usize),
    pub selected_commit: Option<usize>,
    pub detail: Option<CommitDetail>,
    pub selected_file: usize,
    /// The commit description shows in full, not as two lines.
    pub body_expanded: bool,
    pub diff: DiffState,
    /// Bumped per diff request so a late answer never replaces a newer one.
    diff_request: u64,
    pub diff_settings_open: bool,
    pub menu: Option<HeaderMenu>,
    /// Right-click menu of the Changes list.
    pub change_menu: Option<change_menu::ChangeMenu>,
    pub last_fetch: Option<SystemTime>,
    pub summary: TextField,
    pub description: TextField,
    pub summary_focus: FocusHandle,
    pub description_focus: FocusHandle,
    pub committing: bool,
    pub commits_scroll: UniformListScrollHandle,
    pub diff_scroll: UniformListScrollHandle,
    /// Rows of the diff with wrapped lines (each row has its own height).
    pub diff_list: ListState,
}

impl GitView {
    pub fn new(cx: &mut Context<Superior>) -> Self {
        Self {
            tab: GitTab::Changes,
            loaded_for: None,
            loading: false,
            error: None,
            changes: Vec::new(),
            selected_change: None,
            commits: Vec::new(),
            graph: (Vec::new(), 0),
            selected_commit: None,
            detail: None,
            selected_file: 0,
            body_expanded: false,
            diff: DiffState::Empty,
            diff_request: 0,
            diff_settings_open: false,
            menu: None,
            change_menu: None,
            last_fetch: None,
            summary: TextField::default(),
            description: TextField::multiline(),
            summary_focus: cx.focus_handle(),
            description_focus: cx.focus_handle(),
            committing: false,
            commits_scroll: UniformListScrollHandle::new(),
            diff_scroll: UniformListScrollHandle::new(),
            diff_list: ListState::new(0, ListAlignment::Top, px(400.0)),
        }
    }
}

impl Superior {
    fn active_repo(&self) -> Option<(Target, std::path::PathBuf)> {
        let target = self.state.active_target().filter(|target| self.git_enabled(target))?;
        let path = self.state.target_path(&target)?;
        Some((target, path))
    }

    /// Reload changes, history and fetch time for the active target.
    pub fn reload_git_view(&mut self, cx: &mut Context<Self>) {
        let Some((target, path)) = self.active_repo() else { return };
        if self.git_view.loaded_for.as_ref() != Some(&target) {
            self.git_view.selected_change = None;
            self.git_view.selected_commit = None;
            self.git_view.detail = None;
            self.git_view.diff = DiffState::Empty;
        }
        self.git_view.loaded_for = Some(target.clone());
        self.git_view.loading = true;
        let task = cx.background_executor().spawn(async move {
            let changes = gitdata::status(&path);
            let commits = gitdata::log(&path, 500);
            let graph = commits
                .as_ref()
                .map(|c| crate::git_graph::layout(c.iter().map(|c| (c.sha.as_str(), c.parents.as_slice()))))
                .unwrap_or_default();
            (changes, commits, graph, gitdata::last_fetch(&path))
        });
        cx.spawn(async move |this, cx| {
            let (changes, commits, graph, fetched) = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.git_view.loaded_for.as_ref() != Some(&target) || !this.git_enabled(&target) {
                    return;
                }
                let v = &mut this.git_view;
                v.loading = false;
                v.last_fetch = fetched;
                v.error = changes.as_ref().err().cloned();
                // Keep the selected file / commit when it still exists.
                let old_path = v.selected_change.and_then(|i| v.changes.get(i)).map(|c| c.path.clone());
                v.changes = changes.unwrap_or_default();
                v.selected_change = old_path
                    .and_then(|p| v.changes.iter().position(|c| c.path == p))
                    .or((!v.changes.is_empty()).then_some(0));
                let old_sha = v.selected_commit.and_then(|i| v.commits.get(i)).map(|c| c.sha.clone());
                v.commits = commits.unwrap_or_default();
                v.graph = graph;
                v.selected_commit = old_sha.and_then(|s| v.commits.iter().position(|c| c.sha == s));
                match v.tab {
                    GitTab::Changes => this.load_change_diff(cx),
                    GitTab::History if v.selected_commit.is_none() && !v.commits.is_empty() => this.select_commit(0, cx),
                    GitTab::History => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_git_tab(&mut self, tab: GitTab, cx: &mut Context<Self>) {
        self.git_view.tab = tab;
        self.git_view.diff = DiffState::Empty;
        match tab {
            GitTab::Changes => self.load_change_diff(cx),
            GitTab::History => match self.git_view.selected_commit {
                Some(ix) => self.select_commit(ix, cx),
                None if !self.git_view.commits.is_empty() => self.select_commit(0, cx),
                None => {}
            },
        }
        cx.notify();
    }

    /// Fetch a diff in the background; stale answers are dropped.
    fn load_diff<F>(&mut self, fetch: F, cx: &mut Context<Self>)
    where
        F: FnOnce() -> Result<String, String> + Send + 'static,
    {
        self.git_view.diff_request += 1;
        let request = self.git_view.diff_request;
        self.git_view.diff = DiffState::Loading;
        let task = cx.background_executor().spawn(async move {
            fetch().map(|raw| {
                let lines = gitdata::parse_diff(&raw);
                let rows = gitdata::split_rows(&lines);
                let widths = diff::widths(&lines, &rows);
                (lines, rows, widths)
            })
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.git_view.diff_request != request {
                    return;
                }
                this.git_view.diff_list.reset(0);
                this.git_view.diff = match result {
                    Ok((lines, ..)) if lines.is_empty() => DiffState::Error("No changes to show.".into()),
                    Ok((lines, rows, widths)) => DiffState::Ready { lines, rows, widths },
                    Err(err) => DiffState::Error(err),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub fn load_change_diff(&mut self, cx: &mut Context<Self>) {
        let Some((_, path)) = self.active_repo() else { return };
        let Some(change) = self.git_view.selected_change.and_then(|i| self.git_view.changes.get(i)).cloned() else {
            self.git_view.diff = DiffState::Empty;
            return;
        };
        let ignore_ws = self.state.settings.diff_hide_whitespace;
        self.load_diff(move || gitdata::worktree_diff(&path, &change, ignore_ws), cx);
    }

    pub fn load_commit_file_diff(&mut self, cx: &mut Context<Self>) {
        let Some((_, path)) = self.active_repo() else { return };
        let Some(detail) = self.git_view.detail.as_ref() else { return };
        let Some(file) = detail.files.get(self.git_view.selected_file).map(|f| f.path.clone()) else {
            self.git_view.diff = DiffState::Empty;
            return;
        };
        let sha = detail.commit.sha.clone();
        let ignore_ws = self.state.settings.diff_hide_whitespace;
        self.load_diff(move || gitdata::commit_diff(&path, &sha, &file, ignore_ws), cx);
    }

    /// Reload whichever diff is on screen (after a diff setting changed).
    pub fn reload_diff(&mut self, cx: &mut Context<Self>) {
        match self.git_view.tab {
            GitTab::Changes => self.load_change_diff(cx),
            GitTab::History => self.load_commit_file_diff(cx),
        }
    }

    pub fn select_commit(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some((_, path)) = self.active_repo() else { return };
        let Some(sha) = self.git_view.commits.get(ix).map(|c| c.sha.clone()) else { return };
        if self.git_view.selected_commit != Some(ix) {
            self.git_view.body_expanded = false;
        }
        self.git_view.selected_commit = Some(ix);
        self.git_view.selected_file = 0;
        self.git_view.diff = DiffState::Loading;
        let task = cx.background_executor().spawn(async move { gitdata::commit_detail(&path, &sha) });
        cx.spawn(async move |this, cx| {
            let detail = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.git_view.selected_commit != Some(ix) {
                    return;
                }
                match detail {
                    Ok(detail) => {
                        this.git_view.detail = Some(detail);
                        this.load_commit_file_diff(cx);
                    }
                    Err(err) => this.git_view.diff = DiffState::Error(err),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(in crate::ui) fn render_git_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.active_repo().is_none() {
            return div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme::fg_muted())
                .child("Open a workspace to see its git changes.")
                .into_any_element();
        }
        let is_repo = self.state.active_target().and_then(|t| self.git.get(&t)).is_none_or(|g| g.status.is_some());
        let body = if !is_repo {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme::fg_muted())
                .child("This folder is not a git repository. Use Init git in Agents mode.")
                .into_any_element()
        } else {
            let left = match self.git_view.tab {
                GitTab::Changes => self.render_changes_list(window, cx),
                GitTab::History => self.render_history_list(cx),
            };
            let right = match self.git_view.tab {
                GitTab::Changes => self.render_change_detail(cx),
                GitTab::History => self.render_commit_detail(cx),
            };
            let list_width = self.state.settings.git_list_width;
            let row = div().id("git-body").flex().flex_1().min_h_0();
            self.git_resizable(row, GitDivider::List, cx)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .w(px(list_width))
                        .flex_none()
                        .border_r_1()
                        .border_color(theme::edge())
                        .bg(theme::panel())
                        .child(self.render_git_tabs(cx))
                        .child(left),
                )
                .child(self.git_divider(GitDivider::List))
                .child(div().flex().flex_col().flex_1().min_w_0().bg(theme::panel()).child(right))
                .into_any_element()
        };
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(self.render_git_header(cx))
            .child(body)
            .children(self.render_header_menu(cx))
            .children(self.render_change_menu(window, cx))
            .into_any_element()
    }

    fn render_git_tabs(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let tab = |id: &'static str, label: String, active: bool| {
            div()
                .id(id)
                .flex_1()
                .flex()
                .justify_center()
                .py_2()
                .cursor_pointer()
                .border_b_2()
                .border_color(if active { theme::accent() } else { gpui::transparent_black() })
                .text_color(if active { theme::fg() } else { theme::fg_dim() })
                .hover(|s| s.text_color(theme::fg()))
                .child(label)
        };
        let changes = self.git_view.changes.len();
        let t = self.git_view.tab;
        let show_graph = self.state.settings.git_show_graph;
        let graph_toggle = div()
            .id("graph-toggle")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(26.0))
            .mx_1()
            .rounded_md()
            .cursor_pointer()
            .when(show_graph, |el| el.bg(theme::accent_bg()))
            .hover(|s| s.bg(theme::hover()))
            .tooltip(crate::ui::widgets::Tooltip::text(if show_graph { "Hide branch graph" } else { "Show branch graph" }))
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.settings.git_show_graph = !this.state.settings.git_show_graph;
                this.save();
                cx.notify();
            }))
            .child(crate::icons::icon("graph", 14.0, if show_graph { theme::accent() } else { theme::fg_dim() }));
        div()
            .flex()
            .flex_none()
            .border_b_1()
            .border_color(theme::edge())
            .child(
                tab("tab-changes", if changes > 0 { format!("Changes  {changes}") } else { "Changes".into() }, t == GitTab::Changes)
                    .on_click(cx.listener(|this, _, _, cx| this.set_git_tab(GitTab::Changes, cx))),
            )
            .child(
                tab("tab-history", "History".into(), t == GitTab::History)
                    .on_click(cx.listener(|this, _, _, cx| this.set_git_tab(GitTab::History, cx))),
            )
            .when(t == GitTab::History, |el| el.child(div().flex().items_center().child(graph_toggle)))
            .into_any_element()
    }
}
