//! Agent CLI providers and how a terminal launches them.

use crate::state::{home_dir, AgentProfile, Settings};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

pub mod otel;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Claude,
    Codex,
}

impl Provider {
    pub const ALL: [Provider; 2] = [Provider::Claude, Provider::Codex];

    pub fn key(self) -> &'static str {
        match self {
            Provider::Claude => "claude",
            Provider::Codex => "codex",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Provider::Claude => "Claude",
            Provider::Codex => "Codex",
        }
    }

    pub fn env_var(self) -> &'static str {
        match self {
            Provider::Claude => "CLAUDE_CONFIG_DIR",
            Provider::Codex => "CODEX_HOME",
        }
    }

    pub fn skip_permissions_flag(self) -> &'static str {
        match self {
            Provider::Claude => "--dangerously-skip-permissions",
            Provider::Codex => "--dangerously-bypass-approvals-and-sandbox",
        }
    }

    pub fn dir_prefix(self) -> &'static str {
        match self {
            Provider::Claude => ".claude-",
            Provider::Codex => ".codex-",
        }
    }

    pub fn default_dir(self) -> PathBuf {
        home_dir().join(match self {
            Provider::Claude => ".claude",
            Provider::Codex => ".codex",
        })
    }
}

/// What a new terminal runs.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Launch {
    Shell,
    Agent(AgentProfile),
}

/// A resolved process: program, arguments and extra environment.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProcessSpec {
    pub program: String,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
    pub title: String,
}

pub fn default_shell(settings: &Settings) -> String {
    if let Some(shell) = settings.shell.as_ref().filter(|s| !s.trim().is_empty()) {
        return shell.clone();
    }
    if cfg!(windows) {
        "powershell.exe".into()
    } else {
        std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into())
    }
}

/// `session_id`: Claude Code session to create, so its log can be found.
pub fn process_spec(launch: &Launch, settings: &Settings, session_id: Option<&str>) -> ProcessSpec {
    let shell = default_shell(settings);
    let mut env = HashMap::from([
        ("TERM".to_string(), "xterm-256color".to_string()),
        ("COLORTERM".to_string(), "truecolor".to_string()),
        ("TERM_PROGRAM".to_string(), "Superior".to_string()),
    ]);
    match launch {
        Launch::Shell => ProcessSpec {
            args: if cfg!(windows) { vec!["-NoLogo".into()] } else { vec!["-l".into()] },
            title: shell_name(&shell),
            program: shell,
            env,
        },
        Launch::Agent(profile) => {
            // The default profile must not set the env var: a custom
            // CLAUDE_CONFIG_DIR changes where the CLI stores its credentials.
            if !profile.builtin {
                env.insert(profile.provider.env_var().into(), profile.dir.display().to_string());
            }
            let mut command = profile.provider.key().to_string();
            if settings.skip_permissions {
                command.push(' ');
                command.push_str(profile.provider.skip_permissions_flag());
            }
            if let (Provider::Claude, Some(id)) = (profile.provider, session_id) {
                if id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
                    command.push_str(" --session-id ");
                    command.push_str(id);
                }
            }
            let args = if cfg!(windows) {
                vec!["-NoLogo".into(), "-NoExit".into(), "-Command".into(), command]
            } else {
                // An interactive login shell loads the user's PATH (nvm, brew, …).
                // After the agent exits, the tab stays open in a plain shell.
                let quoted = shell.replace('\'', r"'\''");
                vec!["-l".into(), "-i".into(), "-c".into(), format!("{command}; exec '{quoted}' -l")]
            };
            ProcessSpec { program: shell, args, env, title: profile.label() }
        }
    }
}

fn shell_name(shell: &str) -> String {
    std::path::Path::new(shell)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Terminal".into())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn profile(builtin: bool) -> AgentProfile {
        AgentProfile {
            id: "p".into(),
            provider: Provider::Claude,
            name: "work".into(),
            dir: PathBuf::from("/h/.claude-work"),
            builtin,
            show_usage: true,
        }
    }

    #[test]
    fn custom_profile_sets_config_dir() {
        let settings = Settings { shell: Some("/bin/zsh".into()), ..Settings::default() };
        let spec = process_spec(&Launch::Agent(profile(false)), &settings, None);
        assert_eq!(spec.env.get("CLAUDE_CONFIG_DIR").map(String::as_str), Some("/h/.claude-work"));
        assert!(spec.args[3].starts_with("claude --dangerously-skip-permissions;"));
        assert_eq!(spec.title, "Claude · work");
    }

    #[test]
    fn builtin_profile_keeps_default_dir() {
        let settings = Settings { shell: Some("/bin/zsh".into()), skip_permissions: false, ..Settings::default() };
        let spec = process_spec(&Launch::Agent(profile(true)), &settings, None);
        assert!(!spec.env.contains_key("CLAUDE_CONFIG_DIR"));
        assert!(spec.args[3].starts_with("claude;"));
    }
}
