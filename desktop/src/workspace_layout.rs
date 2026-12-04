use serde::{Deserialize, Deserializer, Serialize};

/// Built-in panels that can occupy the main workspace area.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppMode {
    Agents,
    Git,
    Dashboard,
    Files,
}

impl AppMode {
    pub const ALL: [Self; 4] = [Self::Agents, Self::Git, Self::Dashboard, Self::Files];

    pub fn label(self) -> &'static str {
        match self {
            Self::Agents => "Agents",
            Self::Git => "Git",
            Self::Dashboard => "Dashboard",
            Self::Files => "Files",
        }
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceLayout {
    #[serde(default)]
    panel_schema: u8,
    panels: Vec<AppMode>,
    waiting_agents: PanelPosition,
}

impl Default for WorkspaceLayout {
    fn default() -> Self {
        Self {
            panel_schema: 1,
            panels: AppMode::ALL.to_vec(),
            waiting_agents: PanelPosition::Disabled,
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

    pub fn waiting_agents(&self) -> PanelPosition {
        self.waiting_agents
    }

    pub fn set_waiting_agents(&mut self, position: PanelPosition) {
        self.waiting_agents = position;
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
            return Err("The layout must include Agents and can list each panel only once.");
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
        self
    }

    fn valid(&self) -> bool {
        self.is_enabled(AppMode::Agents)
            && self
                .panels
                .iter()
                .enumerate()
                .all(|(index, panel)| !self.panels[..index].contains(panel))
    }
}

#[derive(Serialize, Deserialize)]
struct LayoutFile {
    version: u32,
    layout: WorkspaceLayout,
}

pub fn deserialize_saved<'de, D: Deserializer<'de>>(data: D) -> Result<WorkspaceLayout, D::Error> {
    let value = serde_json::Value::deserialize(data)?;
    Ok(serde_json::from_value::<WorkspaceLayout>(value)
        .ok()
        .filter(WorkspaceLayout::valid)
        .map(WorkspaceLayout::migrate)
        .unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Workspace;

    #[test]
    fn old_workspaces_keep_the_default_panel_order() {
        let ws: Workspace =
            serde_json::from_str(r#"{"id":"a","name":"A","path":"project"}"#).unwrap();
        assert_eq!(ws.layout, WorkspaceLayout::default());
    }

    #[test]
    fn layout_round_trip_keeps_order_visibility_and_position() {
        let mut layout = WorkspaceLayout::default();
        layout.set_enabled(AppMode::Agents, false);
        layout.set_enabled(AppMode::Dashboard, false);
        layout.move_panel_to(AppMode::Git, AppMode::Agents);
        layout.set_waiting_agents(PanelPosition::Right);
        assert_eq!(
            layout.panels(),
            &[AppMode::Git, AppMode::Agents, AppMode::Files]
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
                AppMode::Dashboard
            ]
        );
        layout.move_panel_to(AppMode::Files, AppMode::Dashboard);
        assert_eq!(
            layout.panels(),
            &[
                AppMode::Agents,
                AppMode::Git,
                AppMode::Dashboard,
                AppMode::Files
            ]
        );
        layout.set_enabled(AppMode::Git, false);
        layout.move_panel_to(AppMode::Git, AppMode::Agents);
        assert_eq!(
            layout.panels(),
            &[AppMode::Agents, AppMode::Dashboard, AppMode::Files]
        );
    }

    #[test]
    fn old_hidden_positions_load_as_disabled() {
        let json = r#"{"version":1,"layout":{"panels":["agents"],"waiting_agents":"hidden"}}"#;
        let layout = WorkspaceLayout::import(json).unwrap();
        assert_eq!(layout.waiting_agents(), PanelPosition::Disabled);
        assert!(layout
            .export()
            .unwrap()
            .contains("\"waiting_agents\": \"disabled\""));
    }

    #[test]
    fn old_file_sidebar_setting_does_not_remove_files_from_the_top_bar() {
        let json = r#"{"version":1,"layout":{"panels":["agents","git"],"waiting_agents":"right","file_explorer":"left"}}"#;
        let layout = WorkspaceLayout::import(json).unwrap();
        assert_eq!(
            layout.panels(),
            &[AppMode::Agents, AppMode::Git, AppMode::Files]
        );
        assert_eq!(layout.waiting_agents(), PanelPosition::Right);
        assert!(!layout.export().unwrap().contains("file_explorer"));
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
        assert!(!ws.layout.is_enabled(AppMode::Files));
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
            assert_eq!(ws.layout, WorkspaceLayout::default());
        }
    }
}
