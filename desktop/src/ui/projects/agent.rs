//! Implement an issue with an agent: pick a role (and, if needed, another
//! account). The app starts the agent in the active target and sends the
//! role's instructions with the issue as the task.

use super::super::sidebar::activity_style;
use super::super::Superior;
use crate::agents::Launch;
use crate::control::MAX_PROMPT;
use crate::forge::dashboard::{self, Item, ItemState, Kind};
use crate::forge::secrets;
use crate::icons::provider_icon;
use crate::projects::{issue_task, ProjectIssue};
use crate::roles::{self, AgentRole};
use crate::terminal::Activity;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString, Window};

/// The prompt for `role`: the issue text is cut so the whole fits.
fn prompt(role: &AgentRole, all: &[AgentRole], profiles: &[crate::state::AgentProfile], repo: &str, item: &Item) -> String {
    let wrap = |task: &str| {
        if role.id == roles::ORCHESTRATOR {
            roles::orchestrator_prompt(role, all, profiles, task)
        } else {
            roles::role_prompt(role, task)
        }
    };
    let room = MAX_PROMPT.saturating_sub(wrap("").len());
    wrap(&issue_task(repo, item, room))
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
        cx.notify();
    }

    fn implement_issue(&mut self, issue: ProjectIssue, role: AgentRole, window: &mut Window, cx: &mut Context<Self>) {
        self.projects.menu = None;
        let profiles = self.state.profiles.clone();
        let chosen = self.projects.menu_profile.take();
        let profile = chosen
            .and_then(|id| profiles.iter().find(|p| p.id == id).cloned())
            .or_else(|| roles::profile_for(&role, &profiles).cloned());
        let (Some(profile), Some((integration, repo)), Some(target)) =
            (profile, self.active_forge(), self.state.active_target())
        else {
            self.notice = Some("Add an agent account in Settings → Agents, and open a linked workspace.".into());
            cx.notify();
            return;
        };
        let all = self.state.agent_roles.clone();
        let workspace = target.workspace.clone();
        let id = issue.id;
        let fetch = cx.background_executor().spawn(async move {
            let token = secrets::load(&integration.id)?;
            dashboard::issues_by_id(&integration, &token, &repo, &[id]).ok()?.pop().map(|item| (repo, item))
        });
        let repo = self.active_forge().map(|(_, r)| r).unwrap_or_default();
        cx.spawn_in(window, async move |this, cx| {
            // The cached title still makes a task when the forge cannot be read.
            let (repo, item) = fetch.await.unwrap_or_else(|| (repo, cached_item(&issue)));
            let text = prompt(&role, &all, &profiles, &repo, &item);
            let _ = this.update_in(cx, |this, window, cx| {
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
    }

    /// The role menu under an issue row.
    pub(super) fn render_implement_menu(&self, issue: &ProjectIssue, cx: &mut Context<Self>) -> AnyElement {
        let profiles = &self.state.profiles;
        let chip = |id: SharedString, label: String, provider: Option<crate::agents::Provider>, on: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap_1()
                .px_1p5()
                .py_0p5()
                .rounded_md()
                .border_1()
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
            .child(div().text_xs().text_color(theme::fg_muted()).child("Account"))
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
        let roles = self.state.agent_roles.iter().enumerate().map(|(ix, role)| {
            let account = chosen
                .as_ref()
                .and_then(|id| profiles.iter().find(|p| &p.id == id))
                .or_else(|| roles::profile_for(role, profiles));
            let (role_value, issue_value) = (role.clone(), issue.clone());
            div()
                .id(("implement-role", ix))
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .hover(|s| s.bg(theme::hover()))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.implement_issue(issue_value.clone(), role_value.clone(), window, cx)
                }))
                .child(div().w(px(110.0)).flex_none().font_weight(FontWeight::MEDIUM).child(role.name.clone()))
                .children(account.map(|p| provider_icon(p.provider, 12.0)))
                .child(div().flex_none().text_xs().text_color(theme::fg_dim()).child(account.map(|p| p.label()).unwrap_or_default()))
                .child(div().flex_1().min_w_0().truncate().text_xs().text_color(theme::fg_muted()).child(role.instructions.clone()))
        });
        let empty = if profiles.is_empty() {
            Some("Add an agent account in Settings → Agents.")
        } else if self.state.agent_roles.is_empty() {
            Some("Add a role in Settings → Agent roles.")
        } else {
            None
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .px_3()
            .py_2()
            .ml(px(28.0))
            .border_b_1()
            .border_color(theme::edge())
            .bg(theme::bar())
            .child(accounts)
            .children(empty.map(|text| div().text_xs().text_color(theme::fg_muted()).child(text)))
            .child(div().flex().flex_col().children(roles))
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
            let text = prompt(role, &all, &[], "a/b", &item);
            assert!(text.len() <= MAX_PROMPT, "{}", role.id);
            assert!(text.starts_with(role.instructions.as_str()));
            assert!(text.contains("Implement issue #7 of a/b: Login\nhttps://x/7"));
        }
    }
}
