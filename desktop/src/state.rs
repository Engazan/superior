//! Persisted app state: workspaces, agent profiles (custom config folders) and settings.
//!
//! Stored as JSON in the user config dir, separate from the Electron app's store,
//! so both apps can run side by side during the migration.

use crate::agents::Provider;
use crate::workspace_layout::{self, WorkspaceLayout};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// A project folder. Its "default" target is the folder itself; each
/// worktree is a separate checkout with its own terminals.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    #[serde(default)]
    pub worktrees: Vec<Worktree>,
    /// Sidebar shows only the project row.
    #[serde(default)]
    pub collapsed: bool,
    /// Copy of the chosen image in the app's config folder.
    #[serde(default)]
    pub image: Option<PathBuf>,
    /// Forge repository chosen at clone time; otherwise matched from `origin`.
    #[serde(default)]
    pub forge: Option<crate::forge::ForgeBinding>,
    #[serde(
        default,
        alias = "layout",
        skip_serializing_if = "Option::is_none",
        deserialize_with = "workspace_layout::deserialize_override"
    )]
    pub layout_override: Option<WorkspaceLayout>,
    /// Issue plans of this workspace, in the order the user made them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<crate::projects::Project>,
    /// `#rrggbb` chosen on a paired phone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Worktree {
    pub id: String,
    pub branch: String,
    pub path: PathBuf,
}

/// Where terminals run: a project's default folder or one of its worktrees.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Target {
    pub workspace: String,
    pub worktree: Option<String>,
}

/// An agent CLI bound to one configuration folder (`CLAUDE_CONFIG_DIR` / `CODEX_HOME`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentProfile {
    pub id: String,
    pub provider: Provider,
    pub name: String,
    pub dir: PathBuf,
    /// Built-in profiles use the CLI's default folder and never set the env var.
    #[serde(default)]
    pub builtin: bool,
    #[serde(default = "yes")]
    pub show_usage: bool,
    /// Model for this launch only (`--model`); `None` uses the CLI's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// A named shell command available in the terminal launcher.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TerminalPreset {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub command: String,
}

impl TerminalPreset {
    pub fn from_fields(id: Option<String>, name: &str, description: &str, command: &str) -> Result<Self, &'static str> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Enter a preset name.");
        }
        let command = command.trim();
        if command.contains(['\n', '\r', '\0']) {
            return Err("Enter a single-line command.");
        }
        Ok(Self {
            id: id.unwrap_or_else(new_id),
            name: name.into(),
            description: description.trim().into(),
            command: command.into(),
        })
    }
}

impl AgentProfile {
    pub fn label(&self) -> String {
        if self.builtin {
            self.provider.label().to_string()
        } else {
            format!("{} · {}", self.provider.label(), self.name)
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
    Gradient,
}

impl Appearance {
    pub const ALL: [Appearance; 4] = [Appearance::System, Appearance::Light, Appearance::Dark, Appearance::Gradient];

    pub fn label(self) -> &'static str {
        match self {
            Appearance::System => "System",
            Appearance::Light => "Light",
            Appearance::Dark => "Dark",
            Appearance::Gradient => "Gradient",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub appearance: Appearance,
    pub font_family: String,
    pub font_size: f32,
    /// Shell program; `None` uses `$SHELL` (or PowerShell on Windows).
    pub shell: Option<String>,
    /// Pass the provider's "skip permissions" flag, like the Electron presets do.
    pub skip_permissions: bool,
    /// Treat the macOS Option key as Meta (sends ESC + key).
    pub option_as_meta: bool,
    pub usage_refresh_minutes: u64,
    /// Git view diff: ignore whitespace-only changes.
    pub diff_hide_whitespace: bool,
    /// Git view diff: side by side instead of unified.
    pub diff_split: bool,
    /// Git view diff: wrap long lines instead of scrolling sideways.
    pub diff_wrap: bool,
    /// Git view: width of the Changes / History panel.
    pub git_list_width: f32,
    /// Git view: width of the commit files list in History.
    pub git_files_width: f32,
    /// Git view: show the branch graph lines in History.
    pub git_show_graph: bool,
    /// Agents in panes may list, read and prompt other panes (`superior agent`).
    pub agent_control: bool,
    pub auto_update_skills: bool,
    /// Terminal line height as a multiple of the font size.
    pub line_height: f32,
    pub cursor: CursorChoice,
    /// Lines of history kept above the screen.
    pub scrollback: usize,
    /// Copy a mouse selection to the clipboard right away.
    pub copy_on_select: bool,
    /// Space between the pane edge and the text, in pixels.
    pub terminal_padding: f32,
    /// Closing a working agent needs a second click.
    pub confirm_close_working: bool,
    /// Each workspace and worktree has tabs, each with its own panes.
    pub tabs_enabled: bool,
    /// Where Cmd-click on a file link opens the file.
    pub file_links: crate::output_links::FileLinks,
    /// Keyboard shortcuts the user changed (see `shortcuts`).
    pub shortcuts: crate::shortcuts::Overrides,
    /// Draw box-drawing and block characters as shapes, without gaps.
    pub seamless_lines: bool,
    /// A sound when an agent needs you or finishes out of view.
    pub alert_sound: bool,
    /// A system notification when an agent needs you or finishes out of view.
    pub alert_notification: bool,
    /// The Dock icon shows how many agents wait for you (macOS).
    pub dock_badge: bool,
    /// Another account continues the work of an agent at its usage limit.
    pub limit_fallback: crate::limit_fallback::LimitFallback,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub intelligence: std::collections::BTreeMap<String, crate::intelligence::Options>,
}

/// Default terminal cursor; programs may still change it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorChoice {
    #[default]
    Block,
    Bar,
    Underline,
}

impl CursorChoice {
    pub const ALL: [CursorChoice; 3] = [CursorChoice::Block, CursorChoice::Bar, CursorChoice::Underline];

    pub fn label(self) -> &'static str {
        match self {
            CursorChoice::Block => "Block",
            CursorChoice::Bar => "Bar",
            CursorChoice::Underline => "Underline",
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            appearance: Appearance::System,
            font_family: default_font().to_string(),
            font_size: 13.0,
            shell: None,
            skip_permissions: true,
            option_as_meta: false,
            usage_refresh_minutes: 5,
            diff_hide_whitespace: true,
            diff_split: true,
            diff_wrap: false,
            git_list_width: 340.0,
            git_files_width: 300.0,
            git_show_graph: false,
            agent_control: true,
            auto_update_skills: false,
            line_height: 1.3,
            cursor: CursorChoice::Block,
            scrollback: 10_000,
            copy_on_select: false,
            terminal_padding: 8.0,
            confirm_close_working: true,
            tabs_enabled: true,
            file_links: Default::default(),
            shortcuts: Default::default(),
            seamless_lines: false,
            alert_sound: false,
            alert_notification: false,
            dock_badge: true,
            limit_fallback: Default::default(),
            intelligence: Default::default(),
        }
    }
}

pub const FONT_CHOICES: &[&str] = &["Menlo", "SF Mono", "JetBrains Mono", "Fira Code", "Consolas", "DejaVu Sans Mono"];
pub const REFRESH_CHOICES: &[u64] = &[1, 5, 15, 30];
pub const LINE_HEIGHT_CHOICES: &[f32] = &[1.0, 1.15, 1.3, 1.5, 1.7];
pub const SCROLLBACK_CHOICES: &[usize] = &[1_000, 5_000, 10_000, 50_000, 100_000];
pub const PADDING_CHOICES: &[f32] = &[0.0, 4.0, 8.0, 12.0, 16.0];

fn default_font() -> &'static str {
    if cfg!(target_os = "macos") {
        "Menlo"
    } else if cfg!(target_os = "windows") {
        "Consolas"
    } else {
        "DejaVu Sans Mono"
    }
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppState {
    pub workspaces: Vec<Workspace>,
    pub active_workspace: Option<String>,
    /// Selected worktree of the active workspace; `None` is the default folder.
    pub active_worktree: Option<String>,
    /// Sidebar shows only a narrow rail with workspace initials.
    pub sidebar_collapsed: bool,
    /// Width of the open sidebar in pixels.
    pub sidebar_width: f32,
    /// Width of the right sidebar in pixels.
    pub right_sidebar_width: f32,
    /// The top bar button hid the right sidebar.
    pub right_sidebar_hidden: bool,
    /// Heights of the modules in the left sidebar, in pixels.
    pub module_heights: std::collections::BTreeMap<crate::workspace_layout::SideModule, f32>,
    pub profiles: Vec<AgentProfile>,
    pub terminal_presets: Vec<TerminalPreset>,
    pub settings: Settings,
    #[serde(deserialize_with = "workspace_layout::deserialize_saved")]
    pub global_layout: WorkspaceLayout,
    /// Named groups of workspaces; a workspace may be in several.
    pub workspace_profiles: Vec<crate::profiles::WorkspaceProfile>,
    pub active_profile: Option<String>,
    /// GitHub / GitLab / Gitea connections; tokens are in the keychain.
    pub integrations: Vec<crate::forge::Integration>,
    /// The welcome tour was finished or skipped.
    pub onboarded: bool,
    /// Profile ids in the order the footer shows them.
    pub footer_order: Vec<String>,
    /// Agent roles for Projects and `superior agent start --role`.
    pub agent_roles: Vec<crate::roles::AgentRole>,
    /// The default roles were added once; the user may delete them all.
    pub roles_seeded: bool,
    /// The app version whose changelog opened by itself.
    pub changelog_seen: Option<String>,
}

pub fn home_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// The app's own folder in the user config dir.
pub fn app_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(home_dir).join("superior-rust")
}

fn store_path() -> PathBuf {
    app_dir().join("state.json")
}

pub(crate) fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

impl AppState {
    pub fn load() -> Self {
        let path = store_path();
        let mut state: AppState = match fs::read_to_string(&path) {
            Ok(raw) => Self::decode_saved(&raw).unwrap_or_else(|err| {
                // A newer version may have written it. Keep a copy: the next save
                // replaces the file, and the workspaces and profiles go with it.
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs());
                let backup = path.with_extension(format!("json.unreadable-{stamp}"));
                match fs::copy(&path, &backup) {
                    Ok(_) => eprintln!("superior: cannot read {} ({err}); kept a copy at {}", path.display(), backup.display()),
                    Err(copy_err) => eprintln!("superior: cannot read {} ({err}) or copy it ({copy_err})", path.display()),
                }
                AppState::default()
            }),
            Err(_) => AppState::default(),
        };
        state.normalize();
        // People who used the app before the tour need not see it.
        if !state.workspaces.is_empty() {
            state.onboarded = true;
        }
        if state.profiles.iter().all(|p| p.builtin) {
            state.discover_profiles();
        }
        state
    }

    fn decode_saved(raw: &str) -> Result<Self, serde_json::Error> {
        let value: serde_json::Value = serde_json::from_str(raw)?;
        let legacy = value.get("global_layout").is_none();
        let mut state: Self = serde_json::from_value(value)?;
        if legacy {
            // Older versions saved the built-in layout on every workspace.
            let default = WorkspaceLayout::default();
            for workspace in &mut state.workspaces {
                if workspace.layout_override.as_ref() == Some(&default) {
                    workspace.layout_override = None;
                }
            }
        }
        Ok(state)
    }

    pub fn layout_for<'a>(&'a self, workspace: &'a Workspace) -> &'a WorkspaceLayout {
        workspace.layout_override.as_ref().unwrap_or(&self.global_layout)
    }

    pub fn active_layout(&self) -> &WorkspaceLayout {
        self.active().map_or(&self.global_layout, |workspace| self.layout_for(workspace))
    }

    /// Write atomically (temp file + rename) so a crash never leaves a torn file.
    pub fn save(&self) {
        let path = store_path();
        let result = (|| -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            let tmp = path.with_extension("json.tmp");
            fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
            fs::rename(tmp, &path)
        })();
        if let Err(err) = result {
            eprintln!("superior: cannot save state: {err}");
        }
    }

    pub(crate) fn normalize(&mut self) {
        if !(crate::ui::SIDEBAR_MIN..=crate::ui::SIDEBAR_MAX).contains(&self.sidebar_width) {
            self.sidebar_width = 260.0;
        }
        if !(crate::ui::RIGHT_SIDEBAR_MIN..=crate::ui::RIGHT_SIDEBAR_MAX).contains(&self.right_sidebar_width) {
            self.right_sidebar_width = 280.0;
        }
        self.module_heights
            .retain(|_, height| (crate::ui::MODULE_MIN..=crate::ui::MODULE_MAX).contains(height));
        for provider in Provider::ALL {
            if !self.profiles.iter().any(|p| p.builtin && p.provider == provider) {
                self.profiles.insert(
                    0,
                    AgentProfile {
                        id: format!("{}:default", provider.key()),
                        provider,
                        name: provider.label().into(),
                        dir: provider.default_dir(),
                        builtin: true,
                        show_usage: true,
                        model: None,
                    },
                );
            }
        }
        self.profiles.sort_by_key(|p| (p.provider, !p.builtin));
        self.settings.font_size = self.settings.font_size.clamp(8.0, 32.0);
        if !self.roles_seeded {
            self.agent_roles = crate::roles::defaults();
            self.roles_seeded = true;
        }
        self.normalize_profiles();
        let visible = self.visible_ids();
        let active_ok = self.active_workspace.as_ref().is_some_and(|id| visible.contains(id));
        if !active_ok {
            self.active_workspace = visible.first().cloned();
            self.active_worktree = None;
        }
        let worktree_ok = match (self.active(), &self.active_worktree) {
            (Some(ws), Some(wt)) => ws.worktrees.iter().any(|w| &w.id == wt),
            _ => true,
        };
        if !worktree_ok || self.active().is_none() {
            self.active_worktree = None;
        }
    }

    pub fn active_target(&self) -> Option<Target> {
        let ws = self.active()?;
        Some(Target { workspace: ws.id.clone(), worktree: self.active_worktree.clone() })
    }

    pub fn select(&mut self, target: &Target) {
        self.active_workspace = Some(target.workspace.clone());
        self.active_worktree = target.worktree.clone();
        self.normalize();
    }

    /// Folder the target's terminals run in.
    pub fn target_path(&self, target: &Target) -> Option<PathBuf> {
        let ws = self.workspace(&target.workspace)?;
        match &target.worktree {
            None => Some(ws.path.clone()),
            Some(id) => ws.worktrees.iter().find(|w| &w.id == id).map(|w| w.path.clone()),
        }
    }

    pub fn workspace_mut(&mut self, id: &str) -> Option<&mut Workspace> {
        self.workspaces.iter_mut().find(|w| w.id == id)
    }

    /// Match stored worktrees with `git worktree list`: keep ids of known
    /// paths, add new ones, drop the ones git no longer knows.
    pub fn sync_worktrees(&mut self, workspace: &str, entries: &[crate::git::WorktreeEntry]) -> bool {
        let Some(ws) = self.workspace_mut(workspace) else { return false };
        let before: Vec<PathBuf> = ws.worktrees.iter().map(|w| w.path.clone()).collect();
        let canon = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
        let mut next = Vec::new();
        for entry in entries {
            let path = canon(&entry.path);
            let branch = entry.branch.clone().unwrap_or_else(|| "detached".into());
            match ws.worktrees.iter().find(|w| canon(&w.path) == path) {
                Some(known) => next.push(Worktree { branch, ..known.clone() }),
                None => next.push(Worktree { id: new_id(), branch, path }),
            }
        }
        ws.worktrees = next;
        let changed = before != ws.worktrees.iter().map(|w| w.path.clone()).collect::<Vec<_>>();
        self.normalize();
        changed
    }

    pub fn add_worktree(&mut self, workspace: &str, branch: String, path: PathBuf) -> Option<Target> {
        let ws = self.workspace_mut(workspace)?;
        let id = new_id();
        ws.worktrees.push(Worktree { id: id.clone(), branch, path });
        ws.collapsed = false;
        let target = Target { workspace: workspace.to_string(), worktree: Some(id) };
        self.select(&target);
        Some(target)
    }

    pub fn remove_worktree(&mut self, workspace: &str, worktree: &str) {
        if let Some(ws) = self.workspace_mut(workspace) {
            ws.worktrees.retain(|w| w.id != worktree);
        }
        self.normalize();
    }

    pub fn workspace(&self, id: &str) -> Option<&Workspace> {
        self.workspaces.iter().find(|w| w.id == id)
    }

    pub fn active(&self) -> Option<&Workspace> {
        self.active_workspace.as_deref().and_then(|id| self.workspace(id))
    }


    /// Add a folder as a workspace, or select it when it is already open.
    pub fn add_workspace(&mut self, path: &Path) -> Result<String, String> {
        let id = self.workspace_for(path)?;
        self.attach_to_profile(&id);
        self.active_workspace = Some(id.clone());
        self.active_worktree = None;
        Ok(id)
    }

    /// The workspace of a folder; a new one when no workspace has it.
    /// Attaches it to no profile and changes no selection.
    pub fn workspace_for(&mut self, path: &Path) -> Result<String, String> {
        if !path.is_absolute() || !path.is_dir() {
            return Err(format!("Not a folder: {}", path.display()));
        }
        let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        if let Some(existing) = self.workspaces.iter().find(|w| w.path == path) {
            return Ok(existing.id.clone());
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let id = new_id();
        self.workspaces.push(Workspace { id: id.clone(), name, path, worktrees: Vec::new(), collapsed: false, image: None, forge: None, layout_override: None, projects: Vec::new(), color: None });
        Ok(id)
    }

    /// Remove a workspace from the active profile. Returns `true` when no
    /// profile uses it any more and it is forgotten entirely.
    pub fn remove_workspace(&mut self, id: &str) -> bool {
        self.detach_from_profile(id);
        let orphan = !self.workspace_profiles.iter().any(|p| p.workspaces.iter().any(|w| w == id));
        if orphan {
            self.workspaces.retain(|w| w.id != id);
        }
        self.normalize();
        orphan
    }

    pub fn add_profile(&mut self, provider: Provider, dir: &Path) -> Result<(), String> {
        if !dir.is_dir() {
            return Err(format!("Not a folder: {}", dir.display()));
        }
        let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
        let default_dir = provider.default_dir();
        if dir == default_dir || dir == default_dir.canonicalize().unwrap_or_default() {
            return Err(format!("{} already uses the default folder.", provider.label()));
        }
        if self.profiles.iter().any(|p| p.provider == provider && p.dir == dir) {
            return Err("This folder is already added.".into());
        }
        let name = profile_name(provider, &dir);
        self.profiles.push(AgentProfile {
            id: new_id(),
            provider,
            name,
            dir,
            builtin: false,
            show_usage: true,
            model: None,
        });
        self.normalize();
        Ok(())
    }

    pub fn remove_profile(&mut self, id: &str) {
        self.profiles.retain(|p| p.builtin || p.id != id);
    }

    /// Find `~/.claude-<name>` and `~/.codex-<name>` folders, the naming the
    /// Electron app's custom-memory feature uses. Returns how many were added.
    pub fn discover_profiles(&mut self) -> usize {
        let Ok(entries) = fs::read_dir(home_dir()) else { return 0 };
        let mut added = 0;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(provider) = Provider::ALL.into_iter().find(|p| valid_alias_dir(&name, p.dir_prefix())) else {
                continue;
            };
            if entry.path().is_dir() && self.add_profile(provider, &entry.path()).is_ok() {
                added += 1;
            }
        }
        added
    }
}

pub(crate) fn valid_alias_dir(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix).is_some_and(|rest| {
        rest.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            && rest.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    })
}

fn profile_name(provider: Provider, dir: &Path) -> String {
    let base = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| dir.display().to_string());
    base.strip_prefix(provider.dir_prefix()).map(str::to_string).unwrap_or(base)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace_layout::AppMode;

    #[test]
    fn legacy_defaults_inherit_and_custom_layouts_become_overrides() {
        let default = WorkspaceLayout::default();
        let mut custom = default.clone();
        custom.set_enabled(AppMode::Files, false);
        let saved = serde_json::json!({
            "workspaces": [
                {"id": "a", "name": "A", "path": "a", "layout": default},
                {"id": "b", "name": "B", "path": "b", "layout": custom},
            ]
        });
        let mut state = AppState::decode_saved(&saved.to_string()).unwrap();
        state.global_layout.set_enabled(AppMode::Git, false);
        let inherited = state.workspace("a").unwrap();
        assert!(inherited.layout_override.is_none());
        assert!(!state.layout_for(inherited).is_enabled(AppMode::Git));
        let overridden = state.workspace("b").unwrap();
        assert_eq!(state.layout_for(overridden), &custom);
    }

    #[test]
    fn new_workspaces_inherit_and_explicit_overrides_survive_restart() {
        let mut state = AppState::default();
        state.global_layout.set_enabled(AppMode::Files, false);
        let dir = tempfile::tempdir().unwrap();
        let id = state.add_workspace(dir.path()).unwrap();
        assert!(!state.active_layout().is_enabled(AppMode::Files));

        state.workspace_mut(&id).unwrap().layout_override = Some(WorkspaceLayout::default());
        let saved = serde_json::to_string(&state).unwrap();
        let mut state = AppState::decode_saved(&saved).unwrap();
        assert!(state.active_layout().is_enabled(AppMode::Files));
        state.workspace_mut(&id).unwrap().layout_override = None;
        assert!(!state.active_layout().is_enabled(AppMode::Files));
    }

    #[test]
    fn old_states_get_the_default_roles_once() {
        let mut state = AppState::decode_saved(r#"{"workspaces":[{"id":"a","name":"A","path":"a"}]}"#).unwrap();
        assert!(state.agent_roles.is_empty() && state.workspaces[0].projects.is_empty());
        state.normalize();
        assert_eq!(state.agent_roles, crate::roles::defaults());
        state.agent_roles.clear();
        let mut state = AppState::decode_saved(&serde_json::to_string(&state).unwrap()).unwrap();
        state.normalize();
        assert!(state.agent_roles.is_empty());
    }

    #[test]
    fn alias_dirs_follow_the_electron_convention() {
        assert!(valid_alias_dir(".claude-work", ".claude-"));
        assert!(valid_alias_dir(".codex-2", ".codex-"));
        assert!(!valid_alias_dir(".claude-", ".claude-"));
        assert!(!valid_alias_dir(".claude-Work", ".claude-"));
        assert!(!valid_alias_dir(".claude", ".claude-"));
    }

    #[test]
    fn profile_names_drop_the_prefix() {
        assert_eq!(profile_name(Provider::Claude, Path::new("/h/.claude-work")), "work");
        assert_eq!(profile_name(Provider::Codex, Path::new("/x/agents")), "agents");
        assert_eq!(profile_name(Provider::Gemini, Path::new("/h/.gemini-client")), "client");
    }

    #[test]
    fn normalize_seeds_builtin_profiles() {
        let mut state = AppState::default();
        state.normalize();
        assert_eq!(state.profiles.iter().filter(|p| p.builtin).count(), 3);
        assert_eq!(state.profiles[0].provider, Provider::Claude);
    }
}
