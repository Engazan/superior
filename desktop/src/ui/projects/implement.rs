//! The Implement panel under an issue row. The user picks the role first,
//! then the account, the model and the place of the agent, then Start.

use super::super::text_field::TextField;
use super::super::widgets::{button, primary, section_title};
use super::super::Superior;
use super::Place;
use crate::agents::{self, Provider};
use crate::icons::{icon, provider_icon};
use crate::projects::ProjectIssue;
use crate::roles;
use crate::state::AgentProfile;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, ClickEvent, Context, Div, FontWeight, SharedString, Stateful, Window};

/// A choice in a row of options; the picked one has the accent colour.
fn chip(id: impl Into<SharedString>, label: impl Into<SharedString>, provider: Option<Provider>, on: bool) -> Stateful<Div> {
    div()
        .id(id.into())
        .flex()
        .flex_none()
        .items_center()
        .gap_1p5()
        .h(px(28.0))
        .px_2p5()
        .rounded_md()
        .border_1()
        .text_xs()
        .cursor_pointer()
        .when(on, |el| el.border_color(theme::accent()).bg(theme::accent_bg()).text_color(theme::fg()).font_weight(FontWeight::MEDIUM))
        .when(!on, |el| {
            el.border_color(theme::edge()).bg(theme::panel()).text_color(theme::fg_dim()).hover(|s| s.border_color(theme::fg_muted()))
        })
        .children(provider.map(|p| provider_icon(p, 12.0)))
        .child(label.into())
}

/// A row of the form: the label left, the controls right. On a narrow
/// panel the controls go below the label.
fn form_row(label: &str, controls: impl IntoElement, hint: Option<Div>) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap_x_4()
        .gap_y_1p5()
        .py_3()
        .child(
            div()
                .flex_none()
                .w(px(96.0))
                .pt_1p5()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::fg_dim())
                .child(label.to_string()),
        )
        .child(div().flex().flex_col().gap_1p5().flex_grow_1().flex_basis(px(320.0)).min_w_0().child(controls).children(hint))
}

fn hint(text: impl Into<SharedString>, error: bool) -> Div {
    div().text_xs().text_color(if error { theme::danger() } else { theme::fg_muted() }).child(text.into())
}

fn options() -> Div {
    div().flex().flex_wrap().items_center().gap_1p5()
}

impl Superior {
    /// The account the panel uses for `role`: the picked one, else the role's.
    fn account_for<'a>(&'a self, role: &roles::AgentRole) -> Option<&'a AgentProfile> {
        let profiles = &self.state.profiles;
        match &self.projects.menu_profile {
            Some(id) => profiles.iter().find(|p| &p.id == id),
            None => roles::profile_for(role, profiles),
        }
    }

    /// The role tiles. The orchestrator comes first with a "Lead" mark.
    fn render_implement_roles(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        // The page is the window less the project list and the paddings.
        let room = (f32::from(window.viewport_size().width) - 340.0).min(super::detail::CONTENT - 32.0);
        let cols = ((room / 200.0) as u16).clamp(2, 4);
        let tiles = self.state.agent_roles.iter().enumerate().map(|(ix, role)| {
            let account = self.account_for(role);
            let lead = role.id == roles::ORCHESTRATOR;
            let picked = self.projects.menu_role.as_ref() == Some(&role.id);
            let role_id = role.id.clone();
            div()
                .id(("implement-role", ix))
                .flex()
                .gap_2p5()
                .min_w_0()
                .when(lead, |el| el.col_span(2))
                .px_3()
                .py_2()
                .rounded_lg()
                .border_1()
                .cursor_pointer()
                .when(picked, |el| el.border_color(theme::accent()).bg(theme::accent_bg()))
                .when(!picked, |el| el.border_color(theme::edge()).bg(theme::panel()).hover(|s| s.border_color(theme::fg_muted())))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let before = this.implement_account().map(|a| a.provider);
                    this.projects.menu_role = Some(role_id.clone());
                    this.implement_account_changed(before);
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .mt(px(2.0))
                        .size(px(16.0))
                        .rounded_full()
                        .border_1()
                        .border_color(if picked { theme::accent() } else { theme::edge() })
                        .when(picked, |el| el.child(div().size(px(8.0)).rounded_full().bg(theme::accent()))),
                )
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
                                .child(div().flex_1().min_w_0().truncate().text_sm().font_weight(FontWeight::SEMIBOLD).child(role.name.clone()))
                                .when(lead, |el| {
                                    el.child(
                                        div()
                                            .flex_none()
                                            .px_1p5()
                                            .rounded_sm()
                                            .bg(theme::accent())
                                            .text_color(gpui::white())
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child("Lead"),
                                    )
                                })
                                .children(account.map(|p| provider_icon(p.provider, 13.0))),
                        )
                        .child(div().w_full().truncate().text_xs().text_color(theme::fg_muted()).child(if lead {
                            "Plans the work and starts the other roles.".to_string()
                        } else {
                            role.instructions.clone()
                        })),
                )
        });
        div().grid().grid_cols(cols).gap_2().children(tiles)
    }

    fn render_implement_accounts(&self, cx: &mut Context<Self>) -> Div {
        let chosen = self.projects.menu_profile.clone();
        let role = self.projects.menu_role.as_ref().and_then(|id| self.state.agent_roles.iter().find(|r| &r.id == id));
        let default = role.and_then(|r| roles::profile_for(r, &self.state.profiles));
        let label = default.map_or("Role default".to_string(), |p| format!("Role default · {}", p.label()));
        let pick = |id: Option<String>| {
            cx.listener(move |this: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                let before = this.implement_account().map(|a| a.provider);
                this.projects.menu_profile = id.clone();
                this.implement_account_changed(before);
                cx.notify();
            })
        };
        options()
            .child(chip("implement-account-role", label, default.map(|p| p.provider), chosen.is_none()).on_click(pick(None)))
            .children(self.state.profiles.iter().map(|p| {
                chip(format!("implement-account-{}", p.id), p.label(), Some(p.provider), chosen.as_ref() == Some(&p.id))
                    .on_click(pick(Some(p.id.clone())))
            }))
    }

    fn render_implement_models(&self, model: &str, window: &Window, cx: &mut Context<Self>) -> Div {
        let set = |text: &str| {
            let text = text.to_string();
            cx.listener(move |this: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                this.projects.menu_model = TextField { text: text.clone(), ..Default::default() };
                cx.notify();
            })
        };
        let typed = !model.is_empty() && !self.projects.menu_models.iter().any(|m| m == model);
        options()
            .child(chip("implement-model-default", "Default", None, model.is_empty()).on_click(set("")))
            .children(self.projects.menu_models.iter().map(|name| chip(format!("implement-model-{name}"), name.clone(), None, model == name).on_click(set(name))))
            .child(
                div()
                    .id("implement-model")
                    .w(px(190.0))
                    .cursor_text()
                    .track_focus(&self.projects.menu_model_focus)
                    .on_key_down(cx.listener(Self::implement_model_key))
                    .on_click(cx.listener(|this, _, window, cx| {
                        window.focus(&this.projects.menu_model_focus, cx);
                        cx.notify();
                    }))
                    .when(typed, |el| el.rounded_md().border_1().border_color(theme::accent()))
                    .child(self.projects.menu_model.render_field("Other model…", self.projects.menu_model_focus.is_focused(window))),
            )
    }

    fn render_implement_places(&self, window: &Window, cx: &mut Context<Self>) -> (Div, Option<Div>) {
        let place = self.projects.menu_place.clone();
        let current = self.state.active_target();
        let workspace = current.as_ref().and_then(|t| self.state.workspace(&t.workspace));
        let current_label = match current.as_ref().and_then(|t| t.worktree.as_ref()) {
            Some(w) => workspace.and_then(|ws| ws.worktrees.iter().find(|x| &x.id == w)).map(|w| w.branch.clone()).unwrap_or_default(),
            None => "Workspace".to_string(),
        };
        let worktrees: Vec<(String, String)> = workspace
            .map(|ws| {
                ws.worktrees
                    .iter()
                    .filter(|w| current.as_ref().and_then(|t| t.worktree.as_ref()) != Some(&w.id))
                    .map(|w| {
                        let folder = w.path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                        let label = if w.branch == "detached" { format!("detached · {folder}") } else { w.branch.clone() };
                        (w.id.clone(), label)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let pick = |place: Place| {
            cx.listener(move |this: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                this.projects.menu_place = place.clone();
                cx.notify();
            })
        };
        let row = options()
            .child(chip("implement-place-current", format!("Here · {current_label}"), None, place == Place::Current).on_click(pick(Place::Current)))
            .child(chip("implement-place-new", "+ New worktree", None, place == Place::NewWorktree).on_click(cx.listener(
                |this, _, window, cx| {
                    this.projects.menu_place = Place::NewWorktree;
                    window.focus(&this.projects.menu_branch_focus, cx);
                    cx.notify();
                },
            )))
            .children(worktrees.into_iter().map(|(id, branch)| {
                let on = place == Place::Worktree(id.clone());
                chip(format!("implement-place-{id}"), format!("Worktree · {branch}"), None, on).on_click(pick(Place::Worktree(id)))
            }));
        if place != Place::NewWorktree {
            return (row, Some(hint("The agent opens in a new tab of this place.", false)));
        }
        let typed = self.projects.menu_branch.text.trim();
        let reused = workspace.is_some_and(|ws| ws.worktrees.iter().any(|w| w.branch == typed));
        let note = match self.projects.menu_branch_error {
            Some(error) => hint(error, true),
            None if reused => hint("A worktree with this branch exists: the agent works there.", false),
            None => hint("Superior makes the branch from the current HEAD, or uses the local branch of this name.", false),
        };
        let branch = div()
            .flex()
            .items_center()
            .gap_2()
            .child(icon("branch", 13.0, theme::fg_muted()))
            .child(
                div()
                    .id("implement-branch")
                    .flex_1()
                    .min_w_0()
                    .max_w(px(360.0))
                    .cursor_text()
                    .track_focus(&self.projects.menu_branch_focus)
                    .on_key_down(cx.listener(Self::implement_branch_key))
                    .on_click(cx.listener(|this, _, window, cx| {
                        window.focus(&this.projects.menu_branch_focus, cx);
                        cx.notify();
                    }))
                    .child(self.projects.menu_branch.render_field("issue-12-login", self.projects.menu_branch_focus.is_focused(window))),
            );
        (div().flex().flex_col().gap_2().child(row).child(branch), Some(note))
    }

    /// The Implement panel under an issue row.
    pub(super) fn render_implement_menu(&self, issue: &ProjectIssue, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let issue_id = issue.id;
        let picked = self.projects.menu_role.as_ref().and_then(|id| self.state.agent_roles.iter().find(|r| &r.id == id)).cloned();
        let account = picked.as_ref().and_then(|role| self.account_for(role));
        let model = self.projects.menu_model.text.trim().to_string();
        let model_ok = model.is_empty() || agents::valid_model(&model);
        let model_hint = match account.map(|a| a.provider) {
            _ if !model_ok => hint("Use only letters, digits and - . _ : / [ ] @.", true),
            Some(Provider::Gemini) => hint("Type a model that gemini --list-models shows, or keep Default.", false),
            _ => hint("Default uses the model set in the CLI.", false),
        };
        let empty = if self.state.profiles.is_empty() {
            Some("Add an agent account in Settings → Agents.")
        } else if self.state.agent_roles.is_empty() {
            Some("Add a role in Settings → Agent roles.")
        } else {
            None
        };
        let (places, place_hint) = self.render_implement_places(window, cx);
        let ready = picked.is_some() && account.is_some() && model_ok;
        let roles = div()
            .flex()
            .flex_col()
            .gap_2()
            .px_4()
            .pt_3()
            .pb_4()
            .child(section_title("Who works on it"))
            .children(empty.map(|text| hint(text, true)))
            .child(self.render_implement_roles(window, cx));
        let form = div()
            .flex()
            .flex_col()
            .px_4()
            .py_1()
            .border_t_1()
            .border_color(theme::edge())
            .child(form_row("Account", self.render_implement_accounts(cx), None))
            .child(div().h(px(1.0)).bg(theme::edge()))
            .child(form_row("Model", self.render_implement_models(&model, window, cx), Some(model_hint)))
            .child(div().h(px(1.0)).bg(theme::edge()))
            .child(form_row("Where", places, place_hint));
        let mut summary: Vec<String> = Vec::new();
        if let Some(role) = &picked {
            summary.push(role.name.clone());
        }
        if let Some(account) = account {
            summary.push(account.label());
        }
        summary.push(if model.is_empty() { "default model".into() } else { model.clone() });
        summary.push(match &self.projects.menu_place {
            Place::Current => "here".to_string(),
            Place::NewWorktree => format!("new worktree {}", self.projects.menu_branch.text.trim()),
            Place::Worktree(_) => "chosen worktree".to_string(),
        });
        let summary = if picked.is_some() && account.is_some() { summary.join(" · ") } else { "Pick a role and an account.".to_string() };
        let issue_value = issue.clone();
        let footer = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_3()
            .px_4()
            .py_3()
            .border_t_1()
            .border_color(theme::edge())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_grow_1()
                    .flex_basis(px(240.0))
                    .min_w_0()
                    .children(account.map(|a| provider_icon(a.provider, 14.0)))
                    .child(div().min_w_0().truncate().text_sm().text_color(theme::fg_dim()).child(summary)),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .child(button("implement-cancel", "Cancel").on_click(cx.listener(move |this, _, _, cx| this.toggle_implement_menu(issue_id, cx))))
                    .child(
                        primary("implement-start", "▶ Start agent")
                            .when(!ready, |el| el.opacity(0.5).cursor_default())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let role = this.projects.menu_role.as_ref().and_then(|id| this.state.agent_roles.iter().find(|r| &r.id == id)).cloned();
                                let ok = this.projects.menu_model.text.trim().is_empty() || agents::valid_model(this.projects.menu_model.text.trim());
                                if let (Some(role), true) = (role, ok) {
                                    this.implement_issue(issue_value.clone(), role, window, cx);
                                }
                            })),
                    ),
            );
        div()
            .flex()
            .flex_col()
            .bg(theme::bar())
            .border_b_1()
            .border_color(theme::edge())
            .child(roles)
            .child(form)
            .child(footer)
            .into_any_element()
    }
}
