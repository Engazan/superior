use super::{
    side_modules::{ModuleEdge, RightSidebarEdge},
    sidebar_resize::SidebarEdge,
    AppMode, Superior,
};
use crate::workspace_layout::WorkspaceLayout;
use gpui::{div, prelude::*, AnyElement, Context, DragMoveEvent, Window};

pub(super) enum LayoutChange {
    Global(WorkspaceLayout),
    Workspace(String, Option<WorkspaceLayout>),
}

impl Superior {
    pub(super) fn workspace_panels(&self) -> &[AppMode] {
        self.state.active_layout().panels()
    }

    pub(super) fn available_mode(&self, mode: AppMode) -> AppMode {
        if self.workspace_panels().contains(&mode)
            && (!mode.uses_forge() || self.active_forge().is_some())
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
        if self.mode != AppMode::Files
            && self
                .file_explorer
                .as_ref()
                .is_some_and(|tree| !tree.is_busy())
        {
            self.file_explorer = None;
        }
        let content = match self.mode {
            AppMode::Agents => div()
                .flex()
                .flex_1()
                .min_w_0()
                .child(self.render_sidebar(cx))
                .child(self.render_main(window, cx))
                .into_any_element(),
            AppMode::Git => self.render_git_view(window, cx),
            AppMode::Dashboard => self.render_dashboard(window, cx),
            AppMode::Files => self.render_files_view(cx),
            AppMode::Projects => self.render_projects(window, cx),
        };
        // The workspace sidebar holds the left modules in the Agents mode.
        let left = if self.mode == AppMode::Agents {
            None
        } else {
            self.render_left_module_column(cx)
        };
        div()
            .id("workspace-body")
            .flex()
            .flex_1()
            .min_h_0()
            .on_drag_move(cx.listener(|this, e: &DragMoveEvent<SidebarEdge>, _, cx| {
                this.on_sidebar_drag(e, cx)
            }))
            .on_drag_move(
                cx.listener(|this, e: &DragMoveEvent<RightSidebarEdge>, _, cx| {
                    this.on_right_sidebar_drag(e, cx)
                }),
            )
            .on_drag_move(
                cx.listener(|this, e: &DragMoveEvent<ModuleEdge>, _, cx| {
                    this.on_module_drag(e, cx)
                }),
            )
            .on_drop(cx.listener(|this, _: &SidebarEdge, _, _| this.save()))
            .on_drop(cx.listener(|this, _: &RightSidebarEdge, _, _| this.save()))
            .on_drop(cx.listener(|this, _: &ModuleEdge, _, _| {
                this.module_resize = None;
                this.save();
            }))
            .children(left)
            .child(div().flex().flex_1().min_w_0().min_h_0().child(content))
            .children(self.render_right_sidebar(cx))
            .into_any_element()
    }

    pub(super) fn apply_layout(&mut self, change: LayoutChange, cx: &mut Context<Self>) -> bool {
        let layout = match &change {
            LayoutChange::Global(layout) | LayoutChange::Workspace(_, Some(layout)) => layout,
            LayoutChange::Workspace(_, None) => &self.state.global_layout,
        };
        let affected = self
            .state
            .workspaces
            .iter()
            .filter(|workspace| match &change {
                LayoutChange::Global(_) => workspace.layout_override.is_none(),
                LayoutChange::Workspace(id, _) => workspace.id == *id,
            });
        let git_was_enabled = self.workspace_panels().contains(&AppMode::Git);
        let mut resolve_forge = false;
        let mut disabled_roots = Vec::new();
        let dashboard_enabled = layout.uses_forge();
        let mut clear_forge = Vec::new();
        for workspace in affected {
            let previous = self.state.layout_for(workspace);
            if previous.is_enabled(AppMode::Files) && !layout.is_enabled(AppMode::Files) {
                disabled_roots.push(workspace.path.clone());
                disabled_roots.extend(workspace.worktrees.iter().map(|tree| tree.path.clone()));
            }
            if dashboard_enabled {
                resolve_forge |= !previous.uses_forge();
            } else {
                clear_forge.push(workspace.id.clone());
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
            cx.notify();
            return false;
        }

        if close_explorer {
            self.file_explorer = None;
        }
        for root in disabled_roots {
            self.file_editor.close_checkout(&root);
        }
        for id in clear_forge {
            self.forge_projects.remove(&id);
        }
        match change {
            LayoutChange::Global(layout) => self.state.global_layout = layout,
            LayoutChange::Workspace(id, layout) => {
                if let Some(workspace) = self.state.workspace_mut(&id) {
                    workspace.layout_override = layout;
                }
            }
        }
        self.mode = self.available_mode(self.mode);
        if !git_was_enabled && self.workspace_panels().contains(&AppMode::Git) {
            self.refresh_active_git(cx);
        }
        if resolve_forge {
            self.resolve_forge_projects(cx);
        }
        self.layout_feedback = None;
        self.save();
        cx.notify();
        true
    }
}
