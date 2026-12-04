use super::{
    settings_kit::{group, seg, segs, setting, setting_with_icon},
    sidebar_resize::SidebarEdge,
    widgets::{outlined, Tooltip},
    AppMode, Superior,
};
use crate::{
    icons::{icon, provider_icon},
    state::Target,
    terminal::Activity,
    theme,
    workspace_layout::{PanelPosition, WorkspaceLayout},
};
use gpui::{
    div, prelude::*, px, AnyElement, ClipboardItem, Context, DragMoveEvent, FontWeight, Window,
};

impl Superior {
    pub(super) fn workspace_panels(&self) -> &[AppMode] {
        self.state
            .active()
            .map_or(&AppMode::ALL, |ws| ws.layout.panels())
    }

    pub(super) fn available_mode(&self, mode: AppMode) -> AppMode {
        if self.workspace_panels().contains(&mode)
            && (mode != AppMode::Dashboard || self.active_forge().is_some())
        {
            mode
        } else {
            AppMode::Agents
        }
    }

    pub(super) fn render_workspace_panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let sidebar_width = if self.mode != AppMode::Agents {
            0.0
        } else if self.state.sidebar_collapsed {
            52.0
        } else {
            self.state.sidebar_width
        };
        let position = self
            .state
            .active()
            .map_or(PanelPosition::Disabled, |ws| ws.layout.waiting_agents());
        let width =
            (f32::from(window.viewport_size().width) - sidebar_width - 300.0).clamp(128.0, 224.0);
        let (left, right) = match position {
            PanelPosition::Disabled => (None, None),
            PanelPosition::Left => (Some(self.render_waiting_agents(position, width, cx)), None),
            PanelPosition::Right => (None, Some(self.render_waiting_agents(position, width, cx))),
        };
        let content = match self.mode {
            AppMode::Agents => div()
                .id("agents-body")
                .flex()
                .flex_1()
                .min_w_0()
                .on_drag_move(cx.listener(|this, e: &DragMoveEvent<SidebarEdge>, _, cx| {
                    this.on_sidebar_drag(e, cx)
                }))
                .on_drop(cx.listener(|this, _: &SidebarEdge, _, _| this.save()))
                .child(self.render_sidebar(cx))
                .child(self.render_main(window, cx))
                .into_any_element(),
            AppMode::Git => self.render_git_view(window, cx),
            AppMode::Dashboard => self.render_dashboard(window, cx),
        };
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .children(left)
            .child(div().flex().flex_1().min_w_0().min_h_0().child(content))
            .children(right)
            .into_any_element()
    }

    fn render_waiting_agents(
        &self,
        position: PanelPosition,
        width: f32,
        cx: &Context<Self>,
    ) -> AnyElement {
        let mut rows = Vec::new();
        for ws in self
            .state
            .visible_ids()
            .iter()
            .filter_map(|id| self.state.workspace(id))
        {
            let targets = std::iter::once((None, ws.name.clone())).chain(
                ws.worktrees
                    .iter()
                    .map(|wt| (Some(wt.id.clone()), format!("{} · {}", ws.name, wt.branch))),
            );
            for (worktree, location) in targets {
                let target = Target {
                    workspace: ws.id.clone(),
                    worktree,
                };
                let Some(panes) = self.panes.get(&target) else {
                    continue;
                };
                for session in &panes.sessions {
                    let Some(provider) = session.provider else {
                        continue;
                    };
                    if session.offline || session.activity(cx) != Activity::Waiting {
                        continue;
                    }
                    let (title, detail) = session.titles(&session.term.read(cx).title);
                    let id = session.id;
                    let destination = target.clone();
                    rows.push(
                        div()
                            .id(("waiting-agent", id))
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap_2()
                            .rounded_md()
                            .px_2()
                            .py_2()
                            .cursor_pointer()
                            .hover(|style| style.bg(theme::hover()))
                            .tooltip(Tooltip::text(format!(
                                "{}\n{}",
                                detail.unwrap_or_else(|| title.clone()),
                                location
                            )))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(session) =
                                    this.panes.get_mut(&destination).and_then(|panes| {
                                        panes.sessions.iter_mut().find(|session| session.id == id)
                                    })
                                {
                                    // Approval and choice prompts are shown by the terminal.
                                    session.show_chat = false;
                                    this.focus_pane(&destination, id, window, cx);
                                }
                            }))
                            .child(provider_icon(provider, 14.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().truncate().child(title))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_xs()
                                            .text_color(theme::fg_muted())
                                            .child(location.clone()),
                                    ),
                            ),
                    );
                }
            }
        }

        div()
            .flex()
            .flex_col()
            .flex_none()
            .min_h_0()
            .w(px(width))
            .bg(theme::panel())
            .border_color(theme::edge())
            .when(position == PanelPosition::Left, |el| el.border_r_1())
            .when(position == PanelPosition::Right, |el| el.border_l_1())
            .child(
                div()
                    .flex_none()
                    .px_3()
                    .py_2()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Waiting agents"),
            )
            .child(
                div()
                    .id("waiting-agents-list")
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_1()
                    .when(rows.is_empty(), |el| {
                        el.child(
                            div()
                                .px_2()
                                .py_2()
                                .text_xs()
                                .text_color(theme::fg_muted())
                                .child("No agents need input."),
                        )
                    })
                    .children(rows),
            )
            .into_any_element()
    }

    fn edit_workspace_layout(
        &mut self,
        edit: impl FnOnce(&mut WorkspaceLayout),
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.state.active_workspace.clone() else {
            return;
        };
        let Some(workspace) = self.state.workspace_mut(&id) else {
            return;
        };
        let git_enabled = workspace.layout.is_enabled(AppMode::Git);
        let dashboard_enabled = workspace.layout.is_enabled(AppMode::Dashboard);
        edit(&mut workspace.layout);
        let enable_git = !git_enabled && workspace.layout.is_enabled(AppMode::Git);
        let enable_dashboard = workspace.layout.is_enabled(AppMode::Dashboard);
        self.mode = self.available_mode(self.mode);
        if enable_git {
            self.refresh_active_git(cx);
        }
        if enable_dashboard && !dashboard_enabled {
            self.resolve_forge_projects(cx);
        } else if dashboard_enabled && !enable_dashboard {
            self.forge_projects.remove(&id);
        }
        self.layout_feedback = None;
        self.save();
        cx.notify();
    }

    pub(super) fn render_workspace_layout_settings(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let Some(workspace) = self.state.active() else {
            return vec![div()
                .text_color(theme::fg_muted())
                .child("Open a workspace to change its layout.")
                .into_any_element()];
        };
        let layout = &workspace.layout;
        let order = layout.panels();
        let disabled = AppMode::ALL
            .into_iter()
            .filter(|panel| !layout.is_enabled(*panel));
        let panels = order
            .iter()
            .copied()
            .chain(disabled)
            .map(|panel| {
                let index = order.iter().position(|p| *p == panel);
                let enabled = index.is_some();
                let arrows = [(-1, "↑", "Move earlier"), (1, "↓", "Move later")]
                    .into_iter()
                    .filter_map(|(direction, arrow, label)| {
                        let next = index?.checked_add_signed(direction)?;
                        (next < order.len()).then(|| {
                            let id = if direction < 0 {
                                "move-panel-earlier"
                            } else {
                                "move-panel-later"
                            };
                            outlined((id, panel as usize), arrow)
                                .tooltip(Tooltip::text(format!("{label} · {}", panel.label())))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.edit_workspace_layout(
                                        |layout| layout.move_panel(panel, direction),
                                        cx,
                                    );
                                }))
                        })
                    });
                let switch = (panel != AppMode::Agents).then(|| {
                    outlined(
                        ("panel-enabled", panel as usize),
                        if enabled { "Disable" } else { "Enable" },
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit_workspace_layout(
                            |layout| layout.set_enabled(panel, !enabled),
                            cx,
                        );
                    }))
                });
                let glyph = match panel {
                    AppMode::Agents => "terminal",
                    AppMode::Git => "branch",
                    AppMode::Dashboard => "dashboard",
                };
                setting_with_icon(
                    panel.label(),
                    if enabled { "Enabled" } else { "Disabled" },
                    icon(
                        glyph,
                        16.0,
                        if enabled {
                            theme::fg()
                        } else {
                            theme::fg_muted()
                        },
                    ),
                    div().flex().gap_1().children(arrows).children(switch),
                )
            })
            .collect();

        let positions = segs(PanelPosition::ALL.into_iter().map(|position| {
            seg(
                position.label(),
                position.label(),
                layout.waiting_agents() == position,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.edit_workspace_layout(|layout| layout.set_waiting_agents(position), cx);
            }))
        }));
        let exchange = div()
            .flex()
            .gap_1()
            .child(
                outlined("copy-workspace-layout", "Copy JSON").on_click(cx.listener(
                    |this, _, _, cx| {
                        this.layout_feedback = this.state.active().map(|ws| {
                            let json = ws
                                .layout
                                .export()
                                .map_err(|_| "Could not copy the layout.")?;
                            cx.write_to_clipboard(ClipboardItem::new_string(json));
                            Ok("Layout copied.")
                        });
                        cx.notify();
                    },
                )),
            )
            .child(
                outlined("paste-workspace-layout", "Paste JSON").on_click(cx.listener(
                    |this, _, _, cx| {
                        let result = cx
                            .read_from_clipboard()
                            .and_then(|item| item.text())
                            .ok_or("Copy a workspace layout JSON first.")
                            .and_then(|text| WorkspaceLayout::import(&text));
                        this.layout_feedback = Some(match result {
                            Ok(layout) => {
                                this.edit_workspace_layout(|current| *current = layout, cx);
                                Ok("Layout applied.")
                            }
                            Err(error) => Err(error),
                        });
                        cx.notify();
                    },
                )),
            );

        let mut groups = vec![
            group(
                &workspace.name,
                Some("Order of panels in this workspace’s top bar."),
                panels,
            ),
            group(
                "Side panel",
                None,
                vec![setting_with_icon(
                    "Waiting agents",
                    "Shows agents that need input in this profile.",
                    icon("bell", 16.0, theme::fg_dim()),
                    positions,
                )],
            ),
            group(
                "Share or reset",
                None,
                vec![
                    setting(
                        "Layout JSON",
                        "Paste a layout to replace the current workspace layout.",
                        exchange,
                    ),
                    setting(
                        "Default layout",
                        "",
                        outlined("reset-workspace-layout", "Reset").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.edit_workspace_layout(
                                    |layout| *layout = WorkspaceLayout::default(),
                                    cx,
                                );
                            },
                        )),
                    ),
                ],
            ),
        ];
        if let Some(feedback) = self.layout_feedback {
            let (color, message) = match feedback {
                Ok(message) => (theme::fg_dim(), message),
                Err(message) => (theme::danger(), message),
            };
            groups.push(
                div()
                    .px_1()
                    .text_sm()
                    .text_color(color)
                    .child(message)
                    .into_any_element(),
            );
        }
        groups
    }
}
