//! Left sidebar: workspaces → "default" and worktrees → their terminals.

use super::widgets::{button, section_title, Tooltip};
use super::workspace_drag::{avatar, drag_payload, drag_preview, DraggedWorkspace};
use super::{MainView, Superior};
use crate::icons::{icon, provider_icon, terminal_icon};
use crate::state::{home_dir, Target, Workspace};
use crate::terminal::Activity;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, Div, ElementId, FontWeight, MouseButton, Stateful};
use std::path::Path;

/// Show a path with `~` for the home directory.
pub fn tilde(path: &Path) -> String {
    let home = home_dir();
    match path.strip_prefix(&home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

/// A small action that shows on row hover.
fn row_action(id: impl Into<ElementId>, glyph: &'static str, group: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .px_1()
        .rounded_sm()
        .text_color(theme::fg_muted())
        .invisible()
        .group_hover(group, |s| s.visible())
        .hover(|s| s.text_color(theme::fg()).bg(theme::edge()))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(glyph)
}

pub(super) fn activity_style(activity: Activity) -> (gpui::Hsla, &'static str) {
    match activity {
        Activity::Working => (theme::status(), "Working"),
        Activity::Waiting => (theme::warn(), "Waiting for you"),
        Activity::Done => (theme::accent(), "Done"),
        Activity::Idle => (theme::fg_muted(), "Idle"),
        Activity::Exited => (theme::fg_muted(), "Exited"),
    }
}

fn activity_dot(activity: Activity) -> impl IntoElement {
    let (color, tip) = activity_style(activity);
    div()
        .id(tip)
        .flex_none()
        .size(px(8.0))
        .rounded_full()
        .bg(color)
        .when(activity == Activity::Working, |el| el.shadow(vec![gpui::BoxShadow {
            color: gpui::Hsla { a: 0.6, ..color },
            offset: gpui::point(px(0.0), px(0.0)),
            blur_radius: px(4.0),
            spread_radius: px(0.5),
        }]))
        .tooltip(Tooltip::text(tip))
}

impl Superior {
    fn render_target(&mut self, ws: &Workspace, worktree: Option<(String, String)>, cx: &mut Context<Self>) -> Div {
        let target = Target { workspace: ws.id.clone(), worktree: worktree.as_ref().map(|(id, _)| id.clone()) };
        let is_active = self.view == MainView::Terminals && self.state.active_target().as_ref() == Some(&target);
        let branch = self.branches.get(&target).cloned();
        let (label, detail) = match &worktree {
            None => ("default".to_string(), branch),
            Some((_, wt_branch)) => (branch.unwrap_or_else(|| wt_branch.clone()), None),
        };
        let key = format!("{}:{}", ws.id, target.worktree.clone().unwrap_or_default());
        let group: &'static str = if worktree.is_some() { "worktree-row" } else { "default-row" };
        let select = target.clone();
        let (menu_target, more_target, launch_target) = (target.clone(), target.clone(), target.clone());

        let row = div()
            .id(ElementId::Name(format!("target-{key}").into()))
            .group(group)
            .flex()
            .items_center()
            .gap_1p5()
            .ml_4()
            .mr_2()
            .pl_2()
            .pr_1()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .border_l_2()
            .border_color(if is_active { theme::accent() } else { gpui::transparent_black() })
            .when(is_active, |el| el.bg(theme::accent_bg()))
            .when(!is_active, |el| el.hover(|s| s.bg(theme::hover())))
            .on_click(cx.listener(move |this, _, window, cx| this.select_target(&select, window, cx)))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &gpui::MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.open_sidebar_menu(menu_target.clone(), e.position, window, cx);
            }))
            .child(icon("branch", 13.0, if is_active { theme::accent() } else { theme::fg_muted() }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(if is_active { theme::fg() } else { theme::fg_dim() })
                    .child(label),
            )
            .children(detail.map(|b| div().flex_none().max_w(px(90.0)).truncate().text_xs().text_color(theme::fg_muted()).child(b)))
            .child(
                row_action(ElementId::Name(format!("new-term-{key}").into()), "+", group)
                    .tooltip(Tooltip::text("New terminal here"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.select_target(&launch_target, window, cx);
                        this.open_launcher(window, cx);
                    })),
            )
            .child(
                row_action(ElementId::Name(format!("menu-{key}").into()), "⋯", group)
                    .tooltip(Tooltip::text("More actions"))
                    .on_click(cx.listener(move |this, e: &gpui::ClickEvent, window, cx| {
                        cx.stop_propagation();
                        this.open_sidebar_menu(more_target.clone(), e.position(), window, cx);
                    })),
            );

        let sessions: Vec<_> = self
            .panes
            .get(&target)
            .map(|p| {
                let focused = p.focused();
                p.sessions
                    .iter()
                    .map(|s| {
                        let t = s.term.read(cx);
                        let (title, detail) = s.titles(&t.title);
                        (s.id, s.provider, title, detail, focused == Some(s.id), s.activity(cx))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let terminals = sessions.into_iter().map(|(id, provider, title, detail, focused, activity)| {
            let focus_target = target.clone();
            let close_target = target.clone();
            let active = is_active && focused;
            div()
                .id(("sidebar-terminal", id))
                .group("terminal-row")
                .flex()
                .items_center()
                .gap_2()
                .ml(px(38.0))
                .mr_2()
                .pl_2()
                .pr_1()
                .py(px(3.0))
                .rounded_md()
                .cursor_pointer()
                .text_xs()
                .text_color(if active { theme::fg() } else { theme::fg_dim() })
                .hover(|s| s.bg(theme::hover()))
                .on_click(cx.listener(move |this, _, window, cx| this.focus_pane(&focus_target, id, window, cx)))
                .child(match provider {
                    Some(p) => provider_icon(p, 12.0),
                    None => terminal_icon(12.0),
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(title))
                        .children(detail.map(|d| div().truncate().text_color(theme::fg_muted()).child(d))),
                )
                .child(activity_dot(activity))
                .child(row_action(("sidebar-terminal-close", id), "×", "terminal-row").on_click(cx.listener(
                    move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.request_close(&close_target, id, window, cx);
                    },
                )))
        });
        div().flex().flex_col().gap_0p5().child(row).children(terminals)
    }

    fn render_workspace(&mut self, ix: usize, ws: Workspace, cx: &mut Context<Self>) -> Div {
        let is_active = self.state.active_workspace.as_deref() == Some(ws.id.as_str());
        let (toggle_id, add_id) = (ws.id.clone(), ws.id.clone());
        let (image_id, drop_id) = (ws.id.clone(), ws.id.clone());
        let ws_target = Target { workspace: ws.id.clone(), worktree: None };
        let (menu_a, menu_b, menu_c) = (ws_target.clone(), ws_target.clone(), ws_target);
        let has_image = ws.image.is_some();
        // Collapsed: how many terminals run inside, and whether one works.
        let summary = ws.collapsed.then(|| {
            let activities: Vec<Activity> = self
                .panes
                .iter()
                .filter(|(t, _)| t.workspace == ws.id)
                .flat_map(|(_, p)| p.sessions.iter().map(|s| s.activity(cx)))
                .collect();
            (!activities.is_empty()).then(|| {
                let active = [Activity::Waiting, Activity::Done, Activity::Working]
                    .into_iter().find(|state| activities.contains(state));
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .px_1p5()
                    .rounded_full()
                    .bg(theme::hover())
                    .text_xs()
                    .text_color(theme::fg_muted())
                    .children(active.map(activity_dot))
                    .child(activities.len().to_string())
            })
        }).flatten();
        let picture = div()
            .id(("workspace-image", ix))
            .flex_none()
            .cursor_pointer()
            .rounded_md()
            .hover(|s| s.opacity(0.8))
            .tooltip(Tooltip::text(if has_image { "Click to change the image. Right-click for more." } else { "Click to set an image." }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &gpui::MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.open_sidebar_menu(menu_a.clone(), e.position, window, cx);
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.pick_workspace_image(&image_id, cx);
            }))
            .child(avatar(&ws, 20.0, is_active));
        let header = div()
            .id(("workspace", ix))
            .group("workspace-row")
            .flex()
            .items_center()
            .gap_1()
            .mx_2()
            .px_1()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .hover(|s| s.bg(theme::hover()))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_collapsed(&toggle_id, cx)))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &gpui::MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.open_sidebar_menu(menu_b.clone(), e.position, window, cx);
            }))
            .on_drag(drag_payload(&ws), |drag, _, _, cx| drag_preview(drag, cx))
            .child(div().w(px(14.0)).text_xs().text_color(theme::fg_muted()).child(if ws.collapsed { "▸" } else { "▾" }))
            .child(picture)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(if is_active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                    .child(ws.name.clone()),
            )
            .children(summary)
            .child(row_action(("add-worktree", ix), "+", "workspace-row").tooltip(Tooltip::text("New worktree")).on_click(cx.listener(
                move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.open_worktree_dialog(&add_id, window, cx);
                },
            )))
            .child(row_action(("workspace-menu", ix), "⋯", "workspace-row").tooltip(Tooltip::text("More actions")).on_click(cx.listener(
                move |this, e: &gpui::ClickEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_sidebar_menu(menu_c.clone(), e.position(), window, cx);
                },
            )));
        let mut col = div()
            .flex()
            .flex_col()
            .gap_0p5()
            .rounded_md()
            .drag_over::<DraggedWorkspace>(|s, _, _, _| s.bg(theme::accent_bg()))
            .on_drop(cx.listener(move |this, drag: &DraggedWorkspace, _, cx| this.drop_workspace(drag, &drop_id, cx)))
            .child(header);
        if !ws.collapsed {
            col = col.child(self.render_target(&ws, None, cx));
            for wt in &ws.worktrees {
                col = col.child(self.render_target(&ws, Some((wt.id.clone(), wt.branch.clone())), cx));
            }
        }
        col
    }

    /// Collapsed sidebar: one initial per workspace, plus add and settings.
    fn render_rail(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let active = self.state.active_workspace.clone();
        let tile = |id: ElementId, label: String, is_active: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .size(px(32.0))
                .rounded_md()
                .cursor_pointer()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if is_active { theme::accent() } else { theme::fg_dim() })
                .bg(if is_active { theme::accent_bg() } else { theme::hover() })
                .hover(|s| s.text_color(theme::fg()))
                .child(label)
        };
        let current = self.state.active_target().filter(|_| self.view == MainView::Terminals);
        let workspaces = self.state.visible_workspaces();
        let items = workspaces.into_iter().enumerate().map(|(ix, ws)| {
            let default = Target { workspace: ws.id.clone(), worktree: None };
            let in_workspace = active.as_deref() == Some(ws.id.as_str());
            let is_default = current.as_ref() == Some(&default);
            let drop_id = ws.id.clone();
            let head = div()
                .id(("rail-workspace", ix))
                .flex_none()
                .p(px(2.0))
                .rounded_lg()
                .cursor_pointer()
                .border_2()
                .border_color(if is_default { theme::accent() } else { gpui::transparent_black() })
                .hover(|s| s.opacity(0.85))
                .tooltip(Tooltip::text(format!("{} / default", ws.name)))
                .on_drag(drag_payload(&ws), |drag, _, _, cx| drag_preview(drag, cx))
                .drag_over::<DraggedWorkspace>(|s, _, _, _| s.bg(theme::accent_bg()))
                .on_drop(cx.listener(move |this, drag: &DraggedWorkspace, _, cx| this.drop_workspace(drag, &drop_id, cx)))
                .child(avatar(&ws, 28.0, in_workspace));
            let head = head.on_click(cx.listener(move |this, _, window, cx| this.select_target(&default, window, cx)));
            // Worktrees: one small branch tile each, below their workspace.
            let worktrees = ws.worktrees.iter().map(|wt| {
                let target = Target { workspace: ws.id.clone(), worktree: Some(wt.id.clone()) };
                let is_current = current.as_ref() == Some(&target);
                let branch = self.branches.get(&target).cloned().unwrap_or_else(|| wt.branch.clone());
                div()
                    .id(ElementId::Name(format!("rail-wt-{}", wt.id).into()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(26.0))
                    .rounded_md()
                    .cursor_pointer()
                    .when(is_current, |el| el.bg(theme::accent_bg()))
                    .hover(|s| s.bg(theme::hover()))
                    .tooltip(Tooltip::text(format!("{} / {branch}", ws.name)))
                    .on_click(cx.listener(move |this, _, window, cx| this.select_target(&target, window, cx)))
                    .child(icon("branch", 13.0, if is_current { theme::accent() } else { theme::fg_muted() }))
            });
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .pb_2()
                .border_b_1()
                .border_color(theme::edge())
                .child(head)
                .children(worktrees)
        });
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .py_3()
            .w(px(52.0))
            .flex_none()
            .bg(theme::panel())
            .border_r_1()
            .border_color(theme::edge())
            .child(
                div()
                    .id("rail-list")
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_2()
                    .flex_1()
                    .overflow_y_scroll()
                    .children(items)
                    .child(
                        tile("rail-add".into(), "+".into(), false)
                            .on_click(cx.listener(|this, _, window, cx| this.add_workspace_dialog(window, cx))),
                    ),
            )
            .children(self.render_update(true))
            .child(
                tile("rail-settings".into(), "⚙".into(), self.view == MainView::Settings)
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_settings(window, cx))),
            )
            .into_any_element()
    }

    pub(super) fn render_sidebar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.state.sidebar_collapsed {
            return self.render_rail(cx);
        }
        let workspaces = self.state.visible_workspaces();
        let empty = workspaces.is_empty();
        let count = workspaces.len();
        let rows: Vec<Div> = workspaces.into_iter().enumerate().map(|(ix, ws)| self.render_workspace(ix, ws, cx)).collect();

        div()
            .flex()
            .flex_col()
            .w(px(self.state.sidebar_width))
            .flex_none()
            .relative()
            .bg(theme::panel())
            .border_r_1()
            .border_color(theme::edge())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_4()
                    .pt_3()
                    .pb_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(section_title("Workspaces"))
                            .when(count > 0, |el| el.child(div().px_1p5().rounded_full().bg(theme::hover()).text_xs().text_color(theme::fg_muted()).child(count.to_string()))),
                    )
                    .child(
                        button("add-workspace", "+")
                            .tooltip(Tooltip::text("Add project (open a folder or clone)"))
                            .on_click(cx.listener(|this, _, window, cx| this.add_workspace_dialog(window, cx))),
                    ),
            )
            .child(
                div()
                    .id("workspace-list")
                    .flex()
                    .flex_col()
                    .gap_2()
                    .flex_1()
                    .overflow_y_scroll()
                    .children(rows)
                    .when(empty, |el| {
                        el.child(
                            div()
                                .px_4()
                                .py_2()
                                .text_xs()
                                .text_color(theme::fg_muted())
                                .child("No workspaces in this profile. Click + to open a folder."),
                        )
                    }),
            )
            .children(self.render_update(false))
            .child(
                div().p_2().border_t_1().border_color(theme::edge()).child(
                    div()
                        .id("open-settings")
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_2()
                        .py_1p5()
                        .rounded_md()
                        .cursor_pointer()
                        .text_color(theme::fg_dim())
                        .hover(|s| s.bg(theme::hover()).text_color(theme::fg()))
                        .on_click(cx.listener(|this, _, window, cx| this.toggle_settings(window, cx)))
                        .child(div().flex().items_center().gap_2().child("⚙").child("Settings"))
                        .child(div().text_xs().text_color(theme::fg_muted()).child("⌘,")),
                ),
            )
            .child(self.sidebar_divider())
            .into_any_element()
    }
}
