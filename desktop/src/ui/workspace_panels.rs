use super::{sidebar_resize::SidebarEdge, widgets::Tooltip, AppMode, Superior};
use crate::{
    agents::Provider,
    icons::{icon, provider_icon},
    state::Target,
    terminal::Activity,
    theme,
    workspace_layout::{PanelPosition, WorkspaceLayout},
};
use gpui::{div, prelude::*, px, AnyElement, Context, DragMoveEvent, FontWeight, Window};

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
        if self.mode == AppMode::Files {
            return self.render_files_view(cx);
        }
        let sidebar_width = if self.mode != AppMode::Agents {
            0.0
        } else if self.state.sidebar_collapsed {
            52.0
        } else {
            self.state.sidebar_width
        };
        if self
            .file_explorer
            .as_ref()
            .is_some_and(|tree| !tree.is_busy())
        {
            self.file_explorer = None;
        }
        let waiting = self
            .state
            .active()
            .map_or(PanelPosition::Disabled, |ws| ws.layout.waiting_agents());
        let width =
            (f32::from(window.viewport_size().width) - sidebar_width - 280.0).clamp(128.0, 224.0);
        let separate_panel = match (self.mode, waiting) {
            (AppMode::Agents, PanelPosition::Left) | (_, PanelPosition::Disabled) => false,
            _ => true,
        };
        let mut panel = separate_panel.then(|| {
            div()
                .flex()
                .flex_col()
                .flex_none()
                .min_h_0()
                .w(px(width))
                .bg(theme::panel())
                .border_color(theme::edge())
                .when(waiting == PanelPosition::Left, |el| el.border_r_1())
                .when(waiting == PanelPosition::Right, |el| el.border_l_1())
                .child(self.render_waiting_agents(false, cx))
        });
        let left = if waiting == PanelPosition::Left {
            panel.take()
        } else {
            None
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
            AppMode::Files => unreachable!("Files has its own layout"),
        };
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .children(left)
            .child(div().flex().flex_1().min_w_0().min_h_0().child(content))
            .children(panel)
            .into_any_element()
    }

    pub(super) fn render_waiting_sidebar(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let layout = &self.state.active()?.layout;
        if layout.waiting_agents() != PanelPosition::Left {
            return None;
        }
        if !self.state.sidebar_collapsed {
            return Some(self.render_waiting_agents(true, cx));
        }

        let count = self.waiting_sessions(cx).len();
        let color = if count == 0 {
            theme::fg_muted()
        } else {
            theme::warn()
        };
        Some(
            div()
                .id("waiting-agents-rail")
                .flex()
                .flex_none()
                .relative()
                .items_center()
                .justify_center()
                .size(px(32.0))
                .rounded_md()
                .cursor_pointer()
                .hover(|style| style.bg(theme::hover()))
                .tooltip(Tooltip::text(format!(
                    "Waiting agents · {count}. Expand sidebar."
                )))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx)))
                .child(icon("bell", 15.0, color))
                .when(count > 0, |el| {
                    el.child(
                        div()
                            .absolute()
                            .top_0()
                            .right_0()
                            .size(px(6.0))
                            .rounded_full()
                            .bg(color),
                    )
                })
                .into_any_element(),
        )
    }

    fn waiting_sessions<'a>(
        &'a self,
        cx: &gpui::App,
    ) -> Vec<(Target, String, Provider, &'a super::Session)> {
        let mut sessions = Vec::new();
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
                    sessions.push((target.clone(), location.clone(), provider, session));
                }
            }
        }
        sessions
    }

    fn render_waiting_agents(&self, in_sidebar: bool, cx: &Context<Self>) -> AnyElement {
        let sessions = self.waiting_sessions(cx);
        let empty = sessions.is_empty();
        let count = sessions.len();
        let rows = sessions
            .into_iter()
            .map(|(destination, location, provider, session)| {
                let (title, detail) = session.titles(&session.term.read(cx).title);
                let id = session.id;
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
                        if let Some(session) = this.panes.get_mut(&destination).and_then(|panes| {
                            panes.sessions.iter_mut().find(|session| session.id == id)
                        }) {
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
                                    .child(location),
                            ),
                    )
            });

        div()
            .flex()
            .flex_col()
            .min_h_0()
            .when(in_sidebar, |el| el.flex_none())
            .when(!in_sidebar, |el| el.flex_1())
            .border_t_1()
            .border_color(theme::edge())
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1p5()
                    .px_3()
                    .py_2()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(icon("bell", 12.0, theme::fg_muted()))
                    .child("Waiting agents")
                    .when(!empty, |el| {
                        el.child(div().text_color(theme::warn()).child(count.to_string()))
                    }),
            )
            .child(
                div()
                    .id("waiting-agents-list")
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .when(in_sidebar, |el| el.max_h(px(136.0)))
                    .when(!in_sidebar, |el| el.flex_1())
                    .overflow_y_scroll()
                    .px_1()
                    .when(empty, |el| {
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

    pub(super) fn edit_workspace_layout(
        &mut self,
        edit: impl FnOnce(&mut WorkspaceLayout),
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(workspace) = self.state.active() else {
            return false;
        };
        let id = workspace.id.clone();
        let mut layout = workspace.layout.clone();
        edit(&mut layout);
        self.apply_workspace_layout(Some(&id), layout, cx)
    }

    /// Apply to one workspace, or to all workspaces when there is no target.
    pub(super) fn apply_workspace_layout(
        &mut self,
        target: Option<&str>,
        layout: WorkspaceLayout,
        cx: &mut Context<Self>,
    ) -> bool {
        let selected = |id: &str| target.is_none_or(|target| target == id);
        let git_was_enabled = self.workspace_panels().contains(&AppMode::Git);
        let mut resolve_forge = false;
        let mut disabled_roots = Vec::new();
        if !layout.is_enabled(AppMode::Files) {
            for ws in self.state.workspaces.iter().filter(|ws| selected(&ws.id)) {
                if ws.layout.is_enabled(AppMode::Files) {
                    disabled_roots.push(ws.path.clone());
                    disabled_roots.extend(ws.worktrees.iter().map(|tree| tree.path.clone()));
                }
            }
        }

        let close_explorer = self
            .file_explorer
            .as_ref()
            .is_some_and(|tree| disabled_roots.iter().any(|root| root == tree.root()));
        if (close_explorer
            && self
                .file_explorer
                .as_ref()
                .is_some_and(|tree| tree.is_busy()))
            || disabled_roots
                .iter()
                .any(|root| !self.file_editor.can_close_checkout(root, cx))
        {
            self.layout_feedback = Some(Err("Save or discard your file edits and wait for file operations to finish before disabling Files."));
            self.layout_apply_all = false;
            cx.notify();
            return false;
        }

        if close_explorer {
            self.file_explorer = None;
        }
        for root in disabled_roots {
            self.file_editor.close_checkout(&root);
        }
        for ws in self
            .state
            .workspaces
            .iter_mut()
            .filter(|ws| selected(&ws.id))
        {
            if layout.is_enabled(AppMode::Dashboard) {
                resolve_forge |= !ws.layout.is_enabled(AppMode::Dashboard);
            } else {
                self.forge_projects.remove(&ws.id);
            }
            ws.layout = layout.clone();
        }
        self.mode = self.available_mode(self.mode);
        if !git_was_enabled && self.workspace_panels().contains(&AppMode::Git) {
            self.refresh_active_git(cx);
        }
        if resolve_forge {
            self.resolve_forge_projects(cx);
        }
        self.layout_feedback = None;
        self.layout_apply_all = false;
        self.save();
        cx.notify();
        true
    }
}
