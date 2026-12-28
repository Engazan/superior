//! Phone edits of profiles, workspaces ("projects" on the phone) and
//! worktrees, and the branch list and removal preview the phone shows first.

use super::super::Superior;
use super::phone::Mutated;
use crate::git::{self, WorktreeBranch};
use crate::state::Target;
use gpui::Context;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Branch names per `branches.list` page.
const BRANCH_PAGE: usize = 200;

fn text<'a>(msg: &'a Value, key: &str) -> Result<&'a str, String> {
    msg[key].as_str().ok_or_else(|| format!("invalid_{key}"))
}

fn confirmed(msg: &Value) -> Result<(), String> {
    if msg["confirmed"] == json!(true) { Ok(()) } else { Err("not_confirmed".into()) }
}

/// One page of branch names that a new worktree can check out.
pub(super) fn branch_page(branches: &[git::BranchInfo], offset: usize) -> Value {
    let free: Vec<&str> = branches.iter().filter(|b| !b.checked_out).map(|b| b.name.as_str()).collect();
    let end = (offset + BRANCH_PAGE).min(free.len());
    let list = &free[offset.min(end)..end];
    json!({ "type": "branches", "list": list, "nextOffset": (end < free.len()).then_some(end) })
}

/// The worktree to create from the phone's fields.
fn worktree_branch(repo: &Path, branch: &str, create: bool) -> Result<WorktreeBranch, String> {
    if create {
        if !git::valid_branch(branch) {
            return Err("invalid_branch".into());
        }
        return Ok(WorktreeBranch::New { name: branch.to_string(), base: None });
    }
    let found = git::list_branch_bases(repo)?.into_iter().find(|b| b.name == branch && !b.checked_out);
    found.map(WorktreeBranch::Existing).ok_or_else(|| "branch_not_found".into())
}

impl Superior {
    fn workspace_by_path(&self, path: &str) -> Result<String, String> {
        let path = PathBuf::from(path);
        let canonical = path.canonicalize().unwrap_or(path);
        self.state.workspaces.iter().find(|w| w.path == canonical).map(|w| w.id.clone()).ok_or_else(|| "not_found".into())
    }

    fn sessions_where(&self, matches: impl Fn(&Target) -> bool) -> usize {
        self.panes.iter().filter(|(t, _)| matches(t)).map(|(_, p)| p.sessions.len()).sum()
    }

    /// A profile, workspace or worktree edit; `None` when `kind` is not one.
    pub(super) fn manage(&mut self, device: &str, request: &str, msg: &Value, cx: &mut Context<Self>) -> Option<Mutated> {
        let kind = msg["type"].as_str().unwrap_or("");
        let done = |result: Result<Value, String>| Some(Mutated::Done(result));
        let result = match kind {
            "profiles.create" => text(msg, "name").and_then(|name| self.state.new_profile(name)).map(|id| json!({ "profileId": id })),
            "profiles.rename" => text(msg, "id").and_then(|id| self.state.rename_profile(id, text(msg, "name")?)).map(|_| json!({})),
            "profiles.color" => text(msg, "id").and_then(|id| self.state.set_color(id, msg["color"].as_str())).map(|_| json!({})),
            "profiles.remove" => confirmed(msg).and_then(|_| self.phone_remove_profile(text(msg, "id")?, cx)),
            "projects.add" => self.phone_add_project(msg, cx),
            "projects.update" => self.phone_update_project(msg),
            "projects.remove" => confirmed(msg).and_then(|_| self.phone_remove_project(text(msg, "path")?, cx)),
            "worktrees.create" => return Some(self.phone_create_worktree(device, request, msg, cx)),
            "workspaces.remove" => return Some(self.phone_remove_worktree(device, request, msg, cx)),
            _ => return None,
        };
        if result.is_ok() {
            self.save();
            cx.notify();
        }
        done(result)
    }

    fn phone_remove_profile(&mut self, id: &str, cx: &mut Context<Self>) -> Result<Value, String> {
        if !self.state.workspace_profiles.iter().any(|p| p.id == id) {
            return Err("not_found".into());
        }
        if self.state.workspace_profiles.len() < 2 {
            return Err("last_profile".into());
        }
        let orphans = self.state.delete_profile(id);
        if !orphans.is_empty() {
            self.stop_terminals(|target| orphans.contains(&target.workspace), cx);
        }
        self.refresh_branches();
        Ok(json!({}))
    }

    fn phone_add_project(&mut self, msg: &Value, cx: &mut Context<Self>) -> Result<Value, String> {
        let profile = text(msg, "profileId")?;
        if !self.state.workspace_profiles.iter().any(|p| p.id == profile) {
            return Err("not_found".into());
        }
        let id = self.state.workspace_for(Path::new(text(msg, "path")?)).map_err(|_| "not_a_folder".to_string())?;
        self.state.attach_to(profile, &id)?;
        self.sync_worktrees(&id, cx);
        Ok(json!({ "workspaceId": id }))
    }

    fn phone_update_project(&mut self, msg: &Value) -> Result<Value, String> {
        let id = self.workspace_by_path(text(msg, "path")?)?;
        if let Some(name) = msg["name"].as_str() {
            self.state.rename_workspace(&id, name);
        }
        if msg.get("color").is_some() {
            self.state.set_color(&id, msg["color"].as_str())?;
        }
        Ok(json!({}))
    }

    fn phone_remove_project(&mut self, path: &str, cx: &mut Context<Self>) -> Result<Value, String> {
        let id = self.workspace_by_path(path)?;
        let image = self.state.workspace(&id).and_then(|w| w.image.clone());
        self.stop_terminals(|target| target.workspace == id, cx);
        self.state.forget_workspace(&id);
        self.forget_intelligence(&id);
        if let Some(image) = image {
            crate::workspace_image::discard(&image);
        }
        self.refresh_branches();
        Ok(json!({}))
    }

    /// `git worktree add` runs in the background; the phone polls the operation.
    fn phone_create_worktree(&mut self, device: &str, request: &str, msg: &Value, cx: &mut Context<Self>) -> Mutated {
        let fields = (|| {
            let workspace = self.workspace_by_path(text(msg, "path")?)?;
            let repo = self.state.workspace(&workspace).map(|w| w.path.clone()).ok_or("not_found")?;
            let branch = text(msg, "branch")?.trim().to_string();
            Ok::<_, String>((workspace, repo, branch, msg["createBranch"] == json!(true)))
        })();
        let (workspace, repo, branch, create) = match fields {
            Ok(fields) => fields,
            Err(code) => return Mutated::Done(Err(code)),
        };
        let task = cx.background_executor().spawn(async move {
            let branch = worktree_branch(&repo, &branch, create)?;
            let name = branch.local_name().to_string();
            git::add_worktree(&repo, &branch).map(|path| (name, path))
        });
        let (device, request) = (device.to_string(), request.to_string());
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let result = result.and_then(|(name, path)| {
                    let target = this.state.add_worktree(&workspace, name, path).ok_or("not_found")?;
                    this.save();
                    this.refresh_branches();
                    Ok(json!({ "workspaceId": target.worktree }))
                });
                this.finish_operation(&device, &request, result);
                cx.notify();
            });
        })
        .detach();
        Mutated::Running
    }

    /// `git worktree remove`; without `force` a worktree with changes stays.
    fn phone_remove_worktree(&mut self, device: &str, request: &str, msg: &Value, cx: &mut Context<Self>) -> Mutated {
        let found = confirmed(msg).and_then(|_| {
            let id = text(msg, "id")?;
            let ws = self.state.workspaces.iter().find(|w| w.worktrees.iter().any(|t| t.id == id));
            let ws = ws.ok_or_else(|| if self.state.workspace(id).is_some() { "cannot_remove_default" } else { "not_found" })?;
            let wt = ws.worktrees.iter().find(|t| t.id == id).ok_or("not_found")?;
            Ok((Target { workspace: ws.id.clone(), worktree: Some(id.to_string()) }, ws.path.clone(), wt.path.clone()))
        });
        let (target, repo, path) = match found {
            Ok(found) => found,
            Err(code) => return Mutated::Done(Err(code.to_string())),
        };
        let force = msg["force"] == json!(true);
        let task = cx.background_executor().spawn(async move { git::remove_worktree(&repo, &path, force) });
        let (device, request) = (device.to_string(), request.to_string());
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let result = match result {
                    Ok(()) => {
                        this.stop_terminals(|t| *t == target, cx);
                        if let Some(worktree) = &target.worktree {
                            this.state.remove_worktree(&target.workspace, worktree);
                        }
                        this.save();
                        this.refresh_branches();
                        Ok(json!({}))
                    }
                    Err(git::RemoveWorktreeError::Changes) => Err("dirty_worktree".to_string()),
                    Err(git::RemoveWorktreeError::Containers(projects)) => Err(format!(
                        "Docker containers run from this worktree ({}). Stop them in Superior on the computer first.",
                        projects.join(", ")
                    )),
                    Err(git::RemoveWorktreeError::Failed(err)) => Err(err),
                };
                this.finish_operation(&device, &request, result);
                cx.notify();
            });
        })
        .detach();
        Mutated::Running
    }

    /// `branches.list {path, offset}`, read in the background.
    pub(super) fn phone_branches(&mut self, device: &str, msg: &Value, cx: &mut Context<Self>) -> Result<Option<Value>, String> {
        let id = self.workspace_by_path(text(msg, "path")?)?;
        let repo = self.state.workspace(&id).map(|w| w.path.clone()).ok_or("not_found")?;
        let offset = msg["offset"].as_u64().unwrap_or(0) as usize;
        let task = cx.background_executor().spawn(async move { git::list_branch_bases(&repo).map(|b| branch_page(&b, offset)) });
        self.reply_later(device, msg, task, cx);
        Ok(None)
    }

    /// `removal.preview {target}`: what a removal closes or loses.
    pub(super) fn phone_removal_preview(&mut self, device: &str, msg: &Value, cx: &mut Context<Self>) -> Result<Option<Value>, String> {
        let target = &msg["target"];
        let preview = |sessions: usize, workspaces: usize| json!({ "type": "removal", "sessionCount": sessions, "workspaceCount": workspaces, "dirty": false, "worktrees": [] });
        match target["type"].as_str() {
            Some("profiles.remove") => {
                let id = text(target, "id")?;
                let profile = self.state.workspace_profiles.iter().find(|p| p.id == id).ok_or("not_found")?;
                let others: Vec<&String> = self.state.workspace_profiles.iter().filter(|p| p.id != id).flat_map(|p| &p.workspaces).collect();
                let orphans: Vec<String> = profile.workspaces.iter().filter(|w| !others.contains(w)).cloned().collect();
                Ok(Some(preview(self.sessions_where(|t| orphans.contains(&t.workspace)), profile.workspaces.len())))
            }
            Some("projects.remove") => {
                let id = self.workspace_by_path(text(target, "path")?)?;
                let worktrees = self.state.workspace(&id).map_or(0, |w| w.worktrees.len());
                Ok(Some(preview(self.sessions_where(|t| t.workspace == id), worktrees + 1)))
            }
            Some("workspaces.remove") => {
                let id = text(target, "id")?.to_string();
                let ws = self.state.workspaces.iter().find(|w| w.worktrees.iter().any(|t| t.id == id)).ok_or("cannot_remove_default")?;
                let wt = ws.worktrees.iter().find(|t| t.id == id).ok_or("not_found")?;
                let (path, name) = (wt.path.clone(), wt.branch.clone());
                let sessions = self.sessions_where(|t| t.worktree.as_deref() == Some(id.as_str()));
                let task = cx.background_executor().spawn(async move {
                    let dirty = crate::gitdata::status(&path).map(|c| !c.is_empty()).unwrap_or(false);
                    let worktrees: Vec<Value> = if dirty { vec![json!({ "name": name })] } else { Vec::new() };
                    Ok(json!({ "type": "removal", "sessionCount": sessions, "workspaceCount": 1, "dirty": dirty, "worktrees": worktrees }))
                });
                self.reply_later(device, msg, task, cx);
                Ok(None)
            }
            _ => Err("invalid_request".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn branch(name: &str, checked_out: bool) -> git::BranchInfo {
        git::BranchInfo { name: name.into(), current: false, remote: false, checked_out }
    }

    #[test]
    fn branch_pages_skip_checked_out_branches() {
        let list = vec![branch("main", true), branch("feat/a", false), branch("feat/b", false)];
        assert_eq!(branch_page(&list, 0), json!({ "type": "branches", "list": ["feat/a", "feat/b"], "nextOffset": null }));
        let many: Vec<_> = (0..250).map(|i| branch(&format!("b{i}"), false)).collect();
        let first = branch_page(&many, 0);
        assert_eq!((first["list"].as_array().unwrap().len(), &first["nextOffset"]), (200, &json!(200)));
        assert_eq!(branch_page(&many, 200)["list"].as_array().unwrap().len(), 50);
    }

    #[test]
    fn removal_needs_confirmation() {
        assert!(confirmed(&json!({ "confirmed": true })).is_ok());
        assert!(confirmed(&json!({ "confirmed": "yes" })).is_err());
        assert!(confirmed(&json!({})).is_err());
    }
}
