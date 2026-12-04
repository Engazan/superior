use crate::agents::{otel, Launch};
use crate::panes::PaneNode;
use crate::state::{app_dir, Target};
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
    pub endpoint: Endpoint,
    pub show_chat: bool,
    pub otel_status: otel::Status,
    #[serde(default)]
    pub agent_activity: AgentActivity,
}

#[derive(Serialize, Deserialize)]
pub struct Layout {
    pub target: Target,
    pub sessions: Vec<Session>,
    pub tree: Option<PaneNode>,
    pub focused: Option<u64>,
    pub maximized: Option<u64>,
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
    fn layout_keeps_split_ids_and_focused_pane() {
        let layout = Layout {
            target: Target {
                workspace: "workspace".into(),
                worktree: Some("worktree".into()),
            },
            sessions: Vec::new(),
            tree: Some(PaneNode::Leaf(2).insert(2, 4, Direction::Bottom, 5)),
            focused: Some(4),
            maximized: Some(2),
        };
        let dir = std::env::temp_dir().join(format!("superior-layout-{}", Uuid::new_v4()));
        write(&dir, &serde_json::to_vec(&[&layout]).unwrap()).unwrap();
        let data = fs::read(dir.join("terminal-sessions.json")).unwrap();
        fs::remove_dir_all(dir).unwrap();
        let restored: Vec<Layout> = serde_json::from_slice(&data).unwrap();
        assert_eq!(restored[0].target, layout.target);
        assert_eq!(restored[0].tree, layout.tree);
        assert_eq!(restored[0].tree.as_ref().unwrap().max_id(), 5);
        assert_eq!(restored[0].focused, layout.focused);
        assert_eq!(restored[0].maximized, layout.maximized);
    }
}
