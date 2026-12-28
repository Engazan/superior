//! Implement an issue with an agent: pick a role (and, if needed, another
//! account). The app starts the agent in the active target and sends the
//! role's instructions with the issue as the task.

use super::super::sidebar::activity_style;
use super::super::Superior;
use super::super::tab_place::TabPlace;
use super::Place;
use crate::git::{self, WorktreeBranch};
use crate::state::Target;
use std::path::{Path, PathBuf};
use crate::agents::{self, Launch, Provider};
use crate::state::AgentProfile;
use crate::control::MAX_PROMPT;
use crate::forge::dashboard::{self, Item, ItemState, Kind};
use crate::forge::secrets;
use crate::projects::{issue_branch, issue_task, ProjectIssue};
use crate::roles::{self, AgentRole};
use crate::terminal::Activity;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, Window};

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
    // Room for the notes request of the usage limit rule.
    let room = MAX_PROMPT.saturating_sub(wrap("").len() + 512);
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

/// What to start for an issue, from the Implement panel or a phone.
pub(in crate::ui) struct IssueStart {
    pub workspace: String,
    pub issue: ProjectIssue,
    pub role: AgentRole,
    /// Account id in place of the role's default.
    pub profile: Option<String>,
    pub place: Place,
    /// Branch for `Place::NewWorktree`.
    pub branch: String,
    /// Model in place of the CLI's default.
    pub model: Option<String>,
}

/// The name of an issue's tab, such as `#12 Fix the login`.
fn tab_name(id: u64, title: &str) -> String {
    const MAX: usize = 24;
    let title = title.trim();
    if title.chars().count() <= MAX {
        return format!("#{id} {title}").trim_end().to_string();
    }
    let short: String = title.chars().take(MAX - 1).collect();
    format!("#{id} {}…", short.trim_end())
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
        self.projects.menu_branch_error = None;
        let roles = &self.state.agent_roles;
        self.projects.menu_role =
            roles.iter().find(|r| r.id == roles::ORCHESTRATOR).or_else(|| roles.first()).map(|r| r.id.clone());
        let title = self.open_project().and_then(|p| p.issues.iter().find(|i| i.id == issue)).map(|i| i.title.clone());
        self.projects.menu_branch.text = issue_branch(issue, &title.unwrap_or_default());
        self.projects.menu_model = Default::default();
        self.implement_account_changed(None);
        cx.notify();
    }

    /// The account the Implement panel starts: the picked one, else the role's.
    pub(super) fn implement_account(&self) -> Option<&AgentProfile> {
        let profiles = &self.state.profiles;
        if let Some(id) = &self.projects.menu_profile {
            return profiles.iter().find(|p| &p.id == id);
        }
        let role = self.projects.menu_role.as_ref().and_then(|id| self.state.agent_roles.iter().find(|r| &r.id == id))?;
        roles::profile_for(role, profiles)
    }

    /// After a new account or role: load its models, and forget a model
    /// typed for another CLI (`before` is the provider it was for).
    pub(super) fn implement_account_changed(&mut self, before: Option<Provider>) {
        let account = self.implement_account().cloned();
        if before.is_some() && account.as_ref().map(|a| a.provider) != before {
            self.projects.menu_model = Default::default();
        }
        self.projects.menu_models = account.as_ref().map(agents::model_suggestions).unwrap_or_default();
    }

    pub(super) fn implement_model_key(&mut self, event: &gpui::KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.projects.menu_model.key(&event.keystroke, cx) {
            cx.stop_propagation();
            cx.notify();
        }
    }

    pub(super) fn implement_branch_key(&mut self, event: &gpui::KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if !self.projects.menu_branch.key(k, cx) {
            return;
        }
        self.projects.menu_branch_error = None;
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn implement_issue(&mut self, issue: ProjectIssue, role: AgentRole, window: &mut Window, cx: &mut Context<Self>) {
        let branch = self.projects.menu_branch.text.trim().to_string();
        if self.projects.menu_place == Place::NewWorktree && !git::valid_branch(&branch) {
            self.projects.menu_branch_error = Some("Enter a valid branch name, for example issue-12-login.");
            cx.notify();
            return;
        }
        self.projects.menu = None;
        let place = std::mem::replace(&mut self.projects.menu_place, Place::Current);
        let Some(active) = self.state.active_target() else { return };
        let model = Some(self.projects.menu_model.text.trim().to_string()).filter(|m| !m.is_empty());
        let start =
            IssueStart { workspace: active.workspace.clone(), issue, role, profile: self.projects.menu_profile.take(), place, branch, model };
        let window = window.window_handle();
        self.start_issue_agent(start, Some(active), cx, move |this, result, cx| {
            match result {
                Ok(uuid) => {
                    // Focus needs the window: after this update ends.
                    let entity = cx.weak_entity();
                    cx.defer(move |cx| {
                        let _ = window.update(cx, |_, window, cx| {
                            let _ = entity.update(cx, |this, cx| this.focus_agent(&uuid, window, cx));
                        });
                    });
                }
                Err(err) => this.notice = Some(err),
            }
        });
    }

    /// Start `start.role` on an issue and send it the task. `current` is
    /// the target for `Place::Current`. `done` gets the pane's uuid.
    pub(in crate::ui) fn start_issue_agent(
        &mut self,
        start: IssueStart,
        current: Option<Target>,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Result<String, String>, &mut Context<Self>) + 'static,
    ) {
        let IssueStart { workspace, issue, role, profile: chosen, place, branch, model } = start;
        let profiles = self.state.profiles.clone();
        let profile = chosen
            .and_then(|id| profiles.iter().find(|p| p.id == id).cloned())
            .or_else(|| roles::profile_for(&role, &profiles).cloned())
            .map(|profile| AgentProfile { model: model.filter(|m| agents::valid_model(m)), ..profile });
        let (Some(profile), Some((integration, repo)), Some(ws)) =
            (profile, self.forge_for(&workspace), self.state.workspace(&workspace))
        else {
            return done(self, Err("Add an agent account in Settings → Agents, and open a linked workspace.".into()), cx);
        };
        let default = Target { workspace: workspace.clone(), worktree: None };
        let current = current.filter(|t| t.workspace == workspace).unwrap_or(default);
        let worktree = |id: &str| Target { workspace: workspace.clone(), worktree: Some(id.to_string()) };
        // Some(target) runs there; None makes the issue's worktree first.
        let (target, create) = match place {
            Place::Current => (Some(current), None),
            Place::Worktree(id) if ws.worktrees.iter().any(|w| w.id == id) => (Some(worktree(&id)), None),
            Place::Worktree(_) => (Some(current), None),
            Place::NewWorktree => {
                if !git::valid_branch(&branch) {
                    return done(self, Err("Enter a valid branch name, for example issue-12-login.".into()), cx);
                }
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
        cx.spawn(async move |this, cx| {
            let (repo, item, made) = fetch.await;
            // The cached title still makes a task when the forge cannot be read.
            let item = item.unwrap_or_else(|| cached_item(&issue));
            let text = prompt(&role, &all, &profiles, Some(&own), &repo, &item);
            let item_title = item.title.clone();
            let _ = this.update(cx, |this, cx| {
                let target = match (target, made) {
                    (Some(target), _) => Ok(target),
                    (None, Some(Ok((branch, dir)))) => {
                        let target = this.state.add_worktree(&workspace, branch, dir);
                        this.refresh_branches();
                        target.ok_or_else(|| "The workspace is gone.".to_string())
                    }
                    (None, Some(Err(err))) => Err(format!("Cannot create the worktree: {err}")),
                    (None, None) => Err("The workspace is gone.".to_string()),
                };
                // The issue's agents get their own tab, so open terminals stay as they are.
                let started = target.and_then(|target| this.launch_in(target, Launch::Agent(profile), TabPlace::New(tab_name(id, &item_title)), cx));
                let result = started.map(|(uuid, _)| {
                    this.notice = None;
                    this.projects.agents.insert((workspace, id), uuid.clone());
                    let text = text + &this.notes_request(&uuid);
                    this.submit_when_ready(uuid.clone(), text, cx);
                    uuid
                });
                done(this, result, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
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
    fn issue_tabs_have_short_names() {
        assert_eq!(tab_name(12, "Login"), "#12 Login");
        assert_eq!(tab_name(7, " "), "#7");
        assert_eq!(tab_name(1280, "Horná lišta: prepínač obchodu, hľadanie"), "#1280 Horná lišta: prepínač o…");
    }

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
