//! Right-click menu of sidebar rows (and the ⋯ button): actions for a
//! workspace or one of its worktrees, shown where the mouse is.

use super::text_field::TextField;
use super::Superior;
use crate::state::Target;
use crate::theme;
use gpui::{
    anchored, deferred, div, prelude::*, px, AnyElement, ClipboardItem, Context, Edges, FocusHandle,
    FontWeight, KeyDownEvent, MouseButton, Pixels, Point, Window,
};

pub struct SidebarMenu {
    pub target: Target,
    pub position: Point<Pixels>,
}

#[derive(Clone, Copy)]
enum Action {
    NewTerminal,
    NewWorktree,
    Reveal,
    CopyPath,
    SetImage,
    RemoveImage,
    RemoveWorktree,
    RemoveWorkspace,
    Rename,
    Layout,
}

/// Inline edit of a workspace name in the sidebar.
pub struct WorkspaceRename {
    pub id: String,
    pub field: TextField,
    pub focus: FocusHandle,
}

impl Superior {
    pub(super) fn open_sidebar_menu(
        &mut self,
        target: Target,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.sidebar_menu = Some(SidebarMenu { target, position });
        cx.notify();
    }

    fn run_menu_action(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.sidebar_menu.take() else { return };
        let target = menu.target;
        let path = self.state.target_path(&target);
        match action {
            Action::NewTerminal => {
                self.select_target(&target, window, cx);
                self.open_launcher(window, cx);
            }
            Action::NewWorktree => self.open_worktree_dialog(&target.workspace, window, cx),
            Action::Reveal => {
                if let Some(path) = path {
                    super::reveal::path_in_file_manager(&path, window, cx);
                }
            }
            Action::CopyPath => {
                if let Some(path) = path {
                    cx.write_to_clipboard(ClipboardItem::new_string(path.display().to_string()));
                }
            }
            Action::SetImage => self.pick_workspace_image(&target.workspace, cx),
            Action::RemoveImage => self.clear_workspace_image(&target.workspace, cx),
            Action::RemoveWorktree => self.remove_worktree(&target, false, window, cx),
            Action::RemoveWorkspace => self.remove_workspace(&target.workspace, window, cx),
            Action::Rename => self.start_workspace_rename(&target.workspace, window, cx),
            Action::Layout => {
                if self.state.active_workspace.as_deref() != Some(&target.workspace) {
                    self.select_target(&target, window, cx);
                }
                self.show_settings(super::settings::SettingsSection::Layout, window, cx);
                self.layout_workspace_id = Some(target.workspace);
            }
        }
        cx.notify();
    }

    pub(super) fn start_workspace_rename(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.state.workspace(id).map(|w| w.name.clone()) else { return };
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.sidebar_menu = None;
        self.workspace_rename = Some(WorkspaceRename { id: id.to_string(), field: TextField { text: name, ..TextField::default() }, focus });
        cx.notify();
    }

    fn commit_workspace_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rename) = self.workspace_rename.take() else { return };
        if self.state.rename_workspace(&rename.id, &rename.field.text) {
            self.save();
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    fn workspace_rename_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        match k.key.as_str() {
            "escape" => {
                self.workspace_rename = None;
                self.focus_active(window, cx);
            }
            "enter" => self.commit_workspace_rename(window, cx),
            _ => {
                let Some(rename) = self.workspace_rename.as_mut() else { return };
                if !rename.field.key(k, cx) {
                    return;
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// The workspace name in the sidebar, or the field that edits it.
    pub(super) fn render_workspace_name(&mut self, id: &str, name: &str, active: bool, cx: &mut Context<Self>) -> AnyElement {
        let Some(rename) = self.workspace_rename.as_ref().filter(|r| r.id == id) else {
            return div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                .child(name.to_string())
                .into_any_element();
        };
        div()
            .id("workspace-rename")
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .h(px(22.0))
            .px_1()
            .rounded_sm()
            .border_1()
            .border_color(theme::accent())
            .bg(theme::panel())
            .track_focus(&rename.focus)
            .on_key_down(cx.listener(Self::workspace_rename_key))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(|this, _, window, cx| this.commit_workspace_rename(window, cx)))
            .child(div().min_w_0().truncate().child(rename.field.text.clone()))
            .child(div().flex_none().w(px(1.5)).h(px(14.0)).bg(theme::accent()))
            .into_any_element()
    }

    pub(super) fn render_sidebar_menu(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let menu = self.sidebar_menu.as_ref()?;
        let ws = self.state.workspace(&menu.target.workspace)?;
        let worktree = menu.target.worktree.is_some();
        // Keys act on the selected workspace; the hint shows them here too.
        let hint = |id: &str| self.key_hint(id);
        let rename = Some(hint("rename-workspace")).filter(|h| !h.is_empty()).unwrap_or_else(|| "Double-click".into());
        let mut items: Vec<(&'static str, String, Action, bool)> = vec![
            ("New terminal here…", hint("new-terminal"), Action::NewTerminal, false),
            (super::reveal::LABEL, hint("reveal-workspace"), Action::Reveal, false),
            ("Copy path", hint("copy-workspace-path"), Action::CopyPath, false),
        ];
        if worktree {
            items.push(("Remove worktree", hint("remove-worktree"), Action::RemoveWorktree, true));
        } else {
            items.insert(1, ("New worktree…", hint("new-worktree"), Action::NewWorktree, false));
            items.insert(2, ("Rename…", rename, Action::Rename, false));
            items.push(("Layout…", hint("workspace-layout"), Action::Layout, false));
            items.push(("Set image…", "".into(), Action::SetImage, false));
            if ws.image.is_some() {
                items.push(("Remove image", "".into(), Action::RemoveImage, false));
            }
            items.push(("Remove from profile", "".into(), Action::RemoveWorkspace, true));
        }
        let rows = items.into_iter().enumerate().map(|(ix, (label, hint, action, danger))| {
            div()
                .flex_none()
                .when(danger, |el| el.mt_1().pt_1().border_t_1().border_color(theme::edge()))
                .child(
                    div()
                        .id(("sidebar-menu", ix))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_x_3()
                        .gap_y_1()
                        .px_2p5()
                        .py_1()
                        .rounded_md()
                        .cursor_pointer()
                        .text_color(if danger { theme::danger() } else { theme::fg() })
                        .hover(|s| s.bg(if danger { theme::danger_bg() } else { theme::hover() }))
                        .on_click(cx.listener(move |this, _, window, cx| this.run_menu_action(action, window, cx)))
                        .child(div().min_w_0().max_w_full().child(label))
                        .when(!hint.is_empty(), |row| {
                            row.child(
                                div()
                                    .ml_auto()
                                    .min_w_0()
                                    .max_w_full()
                                    .text_right()
                                    .text_xs()
                                    .text_color(theme::fg_muted())
                                    .child(hint),
                            )
                        }),
                )
        });
        let viewport = window.viewport_size();
        let margin = px(8.0);
        let panel = div()
            .id("sidebar-menu-panel")
            .w(px(280.0).min((viewport.width - margin * 2.0).max(px(0.0))))
            .max_h((viewport.height - margin * 2.0).max(px(0.0)))
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .p_1()
            .rounded_lg()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::edge())
            .shadow_lg()
            .text_sm()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().flex_none().px_2p5().pt_1().pb_1p5().text_xs().text_color(theme::fg_muted()).truncate().child(match &menu.target.worktree {
                None => ws.name.clone(),
                Some(id) => ws.worktrees.iter().find(|w| &w.id == id).map(|w| w.branch.clone()).unwrap_or_default(),
            }))
            .children(rows);
        Some(
            deferred(
                div()
                    .id("sidebar-menu-backdrop")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.sidebar_menu = None;
                        cx.notify();
                    }))
                    .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| {
                        this.sidebar_menu = None;
                        cx.notify();
                    }))
                    .child(
                        anchored()
                            .position(menu.position)
                            .snap_to_window_with_margin(Edges::all(margin))
                            .child(panel),
                    ),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}
