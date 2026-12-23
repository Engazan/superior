//! Settings → Agent roles: the instructions and the default agent account
//! of each role (Orchestrator, Backend, Review, …).

use super::settings_kit::{dialog_error, dialog_footer, dialog_header, dialog_panel, empty_state, group_with_action, icon_tile, wrap_row};
use super::text_field::TextField;
use super::widgets::{button, outlined, primary};
use super::Superior;
use crate::icons::{icon, provider_icon};
use crate::roles::{self, AgentRole};
use crate::theme;
use gpui::{
    div, prelude::*, AnyElement, Context, FocusHandle, FontWeight, KeyDownEvent, MouseButton, PromptButton,
    PromptLevel, SharedString, Window,
};

pub(super) struct RoleForm {
    /// The edited role; `None` adds one.
    id: Option<String>,
    name: TextField,
    instructions: TextField,
    profile: Option<String>,
    /// 0: name, 1: instructions.
    selected: usize,
    focus: FocusHandle,
    error: Option<&'static str>,
}

impl Superior {
    fn open_role(&mut self, role: Option<&AgentRole>, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.role_form = Some(RoleForm {
            id: role.map(|r| r.id.clone()),
            name: TextField { text: role.map(|r| r.name.clone()).unwrap_or_default(), ..TextField::default() },
            instructions: TextField { text: role.map(|r| r.instructions.clone()).unwrap_or_default(), ..TextField::multiline() },
            profile: role.and_then(|r| r.profile.clone()),
            selected: 0,
            focus,
            error: None,
        });
        cx.notify();
    }

    fn close_role(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.role_form = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn save_role(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.role_form.as_mut() else { return };
        let others: Vec<AgentRole> =
            self.state.agent_roles.iter().filter(|r| Some(&r.id) != form.id.as_ref()).cloned().collect();
        let role = match roles::from_fields(form.id.clone(), &form.name.text, &form.instructions.text, form.profile.clone(), &others) {
            Ok(role) => role,
            Err(error) => {
                form.error = Some(error);
                cx.notify();
                return;
            }
        };
        match self.state.agent_roles.iter_mut().find(|r| r.id == role.id) {
            Some(existing) => *existing = role,
            None => self.state.agent_roles.push(role),
        }
        self.save();
        self.close_role(window, cx);
    }

    fn remove_role(&mut self, role: &AgentRole, window: &mut Window, cx: &mut Context<Self>) {
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Remove the {} role?", role.name),
            Some("Running agents keep their instructions."),
            &[PromptButton::Cancel("Cancel".into()), PromptButton::Ok("Remove".into())],
            cx,
        );
        let id = role.id.clone();
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(1) {
                let _ = this.update(cx, |this, cx| {
                    this.state.agent_roles.retain(|r| r.id != id);
                    this.save();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn restore_roles(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let answer = window.prompt(
            PromptLevel::Warning,
            "Restore the default roles?",
            Some("This replaces all roles, their instructions and their accounts."),
            &[PromptButton::Cancel("Cancel".into()), PromptButton::Ok("Restore".into())],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(1) {
                let _ = this.update(cx, |this, cx| {
                    this.state.agent_roles = roles::defaults();
                    this.save();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn role_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.role_form.as_mut() else { return };
        let key = &event.keystroke;
        let save = key.key == "enter" && (form.selected == 0 || key.modifiers.platform || key.modifiers.control);
        if key.key == "escape" {
            self.close_role(window, cx);
        } else if save {
            self.save_role(window, cx);
        } else if key.key == "tab" {
            form.selected = 1 - form.selected;
            cx.notify();
        } else {
            let field = if form.selected == 0 { &mut form.name } else { &mut form.instructions };
            if !field.key(key, cx) {
                return;
            }
            form.error = None;
            cx.notify();
        }
        cx.stop_propagation();
    }

    /// The account label of a role, as the list shows it.
    fn role_account(&self, role: &AgentRole) -> (Option<crate::agents::Provider>, String) {
        match roles::profile_for(role, &self.state.profiles) {
            Some(p) if role.profile.as_ref() == Some(&p.id) => (Some(p.provider), p.label()),
            Some(p) => (Some(p.provider), format!("The starting agent's account, else {}", p.label())),
            None => (None, "No agent account".into()),
        }
    }

    pub(super) fn render_agent_roles(&self, cx: &mut Context<Self>) -> AnyElement {
        let actions = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(button("restore-roles", "Restore defaults").on_click(cx.listener(|this, _, window, cx| this.restore_roles(window, cx))))
            .child(primary("add-role", "+ Add role").on_click(cx.listener(|this, _, window, cx| this.open_role(None, window, cx))));
        let mut rows: Vec<AnyElement> = self.state.agent_roles.iter().enumerate().map(|(index, role)| {
            let (edit, open, remove) = (role.clone(), role.clone(), role.clone());
            let (provider, account) = self.role_account(role);
            let main = div()
                .flex()
                .items_start()
                .gap_3()
                .min_w_0()
                .child(icon_tile(
                    match provider {
                        Some(p) => provider_icon(p, 16.0),
                        None => icon("terminal", 16.0, theme::fg_muted()),
                    },
                    false,
                ))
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
                                .flex_wrap()
                                .gap_x_2()
                                .items_baseline()
                                .child(div().font_weight(FontWeight::MEDIUM).child(role.name.clone()))
                                .child(div().text_xs().font_family(theme::mono()).text_color(theme::fg_muted()).child(role.id.clone())),
                        )
                        .child(div().truncate().text_xs().text_color(theme::fg_dim()).child(account))
                        .child(div().text_xs().text_color(theme::fg_muted()).line_clamp(2).child(role.instructions.clone())),
                );
            let trailing = div()
                .flex()
                .gap_1()
                .child(outlined(("edit-role", index), "Edit").on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.open_role(Some(&edit), window, cx)
                })))
                .child(button(("remove-role", index), "Remove").on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.remove_role(&remove, window, cx)
                })));
            div()
                .id(("role-row", index))
                .w_full()
                .min_w_0()
                .px_4()
                .py_3()
                .cursor_pointer()
                .hover(|s| s.bg(theme::hover()))
                .on_click(cx.listener(move |this, _, window, cx| this.open_role(Some(&open), window, cx)))
                .child(wrap_row(main, trailing))
                .into_any_element()
        }).collect();
        if rows.is_empty() {
            rows.push(empty_state("users", "No roles", "Add a role, or restore the default roles.", None));
        }
        group_with_action(
            "Agent roles",
            Some("Projects start an agent in a role. The Orchestrator starts the other roles with `superior agent start --role`."),
            actions,
            rows,
        )
    }

    fn render_role_accounts(&self, form: &RoleForm, cx: &mut Context<Self>) -> AnyElement {
        let chip = |id: SharedString, label: String, provider: Option<crate::agents::Provider>, on: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap_1p5()
                .px_2()
                .py_1()
                .rounded_md()
                .border_1()
                .text_xs()
                .cursor_pointer()
                .border_color(if on { theme::accent() } else { theme::edge() })
                .when(on, |el| el.bg(theme::accent_bg()))
                .hover(|s| s.bg(theme::hover()))
                .children(provider.map(|p| provider_icon(p, 12.0)))
                .child(label)
        };
        let default = chip("role-account-default".into(), "The starting agent's account".into(), None, form.profile.is_none())
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(f) = this.role_form.as_mut() {
                    f.profile = None;
                }
                cx.notify();
            }));
        let accounts = self.state.profiles.iter().map(|p| {
            let id = p.id.clone();
            chip(format!("role-account-{}", p.id).into(), p.label(), Some(p.provider), form.profile.as_ref() == Some(&p.id))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(f) = this.role_form.as_mut() {
                        f.profile = Some(id.clone());
                    }
                    cx.notify();
                }))
        });
        div().flex().flex_wrap().gap_1p5().child(default).children(accounts).into_any_element()
    }

    pub(super) fn render_role_form(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.role_form.as_ref()?;
        let focused = form.focus.is_focused(window);
        let field = |index: usize, label: &'static str, body: gpui::Div, cx: &mut Context<Self>| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_xs().text_color(theme::fg_dim()).child(label))
                .child(
                    div()
                        .id(("role-field", index))
                        .cursor_text()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if let Some(form) = this.role_form.as_mut() {
                                form.selected = index;
                                window.focus(&form.focus, cx);
                            }
                            cx.notify();
                        }))
                        .child(body),
                )
        };
        let name = field(0, "Name", form.name.render_field("Security", focused && form.selected == 0), cx);
        let instructions = field(
            1,
            "Instructions",
            form.instructions.render_field("You are the security reviewer. …", focused && form.selected == 1),
            cx,
        );
        let id_note = match &form.id {
            Some(id) => format!("Agents start this role with --role {id}."),
            None => "The id comes from the name, such as data-qa for Data QA.".into(),
        };
        let panel = div()
            .id("role-form")
            .flex()
            .flex_col()
            .max_w_full()
            .max_h_full()
            .track_focus(&form.focus)
            .on_key_down(cx.listener(Self::role_key))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                dialog_panel(560.0)
                    .id("role-scroll")
                    .overflow_y_scroll()
                    .child(dialog_header(
                        if form.id.is_some() { "Edit role" } else { "Add role" },
                        "The instructions an agent gets when it starts in this role.",
                    ))
                    .child(name)
                    .child(instructions)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(div().text_xs().text_color(theme::fg_dim()).child("Default agent account"))
                            .child(self.render_role_accounts(form, cx)),
                    )
                    .child(div().text_xs().text_color(theme::fg_muted()).child(id_note))
                    .children(form.error.map(dialog_error))
                    .child(dialog_footer(
                        "Tab moves between fields. Cmd+Enter saves.",
                        div()
                            .flex()
                            .gap_2()
                            .child(button("cancel-role", "Cancel").on_click(cx.listener(|this, _, window, cx| this.close_role(window, cx))))
                            .child(primary("save-role", "Save").on_click(cx.listener(|this, _, window, cx| this.save_role(window, cx)))),
                    )),
            );
        Some(
            div()
                .id("role-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .p_3()
                .bg(theme::backdrop())
                .occlude()
                .child(panel)
                .into_any_element(),
        )
    }
}
