//! Projects (issue plans) on a paired phone: the list with progress, the
//! agent roles, starting an agent on an issue, and editing the issue list.

use super::super::projects::{IssueStart, Place};
use super::super::Superior;
use super::phone::{agent_state_name, Mutated};
use crate::forge::dashboard::{self, Filter, Item, ItemState, Kind, Pipeline};
use crate::forge::secrets;
use crate::projects::{issue_branch, Project, ProjectIssue};
use gpui::Context;
use serde_json::{json, Value};

/// Longest issue title and URL a phone may send.
const MAX_TITLE: usize = 300;
const MAX_URL: usize = 2048;

fn field<'a>(msg: &'a Value, key: &str) -> Result<&'a str, String> {
    msg[key].as_str().filter(|s| !s.is_empty() && s.len() <= 200).ok_or_else(|| format!("invalid_{key}"))
}

fn number(msg: &Value, key: &str) -> Result<u64, String> {
    msg[key].as_u64().ok_or_else(|| format!("invalid_{key}"))
}

/// Most items a `forge.items` answer has.
const MAX_ITEMS: usize = 100;

/// A pull request or issue as the phone shows it.
pub(super) fn phone_item(item: &Item) -> Value {
    let state = match item.state {
        ItemState::Open => "open",
        ItemState::Closed => "closed",
        ItemState::Merged => "merged",
    };
    let pipeline = item.pipeline.map(|p| match p {
        Pipeline::Passed => "passed",
        Pipeline::Failed => "failed",
        Pipeline::Running => "running",
    });
    let labels: Vec<Value> = item
        .labels
        .iter()
        .take(6)
        .map(|l| json!({ "name": l.name, "color": l.color.map(|c| format!("#{c:06x}")) }))
        .collect();
    json!({
        "id": item.id, "title": item.title, "state": state, "url": item.url, "author": item.author,
        "labels": labels, "comments": item.comments, "draft": item.draft, "pipeline": pipeline,
        "updatedAt": item.updated_at.map(|s| s * 1000),
    })
}

/// An issue the phone sends to add to a project.
pub(super) fn phone_issue(msg: &Value) -> Result<ProjectIssue, String> {
    let id = number(msg, "issueId")?;
    let title = msg["title"].as_str().unwrap_or("").trim();
    let url = msg["url"].as_str().unwrap_or("");
    if title.len() > MAX_TITLE || url.len() > MAX_URL || !(url.is_empty() || url.starts_with("https://") || url.starts_with("http://")) {
        return Err("invalid_issue".into());
    }
    Ok(ProjectIssue { id, title: title.to_string(), url: url.to_string(), closed: false })
}

impl Superior {
    /// One workspace's projects as the phone shows them.
    fn plans_row(&self, ws: &crate::state::Workspace, cx: &gpui::App) -> Value {
        let agent = |issue: u64| {
            let uuid = self.projects.agents.get(&(ws.id.clone(), issue))?;
            let session = self.panes.values().flat_map(|p| p.sessions.iter()).find(|s| &s.uuid == uuid)?;
            Some(json!({ "sessionId": uuid, "state": agent_state_name(session.activity(cx)) }))
        };
        let projects: Vec<Value> = ws
            .projects
            .iter()
            .map(|p: &Project| {
                let (closed, total) = p.progress();
                let issues: Vec<Value> = p
                    .issues
                    .iter()
                    .map(|i| json!({ "id": i.id, "title": i.title, "url": i.url, "closed": i.closed, "agent": agent(i.id) }))
                    .collect();
                json!({ "id": p.id, "name": p.name, "color": p.color.map(|c| c.hex()), "closed": closed, "total": total, "issues": issues })
            })
            .collect();
        json!({ "workspaceId": ws.id, "name": ws.name, "linked": self.forge_for(&ws.id).is_some(), "projects": projects })
    }

    fn plans_body(&self, only: Option<&str>, cx: &gpui::App) -> Value {
        let list: Vec<Value> = self
            .state
            .workspaces
            .iter()
            .filter(|w| only.is_none_or(|id| w.id == id))
            .filter(|w| !w.projects.is_empty() || self.forge_for(&w.id).is_some())
            .map(|w| self.plans_row(w, cx))
            .collect();
        json!({ "type": "plans", "list": list })
    }

    /// `plans.get {workspaceId?, force?}`; `force` reads the issues from the forge first.
    pub(super) fn phone_plans(&mut self, device: &str, msg: &Value, cx: &mut Context<Self>) -> Result<Option<Value>, String> {
        let only = msg["workspaceId"].as_str().map(str::to_string);
        if msg["force"] != json!(true) {
            return Ok(Some(self.plans_body(only.as_deref(), cx)));
        }
        let jobs: Vec<_> = self
            .state
            .workspaces
            .iter()
            .filter(|w| only.as_deref().is_none_or(|id| w.id == id))
            .filter_map(|w| {
                let mut ids: Vec<u64> = w.projects.iter().flat_map(|p| p.issues.iter().map(|i| i.id)).collect();
                ids.sort_unstable();
                ids.dedup();
                let (integration, repo) = self.forge_for(&w.id)?;
                (!ids.is_empty()).then(|| (w.id.clone(), integration, repo, ids))
            })
            .collect();
        let task = cx.background_executor().spawn(async move {
            jobs.into_iter()
                .filter_map(|(ws, integration, repo, ids)| {
                    let token = secrets::load(&integration.id)?;
                    Some((ws, dashboard::issues_by_id(&integration, &token, &repo, &ids).ok()?))
                })
                .collect::<Vec<_>>()
        });
        let device = device.to_string();
        let request = msg["requestId"].as_str().map(str::to_string);
        cx.spawn(async move |this, cx| {
            let read = task.await;
            let _ = this.update(cx, |this, cx| {
                let mut changed = false;
                for (ws, items) in read {
                    if let Some(w) = this.state.workspace_mut(&ws) {
                        changed |= w.projects.iter_mut().fold(false, |acc, p| p.apply(&items) | acc);
                    }
                }
                if changed {
                    this.save();
                    cx.notify();
                }
                let body = this.plans_body(only.as_deref(), cx);
                this.send_reply(&device, request, Ok(body));
            });
        })
        .detach();
        Ok(None)
    }

    /// `forge.items {workspaceId, kind, openOnly, mine}`: PRs or issues, read now.
    pub(super) fn phone_forge_items(&mut self, device: &str, msg: &Value, cx: &mut Context<Self>) -> Result<Option<Value>, String> {
        let (integration, repo) = self.forge_for(field(msg, "workspaceId")?).ok_or("no_forge")?;
        let kind = match msg["kind"].as_str() {
            Some("pr") => Kind::Merge,
            Some("issue") => Kind::Issue,
            _ => return Err("invalid_kind".into()),
        };
        let filter = Filter { kind, open_only: msg["openOnly"] != json!(false), mine: msg["mine"] == json!(true) };
        let task = cx.background_executor().spawn(async move {
            let token = secrets::load(&integration.id).ok_or("no_token")?;
            let list = dashboard::list(&integration, &token, &repo, filter).map_err(|e| e.to_string())?;
            let items: Vec<Value> = list.items.iter().take(MAX_ITEMS).map(phone_item).collect();
            Ok(json!({ "type": "forge.items", "repo": repo, "items": items, "more": list.truncated || list.items.len() > MAX_ITEMS }))
        });
        self.reply_later(device, msg, task, cx);
        Ok(None)
    }

    pub(super) fn phone_roles(&self) -> Value {
        let roles: Vec<Value> = self.state.agent_roles.iter().map(|r| json!({ "id": r.id, "name": r.name, "profile": r.profile })).collect();
        let profiles: Vec<Value> = self
            .state
            .profiles
            .iter()
            .map(|p| json!({ "id": p.id, "name": p.label(), "provider": p.provider.key() }))
            .collect();
        json!({ "type": "roles", "list": roles, "profiles": profiles })
    }

    /// Project edits and Implement; `None` when `kind` is not one.
    pub(super) fn plan_mutation(&mut self, device: &str, request: &str, msg: &Value, cx: &mut Context<Self>) -> Option<Mutated> {
        let kind = msg["type"].as_str().unwrap_or("");
        if kind == "issues.implement" {
            return Some(self.phone_implement(device, request, msg, cx));
        }
        if !matches!(kind, "plans.issues.add" | "plans.issues.remove" | "plans.issues.move") {
            return None;
        }
        let result = (|| {
            let ws = field(msg, "workspaceId")?;
            let id = field(msg, "projectId")?;
            let project = self.state.workspace_mut(ws).and_then(|w| w.projects.iter_mut().find(|p| p.id == id)).ok_or("not_found")?;
            match kind {
                "plans.issues.add" => {
                    if !project.add_issue(phone_issue(msg)?) {
                        return Err("issue_not_added".to_string());
                    }
                }
                "plans.issues.remove" => project.remove_issue(number(msg, "issueId")?),
                _ => project.move_issue(number(msg, "issueId")?, number(msg, "onto")?),
            }
            Ok(json!({}))
        })();
        if result.is_ok() {
            self.save();
            cx.notify();
        }
        Some(Mutated::Done(result))
    }

    /// `issues.implement`: the agent starts in the background; the result is its pane.
    fn phone_implement(&mut self, device: &str, request: &str, msg: &Value, cx: &mut Context<Self>) -> Mutated {
        let start = (|| {
            let workspace = field(msg, "workspaceId")?.to_string();
            let (project, issue) = (field(msg, "projectId")?, number(msg, "issueId")?);
            let ws = self.state.workspace(&workspace).ok_or("not_found")?;
            let issue = ws.projects.iter().find(|p| p.id == project).and_then(|p| p.issues.iter().find(|i| i.id == issue)).ok_or("not_found")?.clone();
            let role = self.state.agent_roles.iter().find(|r| Some(r.id.as_str()) == msg["roleId"].as_str()).ok_or("invalid_role")?.clone();
            let profile = msg["profileId"].as_str().map(str::to_string);
            if profile.as_ref().is_some_and(|id| !self.state.profiles.iter().any(|p| &p.id == id)) {
                return Err("invalid_profile".to_string());
            }
            let own = msg["worktree"] == json!(true);
            let branch = msg["branch"].as_str().map(str::trim).filter(|b| !b.is_empty()).map(str::to_string).unwrap_or_else(|| issue_branch(issue.id, &issue.title));
            let place = if own { Place::NewWorktree } else { Place::Current };
            Ok(IssueStart { workspace, issue, role, profile, place, branch, model: None })
        })();
        let start = match start {
            Ok(start) => start,
            Err(code) => return Mutated::Done(Err(code)),
        };
        let (device, request) = (device.to_string(), request.to_string());
        self.start_issue_agent(start, None, cx, move |this, result, _| {
            this.finish_operation(&device, &request, result.map(|uuid| json!({ "sessionId": uuid })));
        });
        Mutated::Running
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_items_have_plain_fields() {
        let item = Item {
            id: 7, kind: Kind::Merge, title: "Add login".into(), state: ItemState::Merged, url: "https://g/7".into(),
            created_at: None, updated_at: Some(10), author: "ana".into(), assignees: Vec::new(),
            labels: vec![dashboard::Label { name: "bug".into(), color: Some(0xd73a4a) }],
            comments: Some(2), draft: false, pipeline: Some(Pipeline::Failed), conflicts: None,
            source_branch: None, target_branch: None, body: String::new(),
        };
        let v = phone_item(&item);
        assert_eq!((v["state"].as_str(), v["pipeline"].as_str(), v["updatedAt"].as_i64()), (Some("merged"), Some("failed"), Some(10_000)));
        assert_eq!(v["labels"][0], json!({ "name": "bug", "color": "#d73a4a" }));
    }

    #[test]
    fn phone_issues_are_checked() {
        let ok = phone_issue(&json!({ "issueId": 12, "title": " Fix login ", "url": "https://git.example/i/12" })).unwrap();
        assert_eq!((ok.id, ok.title.as_str(), ok.closed), (12, "Fix login", false));
        assert!(phone_issue(&json!({ "title": "x" })).is_err());
        assert!(phone_issue(&json!({ "issueId": 1, "url": "javascript:alert(1)" })).is_err());
        assert!(phone_issue(&json!({ "issueId": 1, "title": "x".repeat(301) })).is_err());
    }
}
