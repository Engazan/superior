//! Settings → Layout: a live preview of the window, the panels of
//! the top bar (drag to sort, switch on or off), the sidebar modules, and
//! sharing or resetting the layout.

use super::panes_view::DragPreview;
use super::settings_kit::{block, group, seg, segs, setting};
use super::widgets::{outlined, toggle};
use super::workspace_panels::LayoutChange;
use super::{AppMode, Superior};
use crate::icons::icon;
use crate::state::Workspace;
use crate::theme;
use crate::workspace_layout::{PanelPosition, SideModule, WorkspaceLayout};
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
        AppMode::Projects => "project",
    }
}

fn hint(panel: AppMode) -> &'static str {
    match panel {
        AppMode::Agents => "Terminals and agent chats of the workspace and its worktrees.",
        AppMode::Git => "History, changes and branches.",
        AppMode::Dashboard => "Issues and merge requests. Needs a forge in Integrations.",
        AppMode::Files => "Browse and edit the files of the project.",
        AppMode::Projects => "Your issue plans with progress. Needs a forge in Integrations.",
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

/// A module of the right sidebar in the preview.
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
        .overflow_hidden()
        .child(icon(name, 14.0, theme::accent()))
        .child(div().max_w_full().truncate().child(label))
        .into_any_element()
}

/// A miniature of the window with this layout.
fn preview(layout: &WorkspaceLayout) -> AnyElement {
    let tabs = layout.panels().iter().map(|panel| {
        let active = *panel == AppMode::Agents;
        let color = if active { theme::accent() } else { theme::fg_muted() };
        div()
            .flex()
            .items_center()
            .gap_1()
            .px_1p5()
            .py(px(2.0))
            .rounded_md()
            .text_xs()
            .text_color(color)
            .when(active, |el| el.bg(theme::accent_bg()).font_weight(FontWeight::SEMIBOLD))
            .child(icon(glyph(*panel), 11.0, color))
            .child(panel.label())
    });
    let left_modules = layout.left_modules().iter().map(|module| {
        div().flex().items_center().gap_1().px_1().py_1().rounded_sm()
            .bg(theme::accent_bg()).text_xs().text_color(theme::accent())
            .child(icon(module.icon(), 10.0, theme::accent()))
            .child(div().min_w_0().truncate().child(module.label()))
    });
    let right_modules = layout.right_modules();
    let sidebar = div()
        .flex()
        .flex_col()
        .flex_none()
        .gap_1()
        .w(px(90.0))
        .p_1()
        .rounded_md()
        .bg(theme::panel())
        .child(div().flex_1().rounded_sm().bg(theme::hover()))
        .children(left_modules)
        .child(div().px_1().text_xs().text_color(theme::fg_muted()).child("Settings"));
    let main = div()
        .flex()
        .flex_1()
        .min_w_0()
        .m_1()
        .gap_1()
        .child(sidebar)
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
                .child(main)
                .when(!right_modules.is_empty(), |el| {
                    el.child(div().flex().flex_col().flex_none().gap_1().w(px(96.0)).p_1().children(
                        right_modules.iter().map(|module| preview_side(module.icon(), module.label())),
                    ))
                }),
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
                    this.edit_layout(|layout| layout.set_enabled(panel, !enabled), cx);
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
                    this.edit_layout(|layout| layout.move_panel_to(from, panel), cx);
                }
            }))
            .into_any_element()
    }

    fn render_module_row(&self, layout: &WorkspaceLayout, module: SideModule, cx: &Context<Self>) -> AnyElement {
        let current = layout.module_position(module);
        let positions = segs(PanelPosition::ALL.into_iter().map(|position| {
            seg(("module-position", module as usize * 8 + position as usize), position.label(), current == position)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_layout(|layout| layout.set_module_position(module, position), cx);
                }))
        }));
        div()
            .flex()
            .items_center()
            .gap_3()
            .px_4()
            .py_2p5()
            .child(icon_box(module.icon(), current != PanelPosition::Disabled))
            .child(div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(div().font_weight(FontWeight::MEDIUM).child(module.label()))
                .child(div().text_xs().text_color(theme::fg_muted()).child(module.hint())))
            .child(positions)
            .into_any_element()
    }

    fn layout_workspace(&self) -> Option<&Workspace> {
        self.layout_workspace_id
            .as_deref()
            .and_then(|id| self.state.workspace(id))
    }

    fn layout_being_edited(&self) -> &WorkspaceLayout {
        self.layout_workspace()
            .map_or(&self.state.global_layout, |workspace| {
                self.state.layout_for(workspace)
            })
    }

    fn edit_layout(
        &mut self,
        edit: impl FnOnce(&mut WorkspaceLayout),
        cx: &mut Context<Self>,
    ) -> bool {
        let current = self.layout_being_edited();
        let mut layout = current.clone();
        edit(&mut layout);
        if layout == *current {
            return false;
        }
        let change = match self.layout_workspace() {
            Some(workspace) => LayoutChange::Workspace(workspace.id.clone(), Some(layout)),
            None => LayoutChange::Global(layout),
        };
        self.apply_layout(change, cx)
    }

    pub(super) fn render_layout_settings(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let workspace = self.layout_workspace();
        let layout = self.layout_being_edited();
        let target = workspace.or_else(|| self.state.active());
        let scopes = std::iter::once(("Global layout", None))
            .chain(target.map(|ws| ("Workspace override", Some(ws.id.clone()))));
        let scope = segs(scopes.map(|(label, id)| {
            seg(
                label,
                label,
                workspace.map(|ws| ws.id.as_str()) == id.as_deref(),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.layout_workspace_id = id.clone();
                this.layout_feedback = None;
                cx.notify();
            }))
        }));
        let scope_note = match workspace {
            Some(workspace) if workspace.layout_override.is_some() => {
                format!("{} uses its own layout.", workspace.name)
            }
            Some(workspace) => format!(
                "{} inherits the global layout. Editing here creates a workspace override.", workspace.name
            ),
            None => match target.filter(|workspace| workspace.layout_override.is_some()) {
                Some(workspace) => format!(
                    "Applies to workspaces that inherit the global layout. {} uses a workspace override.",
                    workspace.name
                ),
                None => "Applies to workspaces that inherit the global layout, including new workspaces.".into(),
            },
        };
        let use_global = workspace
            .filter(|workspace| workspace.layout_override.is_some())
            .map(|workspace| {
                let id = workspace.id.clone();
                outlined("inherit-global-layout", "Use global layout").on_click(cx.listener(
                    move |this, _, _, cx| {
                        if this.apply_layout(LayoutChange::Workspace(id.clone(), None), cx) {
                            this.layout_feedback =
                                Some(Ok("This workspace now uses the global layout."));
                        }
                    },
                ))
            });
        let order = layout.panels();
        let mut panels: Vec<AnyElement> = order
            .iter()
            .enumerate()
            .map(|(ix, panel)| self.render_panel_row(*panel, Some(ix + 1), cx))
            .collect();
        panels.extend(
            AppMode::ALL
                .into_iter()
                .filter(|p| !layout.is_enabled(*p))
                .map(|p| self.render_panel_row(p, None, cx)),
        );

        let modules: Vec<AnyElement> = SideModule::ALL
            .into_iter()
            .map(|module| self.render_module_row(layout, module, cx))
            .collect();

        let copy =
            outlined("copy-workspace-layout", "Copy").on_click(cx.listener(|this, _, _, cx| {
                this.layout_feedback = Some(
                    this.layout_being_edited()
                        .export()
                        .map_err(|_| "Could not copy the layout.")
                        .map(|json| {
                            cx.write_to_clipboard(ClipboardItem::new_string(json));
                            "Layout copied as JSON."
                        }),
                );
                cx.notify();
            }));
        let paste =
            outlined("paste-workspace-layout", "Paste").on_click(cx.listener(|this, _, _, cx| {
                let result = cx
                    .read_from_clipboard()
                    .and_then(|item| item.text())
                    .ok_or("Copy a layout JSON first.")
                    .and_then(|text| WorkspaceLayout::import(&text));
                match result {
                    Ok(layout) => {
                        if this.edit_layout(|current| *current = layout, cx) {
                            this.layout_feedback = Some(Ok("Layout applied."));
                        }
                    }
                    Err(error) => this.layout_feedback = Some(Err(error)),
                }
                cx.notify();
            }));
        let is_default = *layout == WorkspaceLayout::default();
        let reset = outlined("reset-workspace-layout", "Reset")
            .when(is_default, |el| el.opacity(0.5))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !is_default
                    && this.edit_layout(|layout| *layout = WorkspaceLayout::default(), cx)
                {
                    this.layout_feedback = Some(Ok("Default layout restored."));
                }
            }));

        let mut share = vec![
            setting(
                "Layout as JSON",
                "Copy it to share; paste one to replace this layout.",
                div().flex().gap_1().child(copy).child(paste),
            ),
            setting(
                "Built-in layout",
                "All four panels, no sidebar modules.",
                reset,
            ),
        ];
        if let Some(feedback) = self.layout_feedback {
            let (color, mark, message) = match feedback {
                Ok(message) => (theme::status(), "✓", message),
                Err(message) => (theme::danger(), "!", message),
            };
            share.push(block(
                div()
                    .flex()
                    .gap_2()
                    .text_sm()
                    .text_color(color)
                    .child(mark)
                    .child(message),
            ));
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
                        .gap_2()
                        .child(scope)
                        .children(use_global),
                )
                .child(div().px_1().text_xs().text_color(theme::fg_muted()).child(scope_note))
                .child(preview(layout))
                .into_any_element(),
            group("Top bar panels", Some("Drag a panel to change its place in the top bar."), panels),
            group(
                "Sidebar modules",
                Some("Left joins the workspace sidebar. Right opens a sidebar that the top bar button can hide."),
                modules,
            ),
            group("Share or reset", None, share),
        ]
    }
}
