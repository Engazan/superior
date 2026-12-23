//! Projects: ordered issue plans of the active workspace, with their
//! progress. The issues come from the workspace's forge repository.

mod agent;
mod picker;
mod detail;
mod implement;
mod rows;
mod transfer;
mod view;

pub(in crate::ui) use agent::IssueStart;
pub use picker::Picker;
pub use transfer::ImportForm;

use super::text_field::TextField;
use super::{AppMode, Superior};
use crate::forge::dashboard;
use crate::forge::secrets;
use crate::projects::{self, Project};
use crate::usage::now_ms;
use gpui::{Context, FocusHandle};
use std::collections::{HashMap, HashSet};

/// Where an issue's agent works.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// The workspace or worktree open in the sidebar.
    Current,
    /// A new worktree on the branch typed in the Implement panel. A
    /// worktree that has this branch already is used instead.
    NewWorktree,
    /// A worktree of the workspace, by id.
    Worktree(String),
}

pub struct ProjectsView {
    /// Id of the open project.
    pub selected: Option<String>,
    /// The "New project" field; also the name while renaming.
    pub name: TextField,
    pub name_focus: FocusHandle,
    /// The project whose name the field edits.
    pub renaming: Option<String>,
    pub name_error: Option<&'static str>,
    /// Project whose Delete was clicked once.
    pub confirm_delete: Option<String>,
    /// The colour swatches of the open project are visible.
    pub color_menu: bool,
    pub loading: bool,
    pub error: Option<String>,
    /// Seconds since the epoch of the last good answer.
    pub loaded_at: Option<i64>,
    /// Workspace of `loaded_at`.
    loaded_for: Option<String>,
    /// Issues that the forge did not find in the last load.
    pub missing: HashSet<u64>,
    request: u64,
    pub picker: Option<Picker>,
    pub import: Option<ImportForm>,
    /// Search text for the issues of the open project.
    pub search: TextField,
    pub search_focus: FocusHandle,
    /// Closed issues are hidden from the list.
    pub hide_done: bool,
    /// The "⋯" menu of the open project is open.
    pub more_menu: bool,
    /// What the last Export copied, shown in the header.
    pub exported: Option<String>,
    /// Issue whose Implement menu is open.
    pub menu: Option<u64>,
    /// Account picked in the Implement menu in place of the role's default.
    pub menu_profile: Option<String>,
    /// Where the Implement menu starts the agent.
    pub menu_place: Place,
    /// Branch of a new worktree, prefilled from the issue.
    pub menu_branch: TextField,
    pub menu_branch_focus: FocusHandle,
    pub menu_branch_error: Option<&'static str>,
    /// The role picked in the Implement panel.
    pub menu_role: Option<String>,
    /// Model for the agent; empty uses the CLI's default.
    pub menu_model: TextField,
    pub menu_model_focus: FocusHandle,
    /// Models to offer for the account of the Implement panel.
    pub menu_models: Vec<String>,
    /// (workspace, issue) → pane uuid of the agent started for the issue.
    pub agents: HashMap<(String, u64), String>,
}

impl ProjectsView {
    pub fn new(cx: &mut Context<Superior>) -> Self {
        Self {
            selected: None,
            name: TextField::default(),
            name_focus: cx.focus_handle(),
            renaming: None,
            name_error: None,
            confirm_delete: None,
            color_menu: false,
            loading: false,
            error: None,
            loaded_at: None,
            loaded_for: None,
            missing: HashSet::new(),
            request: 0,
            picker: None,
            import: None,
            exported: None,
            search: TextField::default(),
            search_focus: cx.focus_handle(),
            hide_done: false,
            more_menu: false,
            menu: None,
            menu_profile: None,
            menu_place: Place::Current,
            menu_branch: TextField::default(),
            menu_branch_focus: cx.focus_handle(),
            menu_branch_error: None,
            menu_role: None,
            menu_model: TextField::default(),
            menu_model_focus: cx.focus_handle(),
            menu_models: Vec::new(),
            agents: HashMap::new(),
        }
    }
}

impl Superior {
    /// Projects of the active workspace.
    pub fn active_projects(&self) -> &[Project] {
        self.state.active().map_or(&[], |ws| ws.projects.as_slice())
    }

    /// The open project: the selected one, else the first.
    pub fn open_project(&self) -> Option<&Project> {
        let list = self.active_projects();
        self.projects.selected.as_ref().and_then(|id| list.iter().find(|p| &p.id == id)).or_else(|| list.first())
    }

    /// Change a project of the active workspace and save the state.
    pub fn change_project(&mut self, id: &str, change: impl FnOnce(&mut Project), cx: &mut Context<Self>) {
        let Some(ws) = self.state.active_workspace.clone() else { return };
        let Some(project) = self.state.workspace_mut(&ws).and_then(|w| w.projects.iter_mut().find(|p| p.id == id)) else {
            return;
        };
        change(project);
        self.save();
        cx.notify();
    }

    /// Create a project, or rename one, from the name field.
    pub fn submit_project_name(&mut self, cx: &mut Context<Self>) {
        let Some(ws) = self.state.active_workspace.clone() else { return };
        let renaming = self.projects.renaming.clone();
        let others = self.active_projects().iter().filter(|p| Some(&p.id) != renaming.as_ref());
        let name = match projects::validate_name(&self.projects.name.text, others) {
            Ok(name) => name,
            Err(err) => {
                self.projects.name_error = Some(err);
                cx.notify();
                return;
            }
        };
        let Some(workspace) = self.state.workspace_mut(&ws) else { return };
        match renaming.and_then(|id| workspace.projects.iter_mut().find(|p| p.id == id)) {
            Some(project) => project.name = name,
            None => {
                let project = Project::new(name);
                self.projects.selected = Some(project.id.clone());
                workspace.projects.push(project);
            }
        }
        self.projects.name.text.clear();
        self.projects.name_error = None;
        self.projects.renaming = None;
        self.save();
        cx.notify();
    }

    pub fn start_rename(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(name) = self.active_projects().iter().find(|p| p.id == id).map(|p| p.name.clone()) else { return };
        self.projects.name.text = name;
        self.projects.renaming = Some(id.to_string());
        self.projects.name_error = None;
        cx.notify();
    }

    /// The first click arms the button, the second deletes the project.
    pub fn delete_project(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.projects.confirm_delete.as_deref() != Some(id) {
            self.projects.confirm_delete = Some(id.to_string());
            cx.notify();
            return;
        }
        let Some(ws) = self.state.active_workspace.clone() else { return };
        if let Some(workspace) = self.state.workspace_mut(&ws) {
            workspace.projects.retain(|p| p.id != id);
        }
        self.projects.confirm_delete = None;
        if self.projects.selected.as_deref() == Some(id) {
            self.projects.selected = None;
        }
        if self.projects.renaming.as_deref() == Some(id) {
            self.projects.renaming = None;
            self.projects.name.text.clear();
        }
        self.projects.picker = None;
        self.save();
        cx.notify();
    }

    pub fn select_project(&mut self, id: &str, cx: &mut Context<Self>) {
        self.projects.selected = Some(id.to_string());
        self.projects.confirm_delete = None;
        self.projects.picker = None;
        self.projects.menu = None;
        self.projects.color_menu = false;
        self.projects.import = None;
        self.projects.exported = None;
        self.projects.search.text.clear();
        self.projects.more_menu = false;
        cx.notify();
    }

    /// Read the state of every issue in the workspace's projects; `force`
    /// reads again for the same workspace.
    pub fn load_projects(&mut self, force: bool, cx: &mut Context<Self>) {
        if self.mode != AppMode::Projects && !force {
            return;
        }
        let Some((integration, full_name)) = self.active_forge() else { return };
        let Some(ws) = self.state.active_workspace.clone() else { return };
        if !force && self.projects.loaded_for.as_deref() == Some(ws.as_str()) {
            return;
        }
        if self.projects.loaded_for.as_deref() != Some(ws.as_str()) {
            self.projects.loaded_at = None;
            self.projects.missing.clear();
            self.projects.picker = None;
            self.projects.import = None;
            self.projects.exported = None;
            self.projects.confirm_delete = None;
            self.projects.menu = None;
        }
        let mut ids: Vec<u64> = self.active_projects().iter().flat_map(|p| p.issues.iter().map(|i| i.id)).collect();
        ids.sort_unstable();
        ids.dedup();
        if ids.is_empty() {
            self.projects.loaded_for = Some(ws);
            self.projects.loaded_at = Some(now_ms() / 1000);
            cx.notify();
            return;
        }
        self.projects.request += 1;
        let request = self.projects.request;
        self.projects.loading = true;
        self.projects.error = None;
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            let token = secrets::load(&integration.id)
                .ok_or_else(|| "The token is missing in the keychain. Add the integration again.".to_string())?;
            dashboard::issues_by_id(&integration, &token, &full_name, &ids).map(|items| (ids, items)).map_err(|e| e.to_string())
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.projects.request != request {
                    return;
                }
                this.projects.loading = false;
                match result {
                    Ok((ids, items)) => {
                        this.projects.missing = ids.into_iter().filter(|id| !items.iter().any(|i| i.id == *id)).collect();
                        this.projects.loaded_at = Some(now_ms() / 1000);
                        this.projects.loaded_for = Some(ws.clone());
                        let changed = this
                            .state
                            .workspace_mut(&ws)
                            .map(|w| w.projects.iter_mut().fold(false, |acc, p| p.apply(&items) | acc))
                            .unwrap_or(false);
                        if changed {
                            this.save();
                        }
                    }
                    Err(err) => this.projects.error = Some(err),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
