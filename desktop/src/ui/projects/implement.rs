//! The Implement panel under an issue row: the account, the place and the
//! role of the agent, then Start.

use super::super::Superior;
use super::Place;
use crate::icons::provider_icon;
use crate::projects::ProjectIssue;
use crate::roles;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString, Window};

impl Superior {
    /// The Implement panel under an issue row: account, place, then role.
    pub(super) fn render_implement_menu(&self, issue: &ProjectIssue, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let profiles = &self.state.profiles;
        let chip = |id: SharedString, label: String, provider: Option<crate::agents::Provider>, on: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap_1()
                .px_2()
                .py_1()
                .rounded_md()
                .border_1()
                .bg(theme::panel())
                .text_xs()
                .cursor_pointer()
                .border_color(if on { theme::accent() } else { theme::edge() })
                .when(on, |el| el.bg(theme::accent_bg()))
                .hover(|s| s.bg(theme::hover()))
                .children(provider.map(|p| provider_icon(p, 11.0)))
                .child(label)
        };
        let chosen = self.projects.menu_profile.clone();
        let accounts = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(chip("implement-account-role".into(), "Role default".into(), None, chosen.is_none()).on_click(cx.listener(
                |this, _, _, cx| {
                    this.projects.menu_profile = None;
                    cx.notify();
                },
            )))
            .children(profiles.iter().map(|p| {
                let id = p.id.clone();
                chip(format!("implement-account-{}", p.id).into(), p.label(), Some(p.provider), chosen.as_ref() == Some(&p.id))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.projects.menu_profile = Some(id.clone());
                        cx.notify();
                    }))
            }));
        let place = self.projects.menu_place.clone();
        let current = self.state.active_target();
        let current_label = match current.as_ref().and_then(|t| t.worktree.as_ref().map(|w| (t, w))) {
            Some((t, w)) => self.state.workspace(&t.workspace).and_then(|ws| ws.worktrees.iter().find(|x| &x.id == w)).map(|w| w.branch.clone()),
            None => Some("Workspace".to_string()),
        };
        let worktrees: Vec<(String, String)> = current
            .as_ref()
            .and_then(|t| self.state.workspace(&t.workspace))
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
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                this.projects.menu_place = place.clone();
                cx.notify();
            })
        };
        let places = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(
                chip("implement-place-current".into(), format!("Here · {}", current_label.unwrap_or_default()), None, place == Place::Current)
                    .on_click(pick(Place::Current)),
            )
            .child(chip("implement-place-new".into(), "+ New worktree".into(), None, place == Place::NewWorktree).on_click(cx.listener(
                |this, _, window, cx| {
                    this.projects.menu_place = Place::NewWorktree;
                    window.focus(&this.projects.menu_branch_focus, cx);
                    cx.notify();
                },
            )))
            .children(worktrees.into_iter().map(|(id, branch)| {
                let on = place == Place::Worktree(id.clone());
                chip(format!("implement-place-{id}").into(), format!("Worktree · {branch}"), None, on).on_click(pick(Place::Worktree(id)))
            }));
        let typed = self.projects.menu_branch.text.trim();
        let reused = current
            .as_ref()
            .and_then(|t| self.state.workspace(&t.workspace))
            .is_some_and(|ws| ws.worktrees.iter().any(|w| w.branch == typed));
        let hint = if reused {
            "A worktree with this branch exists: the agent works there."
        } else {
            "Superior creates the branch from the current HEAD of the workspace, or uses the local branch of this name."
        };
        let new_worktree = div()
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .mt_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_none().text_xs().text_color(theme::fg_muted()).child("Branch"))
                    .child(
                        div()
                            .id("implement-branch")
                            .flex_1()
                            .min_w_0()
                            .max_w(px(420.0))
                            .cursor_text()
                            .track_focus(&self.projects.menu_branch_focus)
                            .on_key_down(cx.listener(Self::implement_branch_key))
                            .on_click(cx.listener(|this, _, window, cx| {
                                window.focus(&this.projects.menu_branch_focus, cx);
                                cx.notify();
                            }))
                            .child(self.projects.menu_branch.render_field("issue-12-login", self.projects.menu_branch_focus.is_focused(window))),
                    ),
            )
            .child(match self.projects.menu_branch_error {
                Some(error) => div().text_xs().text_color(theme::danger()).child(error),
                None => div().text_xs().text_color(theme::fg_muted()).child(hint),
            });
        let roles = self.state.agent_roles.iter().enumerate().map(|(ix, role)| {
            let account = chosen
                .as_ref()
                .and_then(|id| profiles.iter().find(|p| &p.id == id))
                .or_else(|| roles::profile_for(role, profiles));
            let lead = role.id == roles::ORCHESTRATOR;
            let picked = self.projects.menu_role.as_ref() == Some(&role.id);
            let role_id = role.id.clone();
            div()
                .id(("implement-role", ix))
                .flex()
                .flex_col()
                .gap_1()
                .p_2p5()
                .rounded_md()
                .border_1()
                .border_color(if picked { theme::accent() } else { theme::edge() })
                .when(picked, |el| el.border_2().bg(theme::accent_bg()))
                .when(!picked, |el| el.bg(theme::panel()).hover(|s| s.border_color(theme::fg_muted())))
                .cursor_pointer()
                .when(lead, |el| el.col_span(2))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.projects.menu_role = Some(role_id.clone());
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .when(picked, |el| el.child(div().flex_none().text_color(theme::accent()).child("✓")))
                        .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(role.name.clone()))
                        .children(account.map(|p| provider_icon(p.provider, 12.0)))
                        .child(div().flex_none().text_xs().text_color(theme::fg_dim()).child(account.map(|p| p.label()).unwrap_or_default())),
                )
                .when(lead, |el| {
                    el.child(div().text_xs().text_color(theme::accent()).child("Plans the work and starts the other roles."))
                })
                .child(div().text_xs().text_color(theme::fg_muted()).line_clamp(2).child(role.instructions.clone()))
        });
        let empty = if profiles.is_empty() {
            Some("Add an agent account in Settings → Agents.")
        } else if self.state.agent_roles.is_empty() {
            Some("Add a role in Settings → Agent roles.")
        } else {
            None
        };
        let step = |n: &str, title: &str, body: gpui::Div| {
            div()
                .flex()
                .gap_3()
                .child(
                    div()
                        .flex_none()
                        .size(px(18.0))
                        .rounded_full()
                        .bg(theme::hover())
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .text_color(theme::fg_dim())
                        .child(n.to_string()),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap_1p5()
                        .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(theme::fg_dim()).child(title.to_string()))
                        .child(body),
                )
        };
        let issue_id = issue.id;
        let picked = self.projects.menu_role.as_ref().and_then(|id| self.state.agent_roles.iter().find(|r| &r.id == id)).cloned();
        let account = picked.as_ref().and_then(|role| {
            chosen.as_ref().and_then(|id| profiles.iter().find(|p| &p.id == id)).or_else(|| roles::profile_for(role, profiles))
        });
        let place_label = match &place {
            Place::Current => "here".to_string(),
            Place::NewWorktree => format!("in a new worktree {}", self.projects.menu_branch.text.trim()),
            Place::Worktree(_) => "in the chosen worktree".to_string(),
        };
        let summary = match (&picked, account) {
            (Some(role), Some(account)) => format!("{} on {} {place_label}", role.name, account.label()),
            _ => "Pick a role and an account.".to_string(),
        };
        let ready = picked.is_some() && account.is_some();
        let issue_value = issue.clone();
        let footer = div()
            .flex()
            .items_center()
            .gap_3()
            .pt_3()
            .border_t_1()
            .border_color(theme::edge())
            .child(div().flex_1().min_w_0().truncate().text_sm().text_color(theme::fg_dim()).child(summary))
            .child(super::super::widgets::button("implement-cancel", "Cancel").on_click(cx.listener(move |this, _, _, cx| {
                this.toggle_implement_menu(issue_id, cx);
            })))
            .child(
                super::view::primary("implement-start", "▶ Start")
                    .when(!ready, |el| el.opacity(0.5).cursor_default())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let role = this.projects.menu_role.as_ref().and_then(|id| this.state.agent_roles.iter().find(|r| &r.id == id)).cloned();
                        if let Some(role) = role {
                            this.implement_issue(issue_value.clone(), role, window, cx);
                        }
                    })),
            );
        div()
            .flex()
            .flex_col()
            .gap_3()
            .mx_3()
            .mt_1()
            .mb_3()
            .ml(px(64.0))
            .p_3()
            .rounded_lg()
            .border_1()
            .border_color(theme::edge())
            .bg(theme::bar())
            .shadow_sm()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("Implement #{issue_id}")))
                    .child(div().flex_1().min_w_0().truncate().text_sm().text_color(theme::fg_muted()).child(issue.title.clone()))
                    .child(
                        super::super::widgets::button("implement-close", "×").on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_implement_menu(issue_id, cx);
                        })),
                    ),
            )
            .child(step("1", "Account", accounts))
            .child(step("2", "Where the agent works", places.when(place == Place::NewWorktree, |el| el.child(new_worktree))))
            .children(empty.map(|text| div().text_sm().text_color(theme::danger()).child(text)))
            .child(step(
                "3",
                "Role",
                div().grid().grid_cols(3).gap_2().children(roles),
            ))
            .child(footer)
            .into_any_element()
    }

}
