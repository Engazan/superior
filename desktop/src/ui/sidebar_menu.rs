//! Right-click menu of sidebar rows (and the ⋯ button): actions for a
//! workspace or one of its worktrees, shown where the mouse is.

use super::Superior;
use crate::state::Target;
use crate::theme;
use gpui::{deferred, div, prelude::*, px, AnyElement, ClipboardItem, Context, MouseButton, Pixels, Point, Window};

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
}

impl Superior {
    pub(super) fn open_sidebar_menu(&mut self, target: Target, mut position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        // Keep the menu inside the window.
        let size = window.viewport_size();
        position.x = position.x.min(size.width - px(220.0));
        position.y = position.y.min(size.height - px(280.0));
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
                    cx.reveal_path(&path);
                }
            }
            Action::CopyPath => {
                if let Some(path) = path {
                    cx.write_to_clipboard(ClipboardItem::new_string(path.display().to_string()));
                }
            }
            Action::SetImage => self.pick_workspace_image(&target.workspace, cx),
            Action::RemoveImage => self.clear_workspace_image(&target.workspace, cx),
            Action::RemoveWorktree => self.remove_worktree(&target, cx),
            Action::RemoveWorkspace => self.remove_workspace(&target.workspace, window, cx),
        }
        cx.notify();
    }

    pub(super) fn render_sidebar_menu(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.sidebar_menu.as_ref()?;
        let ws = self.state.workspace(&menu.target.workspace)?;
        let worktree = menu.target.worktree.is_some();
        let mut items: Vec<(&'static str, &'static str, Action, bool)> = vec![
            ("New terminal here…", "⌘T", Action::NewTerminal, false),
            ("Reveal in Finder", "", Action::Reveal, false),
            ("Copy path", "", Action::CopyPath, false),
        ];
        if worktree {
            items.push(("Remove worktree", "", Action::RemoveWorktree, true));
        } else {
            items.insert(1, ("New worktree…", "", Action::NewWorktree, false));
            items.push(("Set image…", "", Action::SetImage, false));
            if ws.image.is_some() {
                items.push(("Remove image", "", Action::RemoveImage, false));
            }
            items.push(("Remove from profile", "", Action::RemoveWorkspace, true));
        }
        let rows = items.into_iter().enumerate().map(|(ix, (label, hint, action, danger))| {
            let separator = danger;
            div()
                .when(separator, |el| el.mt_1().pt_1().border_t_1().border_color(theme::edge()))
                .child(
                    div()
                        .id(("sidebar-menu", ix))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .px_2p5()
                        .py_1()
                        .rounded_md()
                        .cursor_pointer()
                        .text_color(if danger { theme::danger() } else { theme::fg() })
                        .hover(|s| s.bg(if danger { theme::danger_bg() } else { theme::hover() }))
                        .on_click(cx.listener(move |this, _, window, cx| this.run_menu_action(action, window, cx)))
                        .child(label)
                        .child(div().text_xs().text_color(theme::fg_muted()).child(hint)),
                )
        });
        let panel = div()
            .absolute()
            .left(menu.position.x)
            .top(menu.position.y)
            .w(px(210.0))
            .flex()
            .flex_col()
            .p_1()
            .rounded_lg()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::edge())
            .shadow_lg()
            .text_sm()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().px_2p5().pt_1().pb_1p5().text_xs().text_color(theme::fg_muted()).truncate().child(match &menu.target.worktree {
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
                    .child(panel),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}
