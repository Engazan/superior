//! Git view header: repository, worktree and branch pickers, and the sync button.

use super::{HeaderMenu, Superior};
use crate::git::SyncAction;
use crate::gitdata::relative_time;
use crate::icons::icon;
use crate::state::Target;
use crate::theme;
use crate::usage::now_ms;
use gpui::{div, prelude::*, px, AnyElement, Context, Div, MouseButton, Stateful};

const ITEM_WIDTH: f32 = 260.0;
const HEADER_HEIGHT: f32 = 52.0;

fn header_item(id: &'static str, glyph: &'static str, caption: &str, value: String) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .w(px(ITEM_WIDTH))
        .h_full()
        .px_3()
        .border_r_1()
        .border_color(theme::edge())
        .cursor_pointer()
        .hover(|s| s.bg(theme::hover()))
        .child(icon(glyph, 16.0, theme::fg_dim()))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(div().text_xs().text_color(theme::fg_muted()).child(caption.to_string()))
                .child(div().truncate().font_weight(gpui::FontWeight::SEMIBOLD).child(value)),
        )
}

impl Superior {
    fn toggle_header_menu(&mut self, menu: HeaderMenu, cx: &mut Context<Self>) {
        self.git_view.menu = if self.git_view.menu == Some(menu) { None } else { Some(menu) };
        cx.notify();
    }

    fn header_sync_click(&mut self, cx: &mut Context<Self>) {
        // Same action as the Agents top bar; it reloads this view when done.
        self.sync_click(cx);
    }

    pub(super) fn render_git_header(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let target = self.state.active_target();
        let ws = target.as_ref().and_then(|t| self.state.workspace(&t.workspace)).cloned();
        let worktree = match (&ws, target.as_ref().and_then(|t| t.worktree.clone())) {
            (Some(ws), Some(id)) => ws.worktrees.iter().find(|w| w.id == id).map(|w| w.branch.clone()).unwrap_or_default(),
            _ => "default".into(),
        };
        let state = target.as_ref().and_then(|t| self.git.get(t));
        let status = state.and_then(|g| g.status.clone());
        let busy = state.is_some_and(|g| g.busy);
        let branch = status.as_ref().and_then(|s| s.branch.clone()).unwrap_or_else(|| "—".into());

        let repo_name = ws.as_ref().map(|w| w.name.clone()).unwrap_or_default();
        let fetched = self
            .git_view
            .last_fetch
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| format!("Last fetched {}", relative_time(d.as_secs() as i64, now_ms() / 1000)))
            .unwrap_or_else(|| "Never fetched".into());
        let sync = status.as_ref().and_then(|s| s.action().map(|a| (a, s.clone()))).map(|(action, s)| {
            let (glyph, title, detail) = match action {
                SyncAction::Fetch => ("fetch", "Fetch origin".to_string(), fetched.clone()),
                SyncAction::Pull => ("pull", "Pull origin".to_string(), format!("{} commit(s) to pull", s.behind)),
                SyncAction::Push if !s.has_upstream => ("push", "Publish branch".to_string(), "Not on the remote yet".into()),
                SyncAction::Push => ("push", "Push origin".to_string(), format!("{} commit(s) to push", s.ahead)),
            };
            let color = if action == SyncAction::Fetch { theme::fg_dim() } else { theme::accent() };
            div()
                .id("header-sync")
                .flex()
                .flex_none()
                .items_center()
                .gap_2()
                .w(px(ITEM_WIDTH))
                .h_full()
                .px_3()
                .border_r_1()
                .border_color(theme::edge())
                .cursor_pointer()
                .hover(|st| st.bg(theme::hover()))
                .when(!busy, |el| el.on_click(cx.listener(|this, _, _, cx| this.header_sync_click(cx))))
                .child(icon(glyph, 16.0, if busy { theme::fg_muted() } else { color }))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(div().truncate().font_weight(gpui::FontWeight::SEMIBOLD).child(if busy { "Working…".to_string() } else { title }))
                        .child(div().truncate().text_xs().text_color(theme::fg_muted()).child(detail)),
                )
        });

        div()
            .flex()
            .flex_none()
            .h(px(HEADER_HEIGHT))
            .bg(theme::bar())
            .border_b_1()
            .border_color(theme::edge())
            .child(
                header_item("header-repo", "terminal", "Current repository", repo_name)
                    .child(div().text_color(theme::fg_muted()).child("▾"))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_header_menu(HeaderMenu::Repository, cx))),
            )
            .child(
                header_item("header-worktree", "branch", "Current worktree", worktree)
                    .child(div().text_color(theme::fg_muted()).child("▾"))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_header_menu(HeaderMenu::Worktree, cx))),
            )
            .child(
                header_item("header-branch", "branch", "Current branch", branch)
                    .child(div().text_color(theme::fg_muted()).child("▾"))
                    .on_click(cx.listener(|this, _, window, cx| this.open_branch_picker(window, cx))),
            )
            .children(sync)
            .child(div().flex_1())
            .child(
                div()
                    .id("header-refresh")
                    .flex()
                    .items_center()
                    .px_3()
                    .cursor_pointer()
                    .text_color(if self.git_view.loading { theme::accent() } else { theme::fg_muted() })
                    .hover(|s| s.bg(theme::hover()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.refresh_active_git(cx);
                        this.reload_git_view(cx);
                    }))
                    .child("↻"),
            )
            .into_any_element()
    }

    /// Dropdown under the repository or worktree item.
    pub(super) fn render_header_menu(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.git_view.menu?;
        let active = self.state.active_target();
        let row = |id: gpui::ElementId, label: String, detail: String, current: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py_1p5()
                .rounded_md()
                .cursor_pointer()
                .hover(|s| s.bg(theme::hover()))
                .child(div().w(px(14.0)).children(current.then(|| icon("check", 13.0, theme::status()))))
                .child(div().flex_1().min_w_0().truncate().child(label))
                .child(div().text_xs().text_color(theme::fg_muted()).child(detail))
        };
        let mut rows: Vec<AnyElement> = Vec::new();
        let left = match menu {
            HeaderMenu::Repository => {
                for (ix, ws) in self.state.visible_workspaces().into_iter().enumerate() {
                    let target = Target { workspace: ws.id.clone(), worktree: None };
                    let current = active.as_ref().is_some_and(|t| t.workspace == ws.id);
                    rows.push(
                        row(("menu-repo", ix).into(), ws.name.clone(), String::new(), current)
                            .on_click(cx.listener(move |this, _, window, cx| this.pick_git_target(&target, window, cx)))
                            .into_any_element(),
                    );
                }
                0.0
            }
            HeaderMenu::Worktree => {
                let ws = active.as_ref().and_then(|t| self.state.workspace(&t.workspace)).cloned()?;
                let mut targets = vec![(Target { workspace: ws.id.clone(), worktree: None }, "default".to_string())];
                targets.extend(ws.worktrees.iter().map(|w| (Target { workspace: ws.id.clone(), worktree: Some(w.id.clone()) }, w.branch.clone())));
                for (ix, (target, label)) in targets.into_iter().enumerate() {
                    let branch = self.branches.get(&target).cloned().unwrap_or_default();
                    let current = active.as_ref() == Some(&target);
                    rows.push(
                        row(("menu-wt", ix).into(), label, branch, current)
                            .on_click(cx.listener(move |this, _, window, cx| this.pick_git_target(&target, window, cx)))
                            .into_any_element(),
                    );
                }
                let ws_id = ws.id.clone();
                rows.push(
                    div()
                        .id("menu-new-worktree")
                        .px_3()
                        .py_1p5()
                        .mt_1()
                        .rounded_md()
                        .cursor_pointer()
                        .text_color(theme::fg_dim())
                        .hover(|s| s.bg(theme::hover()).text_color(theme::fg()))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.git_view.menu = None;
                            this.open_worktree_dialog(&ws_id, window, cx);
                        }))
                        .child("+ New worktree…")
                        .into_any_element(),
                );
                ITEM_WIDTH
            }
        };
        let panel = div()
            .id("header-menu")
            .absolute()
            .top(px(HEADER_HEIGHT))
            .left(px(left))
            .w(px(ITEM_WIDTH + 40.0))
            .max_h(px(420.0))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p_1()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::edge())
            .rounded_lg()
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(rows);
        Some(
            div()
                .id("header-menu-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                    this.git_view.menu = None;
                    cx.notify();
                }))
                .child(panel)
                .into_any_element(),
        )
    }

    fn pick_git_target(&mut self, target: &Target, window: &mut gpui::Window, cx: &mut Context<Self>) {
        self.git_view.menu = None;
        self.state.select(target);
        self.save();
        self.refresh_git(target, cx);
        self.reload_git_view(cx);
        window.focus(&self.git_view.summary_focus);
        cx.notify();
    }
}
