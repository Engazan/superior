use crate::agents::{otel, Launch};
use crate::panes::PaneNode;
use crate::state::{app_dir, Target};
use crate::ui::tabs::Tab;
use crate::terminal::agent_activity::AgentActivity;
use crate::terminal::daemon::Endpoint;
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use uuid::Uuid;

#[derive(Serialize, Deserialize)]
pub struct Session {
    pub id: u64,
    pub uuid: String,
    pub launch: Launch,
    pub title: String,
    pub endpoint: Option<Endpoint>,
    #[serde(default)]
    pub codex_thread: Option<Uuid>,
    pub show_chat: bool,
    pub otel_status: otel::Status,
    #[serde(default)]
    pub agent_activity: AgentActivity,
    /// Start time in ms since the Unix epoch; 0 for terminals saved before it.
    #[serde(default)]
    pub created_at: i64,
    /// The agent that started this one, and its role (`superior agent start`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead: Option<(String, Option<String>)>,
}

#[derive(Serialize, Deserialize)]
pub struct Layout {
    pub target: Target,
    pub sessions: Vec<Session>,
    #[serde(default)]
    pub tabs: Vec<Tab>,
    #[serde(default)]
    pub active_tab: usize,
    /// Layout of the active tab, for versions from before tabs. A file
    /// without `tabs` is read into one tab.
    #[serde(default)]
    pub tree: Option<PaneNode>,
    #[serde(default)]
    pub focused: Option<u64>,
    #[serde(default)]
    pub maximized: Option<u64>,
}

impl Layout {
    /// The highest pane, split or tab id in this layout.
    pub fn max_id(&self) -> u64 {
        let tree = |t: &Option<PaneNode>| t.as_ref().map_or(0, PaneNode::max_id);
        let tabs = self.tabs.iter().map(|t| t.id.max(tree(&t.tree)));
        let sessions = self.sessions.iter().map(|s| s.id);
        tabs.chain(sessions).fold(tree(&self.tree), u64::max)
    }

    /// Tabs of this layout; a file from before tabs gives one tab.
    pub fn take_tabs(&mut self, next_id: impl FnOnce() -> u64) -> Vec<Tab> {
        if self.tabs.is_empty() && self.tree.is_some() {
            return vec![Tab {
                id: next_id(),
                name: None,
                tree: self.tree.take(),
                focused: self.focused.take(),
                maximized: self.maximized.take(),
                color: None,
            }];
        }
        std::mem::take(&mut self.tabs)
    }
}

pub fn load() -> io::Result<Vec<Layout>> {
    match fs::read(app_dir().join("terminal-sessions.json")) {
        Ok(data) => Ok(serde_json::from_slice(&data)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

pub fn save(layouts: &[Layout]) -> io::Result<()> {
    write(&app_dir(), &serde_json::to_vec(layouts)?)
}

fn write(dir: &Path, contents: &[u8]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let temp = dir.join(format!("terminal-sessions-{}.tmp", Uuid::new_v4()));
    let result = (|| {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            // The file contains credentials for the user's terminal processes.
            options.mode(0o600);
        }
        let mut file = options.open(&temp)?;
        file.write_all(contents)?;
        drop(file);
        fs::rename(&temp, dir.join("terminal-sessions.json"))
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

/// Only the desktop owns the layout file. The terminal daemons never lock it.
pub fn lock() -> io::Result<File> {
    let dir = app_dir();
    fs::create_dir_all(&dir)?;
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("terminal-sessions.lock"))?;
    file.try_lock()?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panes::Direction;

    #[test]
    fn layout_keeps_tabs_split_ids_and_focused_pane() {
        let tab = Tab {
            id: 7,
            name: Some("review".into()),
            tree: Some(PaneNode::Leaf(2).insert(2, 4, Direction::Bottom, 5)),
            focused: Some(4),
            maximized: Some(2),
            color: Some(crate::ui::tabs::TabColor::Blue),
        };
        let layout = Layout {
            target: Target {
                workspace: "workspace".into(),
                worktree: Some("worktree".into()),
            },
            sessions: Vec::new(),
            tabs: vec![Tab::new(1), tab.clone()],
            active_tab: 1,
            tree: None,
            focused: None,
            maximized: None,
        };
        let dir = std::env::temp_dir().join(format!("superior-layout-{}", Uuid::new_v4()));
        write(&dir, &serde_json::to_vec(&[&layout]).unwrap()).unwrap();
        let data = fs::read(dir.join("terminal-sessions.json")).unwrap();
        fs::remove_dir_all(dir).unwrap();
        let mut restored: Vec<Layout> = serde_json::from_slice(&data).unwrap();
        assert_eq!(restored[0].target, layout.target);
        assert_eq!(restored[0].active_tab, 1);
        let tabs = restored[0].take_tabs(|| unreachable!());
        assert_eq!(tabs[1], tab);
        assert_eq!(tabs[1].tree.as_ref().unwrap().max_id(), 5);
    }

    #[test]
    fn layout_from_before_tabs_becomes_one_tab() {
        let tree = PaneNode::Leaf(2).insert(2, 4, Direction::Right, 5);
        let json = serde_json::json!({
            "target": { "workspace": "workspace", "worktree": null },
            "sessions": [],
            "tree": tree,
            "focused": 4,
            "maximized": null,
        });
        let mut layout: Layout = serde_json::from_value(json).unwrap();
        let tabs = layout.take_tabs(|| 9);
        assert_eq!(tabs, vec![Tab { id: 9, name: None, tree: Some(tree), focused: Some(4), maximized: None, color: None }]);
        assert_eq!(layout.active_tab, 0);
    }

    #[test]
    fn saved_pane_accepts_legacy_endpoints_and_persists_offline_thread_identity() {
        let thread = Uuid::new_v4();
        let mut saved = serde_json::json!({
            "id": 4,
            "uuid": Uuid::new_v4().to_string(),
            "launch": "Shell",
            "title": "Saved pane",
            "endpoint": { "port": 1234, "token": vec![0; 32] },
            "show_chat": false,
            "otel_status": "Shell",
        });
        let legacy: Session = serde_json::from_value(saved.clone()).unwrap();
        assert!(legacy.endpoint.is_some());
        assert_eq!(legacy.codex_thread, None);

        saved["endpoint"] = serde_json::Value::Null;
        saved["codex_thread"] = serde_json::json!(thread);
        let offline: Session = serde_json::from_value(saved).unwrap();
        let serialized = serde_json::to_value(offline).unwrap();
        assert!(serialized["endpoint"].is_null());
        assert_eq!(serialized["codex_thread"], serde_json::json!(thread));
    }
}
