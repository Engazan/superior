use serde::{Deserialize, Deserializer, Serialize};

/// Built-in panels that can occupy the main workspace area.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppMode {
    Agents,
    Git,
    Dashboard,
    Files,
    Projects,
}

impl AppMode {
    pub const ALL: [Self; 5] = [Self::Agents, Self::Git, Self::Dashboard, Self::Files, Self::Projects];

    pub fn label(self) -> &'static str {
        match self {
            Self::Agents => "Agents",
            Self::Git => "Git",
            Self::Dashboard => "Dashboard",
            Self::Files => "Files",
            Self::Projects => "Projects",
        }
    }

    /// The panel reads the workspace's forge repository.
    pub fn uses_forge(self) -> bool {
        matches!(self, Self::Dashboard | Self::Projects)
    }

    pub fn required(self) -> bool {
        self == Self::Agents
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelPosition {
    #[default]
    #[serde(alias = "hidden")]
    Disabled,
    Left,
    Right,
}

impl PanelPosition {
    pub const ALL: [Self; 3] = [Self::Disabled, Self::Left, Self::Right];

    pub fn label(self) -> &'static str {
        match self {
            Self::Disabled => "Off",
            Self::Left => "Left",
            Self::Right => "Right",
        }
    }
}

/// Small panels that the layout puts in the left or the right sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SideModule {
    WaitingAgents,
}

impl SideModule {
    pub const ALL: [Self; 1] = [Self::WaitingAgents];

    pub fn label(self) -> &'static str {
        match self {
            Self::WaitingAgents => "Agents",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::WaitingAgents => "bell",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::WaitingAgents => "Agents in all workspaces, by state: needs you, done, working, idle.",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceLayout {
    #[serde(default)]
    panel_schema: u8,
    panels: Vec<AppMode>,
    /// Modules in the left sidebar, from top to bottom.
    #[serde(default)]
    left: Vec<SideModule>,
    /// Modules in the right sidebar, from top to bottom.
    #[serde(default)]
    right: Vec<SideModule>,
    /// The one side panel of older layouts. Read only to migrate.
    #[serde(default, skip_serializing)]
    waiting_agents: Option<PanelPosition>,
}

impl Default for WorkspaceLayout {
    fn default() -> Self {
        Self {
            panel_schema: 2,
            panels: AppMode::ALL.to_vec(),
            left: Vec::new(),
            right: Vec::new(),
            waiting_agents: None,
        }
    }
}

impl WorkspaceLayout {
    pub fn panels(&self) -> &[AppMode] {
        &self.panels
    }

    pub fn is_enabled(&self, panel: AppMode) -> bool {
        self.panels.contains(&panel)
    }

    /// Dashboard or Projects is on, so the forge repository is needed.
    pub fn uses_forge(&self) -> bool {
        self.panels.iter().any(|p| p.uses_forge())
    }

    pub fn set_enabled(&mut self, panel: AppMode, enabled: bool) {
        if enabled && !self.is_enabled(panel) {
            self.panels.push(panel);
        } else if !enabled && !panel.required() {
            self.panels.retain(|p| *p != panel);
        }
    }

    /// Move `panel` to the place of `onto`; both must be enabled.
    pub fn move_panel_to(&mut self, panel: AppMode, onto: AppMode) {
        let (Some(from), Some(to)) = (
            self.panels.iter().position(|p| *p == panel),
            self.panels.iter().position(|p| *p == onto),
        ) else {
            return;
        };
        let item = self.panels.remove(from);
        self.panels.insert(to, item);
    }

    pub fn left_modules(&self) -> &[SideModule] {
        &self.left
    }

    pub fn right_modules(&self) -> &[SideModule] {
        &self.right
    }

    pub fn module_position(&self, module: SideModule) -> PanelPosition {
        if self.left.contains(&module) {
            PanelPosition::Left
        } else if self.right.contains(&module) {
            PanelPosition::Right
        } else {
            PanelPosition::Disabled
        }
    }

    /// Put `module` at the bottom of a sidebar, or remove it.
    pub fn set_module_position(&mut self, module: SideModule, position: PanelPosition) {
        if self.module_position(module) == position {
            return;
        }
        self.left.retain(|m| *m != module);
        self.right.retain(|m| *m != module);
        match position {
            PanelPosition::Left => self.left.push(module),
            PanelPosition::Right => self.right.push(module),
            PanelPosition::Disabled => {}
        }
    }

    pub fn export(&self) -> serde_json::Result<String> {
        serde_json::to_string_pretty(&LayoutFile {
            version: 1,
            layout: self.clone(),
        })
    }

    pub fn import(json: &str) -> Result<Self, &'static str> {
        if json.len() > 16 * 1024 {
            return Err("Workspace layout JSON is too large.");
        }
        let file: LayoutFile =
            serde_json::from_str(json).map_err(|_| "Invalid workspace layout JSON.")?;
        if file.version != 1 {
            return Err("Unsupported workspace layout version.");
        }
        if !file.layout.valid() {
            return Err(
                "The layout must include Agents and can list each panel and module only once.",
            );
        }
        Ok(file.layout.migrate())
    }

    fn migrate(mut self) -> Self {
        // Older layouts omitted Files when they predated the panel, not because
        // the user disabled it.
        if self.panel_schema == 0 {
            self.set_enabled(AppMode::Files, true);
            self.panel_schema = 1;
        }
        // Projects came with schema 2.
        if self.panel_schema == 1 {
            self.set_enabled(AppMode::Projects, true);
            self.panel_schema = 2;
        }
        if let Some(position) = self.waiting_agents.take() {
            if self.left.is_empty() && self.right.is_empty() {
                self.set_module_position(SideModule::WaitingAgents, position);
            }
        }
        self
    }

    fn valid(&self) -> bool {
        fn unique<T: PartialEq>(items: &[T]) -> bool {
            items
                .iter()
                .enumerate()
                .all(|(index, item)| !items[..index].contains(item))
        }
        self.is_enabled(AppMode::Agents)
            && unique(&self.panels)
            && unique(&self.left)
            && unique(&self.right)
            && self.left.iter().all(|m| !self.right.contains(m))
    }
}

#[derive(Serialize, Deserialize)]
struct LayoutFile {
    version: u32,
    layout: WorkspaceLayout,
}

pub fn deserialize_saved<'de, D: Deserializer<'de>>(data: D) -> Result<WorkspaceLayout, D::Error> {
    Ok(deserialize_override(data)?.unwrap_or_default())
}

pub fn deserialize_override<'de, D: Deserializer<'de>>(
    data: D,
) -> Result<Option<WorkspaceLayout>, D::Error> {
    let value = serde_json::Value::deserialize(data)?;
    Ok(serde_json::from_value::<WorkspaceLayout>(value)
        .ok()
        .filter(WorkspaceLayout::valid)
        .map(WorkspaceLayout::migrate))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Workspace;

    #[test]
    fn old_workspaces_keep_the_default_panel_order() {
        let ws: Workspace =
            serde_json::from_str(r#"{"id":"a","name":"A","path":"project"}"#).unwrap();
        assert!(ws.layout_override.is_none());
    }

    #[test]
    fn layout_round_trip_keeps_order_visibility_and_position() {
        let mut layout = WorkspaceLayout::default();
        layout.set_enabled(AppMode::Agents, false);
        layout.set_enabled(AppMode::Dashboard, false);
        layout.move_panel_to(AppMode::Git, AppMode::Agents);
        layout.set_module_position(SideModule::WaitingAgents, PanelPosition::Right);
        assert_eq!(
            layout.panels(),
            &[AppMode::Git, AppMode::Agents, AppMode::Files, AppMode::Projects]
        );
        assert_eq!(
            WorkspaceLayout::import(&layout.export().unwrap()),
            Ok(layout)
        );
    }

    #[test]
    fn dragging_a_panel_takes_the_place_of_the_target() {
        let mut layout = WorkspaceLayout::default();
        layout.move_panel_to(AppMode::Files, AppMode::Agents);
        assert_eq!(
            layout.panels(),
            &[
                AppMode::Files,
                AppMode::Agents,
                AppMode::Git,
                AppMode::Dashboard,
                AppMode::Projects
            ]
        );
        layout.move_panel_to(AppMode::Files, AppMode::Dashboard);
        assert_eq!(
            layout.panels(),
            &[
                AppMode::Agents,
                AppMode::Git,
                AppMode::Dashboard,
                AppMode::Files,
                AppMode::Projects
            ]
        );
        layout.set_enabled(AppMode::Git, false);
        layout.move_panel_to(AppMode::Git, AppMode::Agents);
        assert_eq!(
            layout.panels(),
            &[AppMode::Agents, AppMode::Dashboard, AppMode::Files, AppMode::Projects]
        );
    }

    #[test]
    fn old_hidden_positions_load_as_disabled() {
        let json = r#"{"version":1,"layout":{"panels":["agents"],"waiting_agents":"hidden"}}"#;
        let layout = WorkspaceLayout::import(json).unwrap();
        assert_eq!(
            layout.module_position(SideModule::WaitingAgents),
            PanelPosition::Disabled
        );
        assert!(!layout.export().unwrap().contains("waiting_agents"));
    }

    #[test]
    fn old_file_sidebar_setting_does_not_remove_files_from_the_top_bar() {
        let json = r#"{"version":1,"layout":{"panels":["agents","git"],"waiting_agents":"right","file_explorer":"left"}}"#;
        let layout = WorkspaceLayout::import(json).unwrap();
        assert_eq!(
            layout.panels(),
            &[AppMode::Agents, AppMode::Git, AppMode::Files, AppMode::Projects]
        );
        assert_eq!(layout.right_modules(), &[SideModule::WaitingAgents]);
        assert!(!layout.export().unwrap().contains("file_explorer"));
    }

    #[test]
    fn schema_one_layouts_get_projects_once() {
        let json = r#"{"version":1,"layout":{"panel_schema":1,"panels":["agents","dashboard"]}}"#;
        let layout = WorkspaceLayout::import(json).unwrap();
        assert_eq!(layout.panels(), &[AppMode::Agents, AppMode::Dashboard, AppMode::Projects]);
        assert!(layout.uses_forge());

        let mut off = WorkspaceLayout::default();
        off.set_enabled(AppMode::Projects, false);
        off.set_enabled(AppMode::Dashboard, false);
        assert!(!off.uses_forge());
        assert_eq!(WorkspaceLayout::import(&off.export().unwrap()), Ok(off));
    }

    #[test]
    fn disabling_files_survives_saving_and_sharing_a_layout() {
        let mut layout = WorkspaceLayout::default();
        layout.set_enabled(AppMode::Files, false);
        assert_eq!(
            WorkspaceLayout::import(&layout.export().unwrap()),
            Ok(layout.clone())
        );

        let ws: Workspace = serde_json::from_value(serde_json::json!({
            "id": "a", "name": "A", "path": "project", "layout": layout
        }))
        .unwrap();
        assert!(!ws.layout_override.unwrap().is_enabled(AppMode::Files));
    }

    #[test]
    fn old_waiting_agents_setting_becomes_a_module() {
        let json = r#"{"version":1,"layout":{"panels":["agents"],"waiting_agents":"left"}}"#;
        let layout = WorkspaceLayout::import(json).unwrap();
        assert_eq!(layout.left_modules(), &[SideModule::WaitingAgents]);
        assert!(layout.right_modules().is_empty());
        assert_eq!(
            WorkspaceLayout::import(&layout.export().unwrap()),
            Ok(layout)
        );
    }

    #[test]
    fn a_module_is_in_one_sidebar_only() {
        let mut layout = WorkspaceLayout::default();
        layout.set_module_position(SideModule::WaitingAgents, PanelPosition::Left);
        layout.set_module_position(SideModule::WaitingAgents, PanelPosition::Right);
        assert!(layout.left_modules().is_empty());
        assert_eq!(layout.right_modules(), &[SideModule::WaitingAgents]);
        layout.set_module_position(SideModule::WaitingAgents, PanelPosition::Disabled);
        assert_eq!(layout, WorkspaceLayout::default());

        let json = r#"{"version":1,"layout":{"panels":["agents"],"left":["waiting_agents"],"right":["waiting_agents"]}}"#;
        assert!(WorkspaceLayout::import(json).is_err());
    }

    #[test]
    fn invalid_layouts_do_not_remove_the_agents_panel() {
        for panels in [
            r#"["git"]"#,
            r#"["agents","agents"]"#,
            r#"["agents","unknown"]"#,
        ] {
            let json = format!(r#"{{"panels":{panels},"waiting_agents":"left"}}"#);
            assert!(
                WorkspaceLayout::import(&format!(r#"{{"version":1,"layout":{json}}}"#)).is_err()
            );

            let ws: Workspace = serde_json::from_str(&format!(
                r#"{{"id":"a","name":"A","path":"project","layout":{json}}}"#
            ))
            .unwrap();
            assert!(ws.layout_override.is_none());
        }
    }
}
