//! Implement an issue with an agent: pick a role (and, if needed, another
//! account). The app starts the agent in the active target and sends the
//! role's instructions with the issue as the task.

use super::super::sidebar::activity_style;
use super::super::Superior;
use super::Place;
use crate::git::{self, WorktreeBranch};
use crate::state::Target;
use std::path::{Path, PathBuf};
use crate::agents::Launch;
use crate::control::MAX_PROMPT;
use crate::forge::dashboard::{self, Item, ItemState, Kind};
use crate::forge::secrets;
use crate::icons::provider_icon;
use crate::projects::{issue_branch, issue_task, ProjectIssue};
use crate::roles::{self, AgentRole};
use crate::terminal::Activity;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString, Window};

/// The prompt for `role`: the issue text is cut so the whole fits.
/// `own` is the account of the started agent.
fn prompt(
    role: &AgentRole,
    all: &[AgentRole],
    profiles: &[crate::state::AgentProfile],
    own: Option<&str>,
    repo: &str,
    item: &Item,
) -> String {
    let wrap = |task: &str| {
        if role.id == roles::ORCHESTRATOR {
            roles::orchestrator_prompt(role, all, profiles, own, task)
        } else {
            roles::role_prompt(role, task)
        }
    };
    let room = MAX_PROMPT.saturating_sub(wrap("").len());
    wrap(&issue_task(repo, item, room))
}

/// A worktree on `branch`: the local branch when it exists, else a new
/// branch from the repository's HEAD.
fn issue_worktree(repo: &Path, branch: &str) -> Result<PathBuf, String> {
    let local = git::list_branches(repo)?.into_iter().find(|b| !b.remote && b.name == branch);
    let branch = match local {
        Some(b) if b.checked_out => return Err(format!("{branch} is checked out in another folder.")),
        Some(b) => WorktreeBranch::Existing(b),
        None => WorktreeBranch::New { name: branch.to_string(), base: None },
    };
    git::add_worktree(repo, &branch)
}

/// An item from the cached issue, for when the forge cannot be read.
fn cached_item(issue: &ProjectIssue) -> Item {
    Item {
        id: issue.id,
        kind: Kind::Issue,
        title: issue.title.clone(),
        state: if issue.closed { ItemState::Closed } else { ItemState::Open },
        url: issue.url.clone(),
        created_at: None,
        updated_at: None,
        author: String::new(),
        assignees: Vec::new(),
        labels: Vec::new(),
        comments: None,
        draft: false,
        pipeline: None,
        conflicts: None,
        source_branch: None,
        target_branch: None,
        body: String::new(),
    }
}

impl Superior {
    /// The agent pane started for `issue` in the active workspace, and its state.
    pub(super) fn issue_agent(&self, issue: u64, cx: &gpui::App) -> Option<(String, Activity)> {
        let ws = self.state.active_workspace.clone()?;
        let uuid = self.projects.agents.get(&(ws, issue))?;
        let session = self.panes.values().flat_map(|p| p.sessions.iter()).find(|s| &s.uuid == uuid)?;
        Some((uuid.clone(), session.activity(cx)))
    }

    pub(super) fn focus_agent(&mut self, uuid: &str, window: &mut Window, cx: &mut Context<Self>) {
        let found = self
            .panes
            .iter()
            .find_map(|(target, panes)| panes.sessions.iter().find(|s| s.uuid == uuid).map(|s| (target.clone(), s.id)));
        if let Some((target, id)) = found {
            self.focus_pane(&target, id, window, cx);
        }
    }

    pub(super) fn toggle_implement_menu(&mut self, issue: u64, cx: &mut Context<Self>) {
        let open = self.projects.menu == Some(issue);
        self.projects.menu = (!open).then_some(issue);
        self.projects.menu_profile = None;
        self.projects.menu_place = Place::Current;
        cx.notify();
    }

    fn implement_issue(&mut self, issue: ProjectIssue, role: AgentRole, window: &mut Window, cx: &mut Context<Self>) {
        self.projects.menu = None;
        let place = std::mem::replace(&mut self.projects.menu_place, Place::Current);
        let profiles = self.state.profiles.clone();
        let chosen = self.projects.menu_profile.take();
        let profile = chosen
            .and_then(|id| profiles.iter().find(|p| p.id == id).cloned())
            .or_else(|| roles::profile_for(&role, &profiles).cloned());
        let (Some(profile), Some((integration, repo)), Some(active)) =
            (profile, self.active_forge(), self.state.active_target())
        else {
            self.notice = Some("Add an agent account in Settings → Agents, and open a linked workspace.".into());
            cx.notify();
            return;
        };
        let workspace = active.workspace.clone();
        let Some(ws) = self.state.workspace(&workspace) else { return };
        let worktree = |id: &str| Target { workspace: workspace.clone(), worktree: Some(id.to_string()) };
        // Some(target) runs there; None makes the issue's worktree first.
        let (target, create) = match place {
            Place::Current => (Some(active), None),
            Place::Worktree(id) if ws.worktrees.iter().any(|w| w.id == id) => (Some(worktree(&id)), None),
            Place::Worktree(_) => (Some(active), None),
            Place::IssueWorktree => {
                let branch = issue_branch(issue.id, &issue.title);
                match ws.worktrees.iter().find(|w| w.branch == branch) {
                    Some(w) => (Some(worktree(&w.id)), None),
                    None => (None, Some((ws.path.clone(), branch))),
                }
            }
        };
        let all = self.state.agent_roles.clone();
        let own = profile.id.clone();
        let id = issue.id;
        let fetch = cx.background_executor().spawn(async move {
            let made = create.map(|(path, branch)| issue_worktree(&path, &branch).map(|dir| (branch, dir)));
            let token = secrets::load(&integration.id);
            let item = token.and_then(|token| dashboard::issues_by_id(&integration, &token, &repo, &[id]).ok()?.pop());
            (repo, item, made)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (repo, item, made) = fetch.await;
            // The cached title still makes a task when the forge cannot be read.
            let item = item.unwrap_or_else(|| cached_item(&issue));
            let text = prompt(&role, &all, &profiles, Some(&own), &repo, &item);
            let _ = this.update_in(cx, |this, window, cx| {
                let target = match (target, made) {
                    (Some(target), _) => target,
                    (None, Some(Ok((branch, dir)))) => {
                        let Some(target) = this.state.add_worktree(&workspace, branch, dir) else { return };
                        this.select_target(&target, window, cx);
                        this.refresh_branches();
                        target
                    }
                    (None, Some(Err(err))) => {
                        this.notice = Some(format!("Cannot create the worktree: {err}"));
                        cx.notify();
                        return;
                    }
                    (None, None) => return,
                };
                this.notice = None;
                match this.launch_at(target, Launch::Agent(profile), cx) {
                    Ok((uuid, _)) => {
                        this.projects.agents.insert((workspace, id), uuid.clone());
                        this.focus_agent(&uuid, window, cx);
                        this.submit_when_ready(uuid, text, cx);
                    }
                    Err(err) => this.notice = Some(err),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The Implement panel under an issue row: account, place, then role.
    pub(super) fn render_implement_menu(&self, issue: &ProjectIssue, cx: &mut Context<Self>) -> AnyElement {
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
                    .map(|w| (w.id.clone(), w.branch.clone()))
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
            .child(
                chip("implement-place-issue".into(), format!("Issue worktree · {}", issue_branch(issue.id, &issue.title)), None, place == Place::IssueWorktree)
                    .on_click(pick(Place::IssueWorktree)),
            )
            .children(worktrees.into_iter().map(|(id, branch)| {
                let on = place == Place::Worktree(id.clone());
                chip(format!("implement-place-{id}").into(), format!("Worktree · {branch}"), None, on).on_click(pick(Place::Worktree(id)))
            }));
        let roles = self.state.agent_roles.iter().enumerate().map(|(ix, role)| {
            let account = chosen
                .as_ref()
                .and_then(|id| profiles.iter().find(|p| &p.id == id))
                .or_else(|| roles::profile_for(role, profiles));
            let lead = role.id == roles::ORCHESTRATOR;
            let (role_value, issue_value) = (role.clone(), issue.clone());
            div()
                .id(("implement-role", ix))
                .flex()
                .flex_col()
                .gap_1()
                .p_2p5()
                .rounded_md()
                .border_1()
                .border_color(if lead { theme::accent() } else { theme::edge() })
                .bg(theme::panel())
                .cursor_pointer()
                .hover(|s| s.border_color(theme::accent()).bg(theme::accent_bg()))
                .when(lead, |el| el.col_span(2))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.implement_issue(issue_value.clone(), role_value.clone(), window, cx)
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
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
            .child(step("2", "Where the agent works", places))
            .children(empty.map(|text| div().text_sm().text_color(theme::danger()).child(text)))
            .child(step(
                "3",
                "Role: click one to start the agent",
                div().grid().grid_cols(3).gap_2().children(roles),
            ))
            .into_any_element()
    }

    /// The agent state of an issue row; a click shows the agent's pane.
    pub(super) fn render_issue_agent(&self, issue: u64, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (uuid, activity) = self.issue_agent(issue, cx)?;
        let (color, label) = activity_style(activity);
        Some(
            div()
                .id(("issue-agent", issue as usize))
                .flex()
                .flex_none()
                .items_center()
                .gap_1()
                .px_1p5()
                .rounded_md()
                .text_xs()
                .text_color(color)
                .cursor_pointer()
                .hover(|s| s.bg(theme::hover()))
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.focus_agent(&uuid, window, cx);
                }))
                .child(div().size(px(6.0)).rounded_full().bg(color))
                .child(label)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_fit_the_limit() {
        let all = roles::defaults();
        let mut item = cached_item(&ProjectIssue { id: 7, title: "Login".into(), url: "https://x/7".into(), closed: false });
        item.body = "x".repeat(2 * MAX_PROMPT);
        for role in &all {
            let text = prompt(role, &all, &[], None, "a/b", &item);
            assert!(text.len() <= MAX_PROMPT, "{}", role.id);
            assert!(text.starts_with(role.instructions.as_str()));
            assert!(text.contains("Implement issue #7 of a/b: Login\nhttps://x/7"));
        }
    }
}
