//! Settings → Workspace layout: a live preview of the window, the panels of
//! the top bar (drag to sort, switch on or off), the side panels, and
//! sharing or resetting the layout.

use super::panes_view::DragPreview;
use super::settings_kit::{block, group, seg, segs, setting};
use super::widgets::{outlined, toggle};
use super::{AppMode, Superior};
use crate::icons::icon;
use crate::theme;
use crate::workspace_layout::{PanelPosition, WorkspaceLayout};
use gpui::{div, prelude::*, px, AnyElement, ClipboardItem, Context, FontWeight, SharedString};

/// Drag payload for a panel row.
#[derive(Clone)]
pub struct DraggedPanel {
    panel: AppMode,
    label: SharedString,
}

fn glyph(panel: AppMode) -> &'static str {
    match panel {
        AppMode::Agents => "terminal",
        AppMode::Git => "branch",
        AppMode::Dashboard => "dashboard",
        AppMode::Files => "folder",
    }
}

fn hint(panel: AppMode) -> &'static str {
    match panel {
        AppMode::Agents => "Terminals and agent chats of the workspace and its worktrees.",
        AppMode::Git => "History, changes and branches.",
        AppMode::Dashboard => "Issues and merge requests. Needs a forge in Integrations.",
        AppMode::Files => "Browse and edit the files of the project.",
    }
}

/// A small rounded box with the panel's icon.
fn icon_box(name: &'static str, on: bool) -> AnyElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(30.0))
        .rounded_md()
        .bg(if on { theme::accent_bg() } else { theme::hover() })
        .child(icon(name, 16.0, if on { theme::accent() } else { theme::fg_muted() }))
        .into_any_element()
}

fn pill(text: &'static str) -> AnyElement {
    div()
        .px_2()
        .py(px(2.0))
        .rounded_full()
        .bg(theme::hover())
        .text_xs()
        .text_color(theme::fg_muted())
        .child(text)
        .into_any_element()
}

/// A side panel in the preview.
fn preview_side(name: &'static str, label: &'static str) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_1()
        .rounded_md()
        .border_1()
        .border_color(theme::accent())
        .bg(theme::accent_bg())
        .text_xs()
        .text_color(theme::accent())
        .child(icon(name, 14.0, theme::accent()))
        .child(label)
        .into_any_element()
}

/// A miniature of the window with this layout.
fn preview(layout: &WorkspaceLayout) -> AnyElement {
    let tabs = layout.panels().iter().enumerate().map(|(ix, panel)| {
        let first = ix == 0;
        let color = if first { theme::accent() } else { theme::fg_muted() };
        div()
            .flex()
            .items_center()
            .gap_1()
            .px_1p5()
            .py(px(2.0))
            .rounded_md()
            .text_xs()
            .text_color(color)
            .when(first, |el| el.bg(theme::accent_bg()).font_weight(FontWeight::SEMIBOLD))
            .child(icon(glyph(*panel), 11.0, color))
            .child(panel.label())
    });
    let column = |side: PanelPosition| {
        let items: Vec<AnyElement> = [
            (layout.file_explorer(), "folder", "Files"),
            (layout.waiting_agents(), "bell", "Waiting"),
        ]
        .into_iter()
        .filter(|(position, _, _)| *position == side)
        .map(|(_, name, label)| preview_side(name, label))
        .collect();
        (!items.is_empty()).then(|| div().flex().flex_col().flex_none().gap_1().w(px(96.0)).p_1().children(items))
    };
    let main = div()
        .flex()
        .flex_1()
        .min_w_0()
        .m_1()
        .gap_1()
        .child(div().flex_none().w(px(64.0)).rounded_md().bg(theme::hover()))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .gap_1p5()
                .p_3()
                .rounded_md()
                .border_1()
                .border_color(theme::edge())
                .children([0.7, 0.5, 0.85, 0.4].map(|w| div().h(px(5.0)).w(gpui::relative(w)).rounded_full().bg(theme::hover()))),
        );
    div()
        .flex()
        .flex_col()
        .h(px(168.0))
        .rounded_lg()
        .border_1()
        .border_color(theme::edge())
        .bg(theme::bar())
        .overflow_hidden()
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .px_2()
                .h(px(30.0))
                .flex_none()
                .bg(theme::panel())
                .border_b_1()
                .border_color(theme::edge())
                .child(div().flex().gap_1().mr_2().children([0, 1, 2].map(|_| div().size(px(7.0)).rounded_full().bg(theme::edge()))))
                .children(tabs),
        )
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .children(column(PanelPosition::Left))
                .child(main)
                .children(column(PanelPosition::Right)),
        )
        .into_any_element()
}

impl Superior {
    fn render_panel_row(&self, panel: AppMode, number: Option<usize>, cx: &Context<Self>) -> AnyElement {
        let enabled = number.is_some();
        let required = panel.required();
        let control = if required {
            pill("Always on")
        } else {
            toggle(("panel-enabled", panel as usize), enabled)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_workspace_layout(|layout| layout.set_enabled(panel, !enabled), cx);
                }))
                .into_any_element()
        };
        let row = div()
            .id(("panel-row", panel as usize))
            .flex()
            .items_center()
            .gap_3()
            .w_full()
            .pl_2()
            .pr_4()
            .py_2p5()
            .child(
                div()
                    .w(px(16.0))
                    .flex_none()
                    .text_center()
                    .text_color(theme::fg_muted())
                    .child(if enabled { "⠿" } else { "" }),
            )
            .child(icon_box(glyph(panel), enabled))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().font_weight(FontWeight::MEDIUM).text_color(if enabled { theme::fg() } else { theme::fg_muted() }).child(panel.label()))
                            .children(number.map(|n| div().text_xs().text_color(theme::fg_muted()).child(format!("#{n}")))),
                    )
                    .child(div().truncate().text_xs().text_color(theme::fg_muted()).child(hint(panel))),
            )
            .child(control);
        if !enabled {
            return row.into_any_element();
        }
        row.cursor_grab()
            .hover(|s| s.bg(theme::hover()))
            .drag_over::<DraggedPanel>(|s, _, _, _| s.bg(theme::accent_bg()))
            .on_drag(DraggedPanel { panel, label: panel.label().into() }, |d, _, _, cx| {
                let label = d.label.clone();
                cx.new(|_| DragPreview(label))
            })
            .on_drop(cx.listener(move |this, dragged: &DraggedPanel, _, cx| {
                let from = dragged.panel;
                if from != panel {
                    this.edit_workspace_layout(|layout| layout.move_panel_to(from, panel), cx);
                }
            }))
            .into_any_element()
    }

    fn apply_layout_to_all(&mut self, cx: &mut Context<Self>) {
        if !self.layout_apply_all {
            self.layout_apply_all = true;
            cx.notify();
            return;
        }
        let Some(layout) = self.state.active().map(|ws| ws.layout.clone()) else { return };
        for ws in &mut self.state.workspaces {
            ws.layout = layout.clone();
        }
        self.edit_workspace_layout(|_| {}, cx);
        self.resolve_forge_projects(cx);
        self.layout_feedback = Some(Ok("Layout applied to all workspaces."));
    }

    pub(super) fn render_workspace_layout_settings(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let Some(workspace) = self.state.active() else {
            return vec![div().text_color(theme::fg_muted()).child("Open a workspace to change its layout.").into_any_element()];
        };
        let layout = &workspace.layout;
        let order = layout.panels();
        let mut panels: Vec<AnyElement> = order.iter().enumerate().map(|(ix, panel)| self.render_panel_row(*panel, Some(ix + 1), cx)).collect();
        panels.extend(AppMode::ALL.into_iter().filter(|p| !layout.is_enabled(*p)).map(|p| self.render_panel_row(p, None, cx)));

        let positions = |id: &'static str, current: PanelPosition, set: fn(&mut WorkspaceLayout, PanelPosition)| {
            segs(PanelPosition::ALL.into_iter().map(|position| {
                seg((id, position as usize), position.label(), current == position)
                    .on_click(cx.listener(move |this, _, _, cx| this.edit_workspace_layout(|layout| set(layout, position), cx)))
            }))
        };
        let side = |name: &'static str, label: &str, text: &str, control| {
            let on = name == "folder" && layout.file_explorer() != PanelPosition::Disabled
                || name == "bell" && layout.waiting_agents() != PanelPosition::Disabled;
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_4()
                .py_2p5()
                .child(icon_box(name, on))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(div().font_weight(FontWeight::MEDIUM).child(label.to_string()))
                        .child(div().text_xs().text_color(theme::fg_muted()).child(text.to_string())),
                )
                .child(control)
                .into_any_element()
        };

        let copy = outlined("copy-workspace-layout", "Copy").on_click(cx.listener(|this, _, _, cx| {
            this.layout_feedback = this.state.active().map(|ws| {
                let json = ws.layout.export().map_err(|_| "Could not copy the layout.")?;
                cx.write_to_clipboard(ClipboardItem::new_string(json));
                Ok("Layout copied as JSON.")
            });
            cx.notify();
        }));
        let paste = outlined("paste-workspace-layout", "Paste").on_click(cx.listener(|this, _, _, cx| {
            let result = cx
                .read_from_clipboard()
                .and_then(|item| item.text())
                .ok_or("Copy a workspace layout JSON first.")
                .and_then(|text| WorkspaceLayout::import(&text));
            match result {
                Ok(layout) => {
                    this.edit_workspace_layout(|current| *current = layout, cx);
                    this.layout_feedback = Some(Ok("Layout applied."));
                }
                Err(error) => this.layout_feedback = Some(Err(error)),
            }
            cx.notify();
        }));
        let all_label = if self.layout_apply_all { "Click again to confirm" } else { "Apply to all" };
        let apply_all = outlined("apply-layout-all", all_label)
            .when(self.layout_apply_all, |el| el.text_color(theme::accent()).border_color(theme::accent()))
            .on_click(cx.listener(|this, _, _, cx| this.apply_layout_to_all(cx)));
        let is_default = *layout == WorkspaceLayout::default();
        let reset = outlined("reset-workspace-layout", "Reset")
            .when(is_default, |el| el.opacity(0.5))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !is_default {
                    this.edit_workspace_layout(|layout| *layout = WorkspaceLayout::default(), cx);
                    this.layout_feedback = Some(Ok("Default layout restored."));
                }
            }));

        let mut share = vec![
            setting("Layout as JSON", "Copy it to share; paste one to replace this layout.", div().flex().gap_1().child(copy).child(paste)),
            setting("All workspaces", "Use this layout in every workspace.", apply_all),
            setting("Default layout", "All four panels, no side panels.", reset),
        ];
        if let Some(feedback) = self.layout_feedback {
            let (color, mark, message) = match feedback {
                Ok(message) => (theme::status(), "✓", message),
                Err(message) => (theme::danger(), "!", message),
            };
            share.push(block(div().flex().gap_2().text_sm().text_color(color).child(mark).child(message)));
        }

        vec![
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .text_sm()
                                .child(div().text_color(theme::fg_muted()).child("Workspace"))
                                .child(div().font_weight(FontWeight::SEMIBOLD).child(workspace.name.clone())),
                        )
                        .child(div().text_xs().text_color(theme::fg_muted()).child("Each workspace has its own layout.")),
                )
                .child(preview(layout))
                .into_any_element(),
            group("Top bar panels", Some("Drag a panel to change its place in the top bar."), panels),
            group(
                "Side panels",
                Some("Shown next to the main area. A narrow window puts both on one side."),
                vec![
                    side("folder", "File Explorer", "Files of the active workspace or worktree.", positions("files-position", layout.file_explorer(), WorkspaceLayout::set_file_explorer)),
                    side("bell", "Waiting agents", "Agents in all workspaces that wait for your input.", positions("waiting-position", layout.waiting_agents(), WorkspaceLayout::set_waiting_agents)),
                ],
            ),
            group("Share or reset", None, share),
        ]
    }
}
