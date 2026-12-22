//! Workspace profiles: named sets of workspaces shown in the sidebar.
//! A workspace (with its worktrees and terminals) may be in several profiles.

use crate::state::{new_id, AppState, Workspace};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorkspaceProfile {
    pub id: String,
    pub name: String,
    /// Workspace ids, in sidebar order.
    #[serde(default)]
    pub workspaces: Vec<String>,
    /// Selection restored when the profile becomes active again.
    #[serde(default)]
    pub active_workspace: Option<String>,
    #[serde(default)]
    pub active_worktree: Option<String>,
    /// `#rrggbb` chosen on a paired phone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

impl AppState {
    /// Seed a "Default" profile with every workspace; drop dangling ids.
    pub(crate) fn normalize_profiles(&mut self) {
        if self.workspace_profiles.is_empty() {
            self.workspace_profiles.push(WorkspaceProfile {
                id: new_id(),
                name: "Default".into(),
                workspaces: self.workspaces.iter().map(|w| w.id.clone()).collect(),
                active_workspace: None,
                active_worktree: None,
                color: None,
            });
        }
        let known: Vec<String> = self.workspaces.iter().map(|w| w.id.clone()).collect();
        for profile in &mut self.workspace_profiles {
            profile.workspaces.retain(|id| known.contains(id));
            profile.workspaces.dedup();
        }
        let active_ok = self
            .active_profile
            .as_ref()
            .is_some_and(|id| self.workspace_profiles.iter().any(|p| &p.id == id));
        if !active_ok {
            self.active_profile = self.workspace_profiles.first().map(|p| p.id.clone());
        }
    }

    pub fn active_profile(&self) -> Option<&WorkspaceProfile> {
        let id = self.active_profile.as_deref()?;
        self.workspace_profiles.iter().find(|p| p.id == id)
    }

    fn active_profile_mut(&mut self) -> Option<&mut WorkspaceProfile> {
        let id = self.active_profile.clone()?;
        self.workspace_profiles.iter_mut().find(|p| p.id == id)
    }

    /// Workspace ids of the active profile.
    pub fn visible_ids(&self) -> Vec<String> {
        self.active_profile().map(|p| p.workspaces.clone()).unwrap_or_default()
    }

    /// Workspaces of the active profile, in sidebar order.
    pub fn visible_workspaces(&self) -> Vec<Workspace> {
        self.visible_ids().iter().filter_map(|id| self.workspace(id).cloned()).collect()
    }

    pub(crate) fn attach_to_profile(&mut self, workspace: &str) {
        if let Some(profile) = self.active_profile_mut() {
            if !profile.workspaces.iter().any(|w| w == workspace) {
                profile.workspaces.push(workspace.to_string());
            }
        }
    }

    /// Move a workspace to `to` (an index in the sidebar order) in the active profile.
    pub fn move_workspace(&mut self, id: &str, to: usize) {
        let Some(profile) = self.active_profile_mut() else { return };
        let Some(from) = profile.workspaces.iter().position(|w| w == id) else { return };
        let item = profile.workspaces.remove(from);
        let to = to.min(profile.workspaces.len());
        profile.workspaces.insert(to, item);
    }

    pub(crate) fn detach_from_profile(&mut self, workspace: &str) {
        if let Some(profile) = self.active_profile_mut() {
            profile.workspaces.retain(|w| w != workspace);
        }
    }

    /// Create an empty profile and switch to it.
    pub fn create_profile(&mut self, name: &str) -> Result<(), String> {
        let id = self.new_profile(name)?;
        self.switch_profile(&id);
        Ok(())
    }

    /// A valid, unused profile name (`except` is the profile being renamed).
    fn profile_name(&self, name: &str, except: Option<&str>) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 40 {
            return Err("Enter a name of 1–40 characters.".into());
        }
        if self.workspace_profiles.iter().any(|p| Some(p.id.as_str()) != except && p.name.eq_ignore_ascii_case(name)) {
            return Err(format!("A profile named {name} already exists."));
        }
        Ok(name.to_string())
    }

    /// Create an empty profile without switching to it. Returns its id.
    pub fn new_profile(&mut self, name: &str) -> Result<String, String> {
        let name = self.profile_name(name, None)?;
        let id = new_id();
        self.workspace_profiles.push(WorkspaceProfile {
            id: id.clone(),
            name,
            workspaces: Vec::new(),
            active_workspace: None,
            active_worktree: None,
            color: None,
        });
        Ok(id)
    }

    pub fn rename_profile(&mut self, id: &str, name: &str) -> Result<(), String> {
        let name = self.profile_name(name, Some(id))?;
        let profile = self.workspace_profiles.iter_mut().find(|p| p.id == id).ok_or("No such profile.")?;
        profile.name = name;
        Ok(())
    }

    /// Set or clear the color of a profile or of a workspace (by id).
    pub fn set_color(&mut self, id: &str, color: Option<&str>) -> Result<(), String> {
        let color = match color {
            Some(c) if valid_color(c) => Some(c.to_ascii_lowercase()),
            Some(_) => return Err("A color is #rrggbb.".into()),
            None => None,
        };
        if let Some(p) = self.workspace_profiles.iter_mut().find(|p| p.id == id) {
            p.color = color;
        } else {
            self.workspace_mut(id).ok_or("No such profile or workspace.")?.color = color;
        }
        Ok(())
    }

    /// Add a workspace to `profile`, without changing the selection.
    pub fn attach_to(&mut self, profile: &str, workspace: &str) -> Result<(), String> {
        let p = self.workspace_profiles.iter_mut().find(|p| p.id == profile).ok_or("No such profile.")?;
        if !p.workspaces.iter().any(|w| w == workspace) {
            p.workspaces.push(workspace.to_string());
        }
        Ok(())
    }

    /// Remove a workspace from every profile and forget it.
    pub fn forget_workspace(&mut self, id: &str) {
        for p in &mut self.workspace_profiles {
            p.workspaces.retain(|w| w != id);
        }
        self.workspaces.retain(|w| w.id != id);
        self.normalize();
    }

    /// Remember the current selection in the old profile, restore the new one's.
    pub fn switch_profile(&mut self, id: &str) {
        if !self.workspace_profiles.iter().any(|p| p.id == id) {
            return;
        }
        let (workspace, worktree) = (self.active_workspace.clone(), self.active_worktree.clone());
        if let Some(old) = self.active_profile_mut() {
            old.active_workspace = workspace;
            old.active_worktree = worktree;
        }
        self.active_profile = Some(id.to_string());
        let restored = self.active_profile().map(|p| (p.active_workspace.clone(), p.active_worktree.clone()));
        if let Some((workspace, worktree)) = restored {
            self.active_workspace = workspace;
            self.active_worktree = worktree;
        }
        self.normalize();
    }

    /// Delete a profile (never the last one). Returns ids of workspaces that
    /// no remaining profile uses; they are forgotten.
    pub fn delete_profile(&mut self, id: &str) -> Vec<String> {
        if self.workspace_profiles.len() < 2 {
            return Vec::new();
        }
        if self.active_profile.as_deref() == Some(id) {
            if let Some(other) = self.workspace_profiles.iter().find(|p| p.id != id).map(|p| p.id.clone()) {
                self.switch_profile(&other);
            }
        }
        self.workspace_profiles.retain(|p| p.id != id);
        let used: Vec<String> = self.workspace_profiles.iter().flat_map(|p| p.workspaces.clone()).collect();
        let orphans: Vec<String> = self.workspaces.iter().filter(|w| !used.contains(&w.id)).map(|w| w.id.clone()).collect();
        self.workspaces.retain(|w| used.contains(&w.id));
        self.normalize();
        orphans
    }
}

/// `#rrggbb`.
pub fn valid_color(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].chars().all(|c| c.is_ascii_hexdigit())
}

impl AppState {
    /// Give a workspace a new name. An empty name goes back to its folder name.
    /// Returns `true` when the name changed.
    pub fn rename_workspace(&mut self, id: &str, name: &str) -> bool {
        let Some(ws) = self.workspace_mut(id) else { return false };
        let name = match name.trim() {
            "" => ws.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| ws.path.display().to_string()),
            name => name.chars().take(80).collect(),
        };
        if ws.name == name {
            return false;
        }
        ws.name = name;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn state_with(ids: &[&str]) -> AppState {
        let mut s = AppState::default();
        for id in ids {
            s.workspaces.push(Workspace {
                id: id.to_string(),
                name: id.to_string(),
                path: PathBuf::from(format!("/{id}")),
                worktrees: Vec::new(),
                collapsed: false,
                image: None,
                forge: None,
                layout_override: None,
                projects: Vec::new(),
                color: None,
            });
        }
        s.normalize();
        s
    }

    #[test]
    fn phone_edits_of_profiles() {
        let mut s = state_with(&["acme", "blog"]);
        let active = s.active_profile.clone();
        let id = s.new_profile("Work").unwrap();
        assert_eq!(s.active_profile, active, "a new profile from the phone keeps the selection");
        assert!(s.new_profile(" work ").is_err());
        assert!(s.rename_profile(&id, "Work").is_ok(), "the same name is fine for the same profile");
        assert!(s.rename_profile(&id, "Default").is_err());
        assert!(s.set_color(&id, Some("#AA00ff")).is_ok());
        assert_eq!(s.workspace_profiles.iter().find(|p| p.id == id).unwrap().color.as_deref(), Some("#aa00ff"));
        assert!(s.set_color("acme", Some("red")).is_err());
        assert!(s.set_color("acme", Some("#123456")).is_ok());
        assert_eq!(s.workspace("acme").unwrap().color.as_deref(), Some("#123456"));
        s.attach_to(&id, "acme").unwrap();
        s.attach_to(&id, "acme").unwrap();
        assert_eq!(s.workspace_profiles.iter().find(|p| p.id == id).unwrap().workspaces, vec!["acme"]);
        s.forget_workspace("acme");
        assert!(s.workspace("acme").is_none());
        assert!(s.workspace_profiles.iter().all(|p| !p.workspaces.iter().any(|w| w == "acme")));
    }

    #[test]
    fn colors_are_hex() {
        assert!(valid_color("#a1B2c3"));
        assert!(!valid_color("a1b2c3") && !valid_color("#a1b2c") && !valid_color("#a1b2cz"));
    }

    #[test]
    fn renaming_a_workspace() {
        let mut s = state_with(&["acme"]);
        assert!(s.rename_workspace("acme", "  Acme web  "));
        assert_eq!(s.workspace("acme").unwrap().name, "Acme web");
        assert!(!s.rename_workspace("acme", "Acme web"));
        assert!(s.rename_workspace("acme", "   "));
        assert_eq!(s.workspace("acme").unwrap().name, "acme");
        assert!(!s.rename_workspace("missing", "x"));
    }

    #[test]
    fn default_profile_holds_existing_workspaces() {
        let s = state_with(&["a", "b"]);
        assert_eq!(s.workspace_profiles.len(), 1);
        assert_eq!(s.visible_ids(), vec!["a", "b"]);
        assert_eq!(s.active_workspace.as_deref(), Some("a"));
    }

    #[test]
    fn new_profile_starts_empty_and_restores_selection() {
        let mut s = state_with(&["a", "b"]);
        s.active_workspace = Some("b".into());
        let default = s.active_profile.clone().unwrap();
        s.create_profile("Work").unwrap();
        assert!(s.visible_ids().is_empty());
        assert_eq!(s.active_workspace, None);
        s.attach_to_profile("a");
        assert_eq!(s.visible_ids(), vec!["a"]);
        s.switch_profile(&default);
        assert_eq!(s.active_workspace.as_deref(), Some("b"));
        assert!(s.create_profile("work").is_err());
    }

    #[test]
    fn shared_workspace_survives_until_last_profile_drops_it() {
        let mut s = state_with(&["a"]);
        let default = s.active_profile.clone().unwrap();
        s.create_profile("Work").unwrap();
        s.attach_to_profile("a");
        assert!(!s.remove_workspace("a"));
        assert_eq!(s.workspaces.len(), 1);
        s.switch_profile(&default);
        assert!(s.remove_workspace("a"));
        assert!(s.workspaces.is_empty());
    }

    #[test]
    fn move_workspace_reorders_the_active_profile() {
        let mut s = state_with(&["a", "b", "c"]);
        s.move_workspace("a", 2);
        assert_eq!(s.visible_ids(), vec!["b", "c", "a"]);
        s.move_workspace("a", 0);
        assert_eq!(s.visible_ids(), vec!["a", "b", "c"]);
        s.move_workspace("c", 9);
        assert_eq!(s.visible_ids(), vec!["a", "b", "c"]);
        s.move_workspace("missing", 0);
        assert_eq!(s.visible_ids(), vec!["a", "b", "c"]);
    }

    #[test]
    fn deleting_a_profile_forgets_orphans() {
        let mut s = state_with(&["a"]);
        s.create_profile("Work").unwrap();
        let work = s.active_profile.clone().unwrap();
        s.workspaces.push(Workspace { id: "b".into(), name: "b".into(), path: "/b".into(), worktrees: vec![], collapsed: false, image: None, forge: None, layout_override: None, projects: Vec::new(), color: None });
        s.attach_to_profile("b");
        assert_eq!(s.delete_profile(&work), vec!["b".to_string()]);
        assert_eq!(s.visible_ids(), vec!["a"]);
    }
}
