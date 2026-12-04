//! Profile switcher at the right end of the top bar: switch, create, delete.

use super::text_field::TextField;
use super::Superior;
use crate::icons::icon;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, FocusHandle, KeyDownEvent, MouseButton, Window};

pub enum ProfileMenu {
    /// The dropdown list.
    List,
    /// The "New profile" dialog.
    Create { name: TextField, error: Option<String>, focus: FocusHandle },
}

fn initial(name: &str) -> String {
    name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()
}

fn avatar(name: &str, size: f32) -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded_full()
        .bg(theme::accent_bg())
        .text_color(theme::accent())
        .text_xs()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .child(initial(name))
}

impl Superior {
    pub(super) fn render_profile_button(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let name = self.state.active_profile().map(|p| p.name.clone()).unwrap_or_default();
        div()
            .id("profile-button")
            .flex()
            .flex_none()
            .items_center()
            .gap_1p5()
            .h(px(26.0))
            .pl_1()
            .pr_2()
            .rounded_md()
            .text_xs()
            .text_color(theme::fg_dim())
            .cursor_pointer()
            .hover(|s| s.bg(theme::hover()).text_color(theme::fg()))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, _, cx| {
                this.profile_menu = match this.profile_menu {
                    Some(ProfileMenu::List) => None,
                    _ => Some(ProfileMenu::List),
                };
                cx.notify();
            }))
            .child(avatar(&name, 20.0))
            .child(div().max_w(px(140.0)).truncate().child(name))
            .child(div().text_color(theme::fg_muted()).child("▾"))
            .into_any_element()
    }

    fn close_profile_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.profile_menu = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    fn switch_profile(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.state.switch_profile(id);
        self.save();
        self.profile_menu = None;
        self.view = super::MainView::Terminals;
        self.refresh_active_git(cx);
        self.focus_active(window, cx);
        cx.notify();
    }

    fn delete_profile(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        // Terminals of workspaces that no profile uses any more are closed.
        let orphans = self.state.delete_profile(id);
        if !orphans.is_empty() {
            self.stop_terminals(|target| orphans.contains(&target.workspace), cx);
        }
        self.save();
        self.refresh_branches();
        self.refresh_active_git(cx);
        self.focus_active(window, cx);
        cx.notify();
    }

    fn open_create_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        window.focus(&focus);
        self.profile_menu = Some(ProfileMenu::Create { name: TextField::default(), error: None, focus });
        cx.notify();
    }

    fn create_profile_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        match k.key.as_str() {
            "escape" => return self.close_profile_menu(window, cx),
            "enter" => {
                let Some(ProfileMenu::Create { name, error, .. }) = self.profile_menu.as_mut() else { return };
                match self.state.create_profile(&name.text) {
                    Ok(()) => {
                        self.save();
                        self.profile_menu = None;
                        self.view = super::MainView::Terminals;
                        self.focus_active(window, cx);
                    }
                    Err(err) => *error = Some(err),
                }
            }
            _ => {
                let pasted = cx.read_from_clipboard().and_then(|c| c.text());
                let Some(ProfileMenu::Create { name, error, .. }) = self.profile_menu.as_mut() else { return };
                if !name.key(k, || pasted) {
                    return;
                }
                *error = None;
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn render_profile_menu(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let backdrop = |id: &'static str| {
            div()
                .id(id)
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.close_profile_menu(window, cx)))
        };
        match self.profile_menu.as_ref()? {
            ProfileMenu::List => {
                let active = self.state.active_profile.clone();
                let deletable = self.state.workspace_profiles.len() > 1;
                let rows = self.state.workspace_profiles.iter().enumerate().map(|(ix, p)| {
                    let (switch_id, delete_id) = (p.id.clone(), p.id.clone());
                    let is_active = active.as_deref() == Some(p.id.as_str());
                    let count = p.workspaces.len();
                    div()
                        .id(("profile-row", ix))
                        .group("profile-row")
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_2()
                        .py_1p5()
                        .rounded_md()
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::hover()))
                        .on_click(cx.listener(move |this, _, window, cx| this.switch_profile(&switch_id, window, cx)))
                        .child(avatar(&p.name, 22.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .child(div().truncate().child(p.name.clone()))
                                .child(div().text_xs().text_color(theme::fg_muted()).child(format!(
                                    "{count} workspace{}",
                                    if count == 1 { "" } else { "s" }
                                ))),
                        )
                        .child(div().w(px(16.0)).children(is_active.then(|| icon("check", 14.0, theme::status()))))
                        .when(deletable, |el| {
                            el.child(
                                div()
                                    .id(("profile-delete", ix))
                                    .px_1()
                                    .rounded_sm()
                                    .text_color(theme::fg_muted())
                                    .invisible()
                                    .group_hover("profile-row", |s| s.visible())
                                    .hover(|s| s.text_color(theme::danger()).bg(theme::edge()))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.delete_profile(&delete_id, window, cx);
                                    }))
                                    .child("×"),
                            )
                        })
                });
                let panel = div()
                    .id("profile-menu")
                    .absolute()
                    .top(px(40.0))
                    .right(px(8.0))
                    .w(px(280.0))
                    .flex()
                    .flex_col()
                    .p_1()
                    .bg(theme::panel())
                    .border_1()
                    .border_color(theme::edge())
                    .rounded_lg()
                    .shadow_lg()
                    .text_sm()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(div().px_2().pt_1().pb_1p5().text_xs().text_color(theme::fg_muted()).child("PROFILES"))
                    .children(rows)
                    .child(div().my_1().h(px(1.0)).bg(theme::edge()))
                    .child(
                        div()
                            .id("profile-new")
                            .px_2()
                            .py_1p5()
                            .rounded_md()
                            .cursor_pointer()
                            .text_color(theme::fg_dim())
                            .hover(|s| s.bg(theme::hover()).text_color(theme::fg()))
                            .on_click(cx.listener(|this, _, window, cx| this.open_create_profile(window, cx)))
                            .child("+ New profile…"),
                    );
                Some(backdrop("profile-backdrop").child(panel).into_any_element())
            }
            ProfileMenu::Create { name, error, focus } => {
                let panel = div()
                    .id("profile-dialog")
                    .w(px(380.0))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .bg(theme::panel())
                    .border_1()
                    .border_color(theme::edge())
                    .rounded_lg()
                    .shadow_lg()
                    .track_focus(focus)
                    .on_key_down(cx.listener(Self::create_profile_key))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(div().child("New profile"))
                    .child(div().text_xs().text_color(theme::fg_muted()).child(
                        "A profile has its own list of workspaces. One project can be in several profiles.",
                    ))
                    .child(name.render("Work"))
                    .children(error.clone().map(|e| div().text_xs().text_color(theme::danger()).child(e)))
                    .child(div().text_xs().text_color(theme::fg_muted()).child("Enter creates, Esc cancels."));
                Some(
                    backdrop("profile-dialog-backdrop")
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(theme::backdrop())
                        .child(panel)
                        .into_any_element(),
                )
            }
        }
    }
}
