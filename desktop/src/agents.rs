//! Agent CLI providers and how a terminal launches them.

use crate::state::{home_dir, AgentProfile, Settings, TerminalPreset};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use uuid::Uuid;

pub mod otel;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Claude,
    Codex,
    Gemini,
}

impl Provider {
    pub const ALL: [Provider; 3] = [Provider::Claude, Provider::Codex, Provider::Gemini];

    pub fn key(self) -> &'static str {
        match self {
            Provider::Claude => "claude",
            Provider::Codex => "codex",
            Provider::Gemini => "gemini",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Provider::Claude => "Claude",
            Provider::Codex => "Codex",
            Provider::Gemini => "Gemini",
        }
    }

    /// Name of the CLI product, for section titles.
    pub fn product(self) -> &'static str {
        match self {
            Provider::Claude => "Claude Code",
            Provider::Codex => "Codex",
            Provider::Gemini => "Gemini CLI",
        }
    }

    pub fn env_var(self) -> &'static str {
        match self {
            Provider::Claude => "CLAUDE_CONFIG_DIR",
            Provider::Codex => "CODEX_HOME",
            // Gemini CLI uses it as the home folder and keeps its data in `.gemini` below it.
            Provider::Gemini => "GEMINI_CLI_HOME",
        }
    }

    pub fn skip_permissions_flag(self) -> &'static str {
        match self {
            Provider::Claude => "--dangerously-skip-permissions",
            Provider::Codex => "--dangerously-bypass-approvals-and-sandbox",
            Provider::Gemini => "--approval-mode=yolo",
        }
    }

    pub fn dir_prefix(self) -> &'static str {
        match self {
            Provider::Claude => ".claude-",
            Provider::Codex => ".codex-",
            Provider::Gemini => ".gemini-",
        }
    }

    pub fn default_dir(self) -> PathBuf {
        home_dir().join(match self {
            Provider::Claude => ".claude",
            Provider::Codex => ".codex",
            Provider::Gemini => ".gemini",
        })
    }

    /// The footer can read this provider's usage limits.
    pub fn has_usage(self) -> bool {
        !matches!(self, Provider::Gemini)
    }

    /// The CLI accepts the id of a new session (`--session-id`).
    fn takes_session_id(self) -> bool {
        matches!(self, Provider::Claude | Provider::Gemini)
    }
}

impl AgentProfile {
    /// Folder with the CLI's own files (sessions, settings) for this account.
    pub fn data_dir(&self) -> PathBuf {
        match (self.provider, self.builtin) {
            (_, true) => self.provider.default_dir(),
            (Provider::Gemini, false) => self.dir.join(".gemini"),
            (_, false) => self.dir.clone(),
        }
    }
}

/// What a new terminal runs.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Launch {
    Shell,
    Preset(TerminalPreset),
    Agent(AgentProfile),
}

/// A resolved process: program, arguments and extra environment.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProcessSpec {
    pub program: String,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
    pub title: String,
    /// cmd.exe needs its command line as typed, with the original inner quotes.
    #[serde(default)]
    pub windows_verbatim_args: bool,
}

pub fn default_shell(settings: &Settings) -> String {
    if let Some(shell) = settings.shell.as_ref().filter(|s| !s.trim().is_empty()) {
        return shell.clone();
    }
    if cfg!(windows) {
        "powershell.exe".into()
    } else {
        std::env::var("SHELL").ok().filter(|shell| !shell.is_empty()).unwrap_or_else(|| {
            if cfg!(target_os = "macos") {
                "/bin/zsh".into()
            } else if std::path::Path::new("/bin/bash").is_file() {
                "/bin/bash".into()
            } else {
                "/bin/sh".into()
            }
        })
    }
}

/// `session_id`: Claude Code session to create, so its log can be found.
pub fn process_spec(launch: &Launch, settings: &Settings, session_id: Option<&str>) -> ProcessSpec {
    build_process_spec(launch, settings, session_id, false)
}

/// Codex can open its session picker when the pane predates thread tracking.
pub fn resume_spec(profile: &AgentProfile, settings: &Settings, id: Option<Uuid>) -> ProcessSpec {
    let id = id.map(|id| id.to_string());
    build_process_spec(&Launch::Agent(profile.clone()), settings, id.as_deref(), true)
}

fn build_process_spec(
    launch: &Launch, settings: &Settings, session_id: Option<&str>, resume: bool,
) -> ProcessSpec {
    let shell = default_shell(settings);
    let mut env = HashMap::from([
        ("TERM".to_string(), "xterm-256color".to_string()),
        ("COLORTERM".to_string(), "truecolor".to_string()),
        ("TERM_PROGRAM".to_string(), "Superior".to_string()),
    ]);
    match launch {
        Launch::Shell => interactive_shell(shell, None, env),
        Launch::Preset(preset) if preset.command.trim().is_empty() => {
            interactive_shell(shell, Some(preset.name.clone()), env)
        }
        Launch::Preset(preset) => {
            let (program, args, windows_verbatim_args) = if cfg!(windows) {
                let comspec = std::env::var("COMSPEC").ok().filter(|path| !path.trim().is_empty());
                let (program, args) = cmd_command(comspec.as_deref().unwrap_or("cmd.exe"), &preset.command);
                (program, args, true)
            } else {
                (shell, vec!["-l".into(), "-c".into(), preset.command.clone()], false)
            };
            ProcessSpec { program, args, env, title: preset.name.clone(), windows_verbatim_args }
        }
        Launch::Agent(profile) => {
            env.insert("SUPERIOR_AGENT_PROVIDER".into(), profile.provider.key().into());
            // The default profile must not set the env var: a custom
            // CLAUDE_CONFIG_DIR changes where the CLI stores its credentials.
            if !profile.builtin {
                env.insert(profile.provider.env_var().into(), profile.dir.display().to_string());
            }
            let mut command = profile.provider.key().to_string();
            if resume {
                match profile.provider {
                    Provider::Claude => command.push_str(" --resume"),
                    Provider::Codex => command.push_str(" resume"),
                    Provider::Gemini => unreachable!("Gemini resume is not supported"),
                }
                if let Some(id) = session_id {
                    command.push(' ');
                    command.push_str(id);
                }
            }
            if settings.skip_permissions {
                command.push(' ');
                command.push_str(profile.provider.skip_permissions_flag());
            }
            if let Some(model) = profile.model.as_deref().filter(|m| valid_model(m)) {
                // Single quotes keep `[1m]` literal in POSIX shells and PowerShell.
                command.push_str(&format!(" --model '{model}'"));
            }
            if profile.provider == Provider::Codex {
                // Ask the TUI to include its thread label so panes in the
                // same directory can be identified without guessing by time.
                // Literal TOML strings avoid inner double quotes that legacy
                // Windows PowerShell removes when invoking a native command.
                command.push_str(r#" -c "tui.terminal_title=['spinner','app-name','thread']""#);
            }
            if let (true, Some(id)) = (!resume && profile.provider.takes_session_id(), session_id) {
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
            ProcessSpec { program: shell, args, env, title: profile.label(), windows_verbatim_args: false }
        }
    }
}

/// A model name the CLIs accept: an alias or a full id such as
/// `claude-opus-5-5[1m]`. Nothing a shell could read as code.
pub fn valid_model(model: &str) -> bool {
    !model.is_empty()
        && model.len() <= 100
        && model.chars().all(|c| c.is_ascii_alphanumeric() || "-._:/[]@".contains(c))
}

/// Short model names to offer for `profile`, best first. Claude Code takes
/// aliases; Codex lists its models in a cache in the account's folder.
pub fn model_suggestions(profile: &AgentProfile) -> Vec<String> {
    match profile.provider {
        Provider::Claude => ["fable", "opus", "sonnet", "haiku"].map(String::from).to_vec(),
        Provider::Codex => std::fs::read_to_string(profile.data_dir().join("models_cache.json"))
            .map(|text| codex_models(&text))
            .unwrap_or_default(),
        Provider::Gemini => Vec::new(),
    }
}

/// The models Codex shows in its own picker, by priority.
fn codex_models(cache: &str) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(cache) else { return Vec::new() };
    let mut models: Vec<(i64, String)> = value["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["visibility"] == "list")
        .filter_map(|m| Some((m["priority"].as_i64().unwrap_or(i64::MAX), m["slug"].as_str()?.to_string())))
        .filter(|(_, slug)| valid_model(slug))
        .collect();
    models.sort();
    models.into_iter().map(|(_, slug)| slug).take(6).collect()
}

fn interactive_shell(shell: String, title: Option<String>, env: HashMap<String, String>) -> ProcessSpec {
    ProcessSpec {
        args: if cfg!(windows) { vec!["-NoLogo".into()] } else { vec!["-l".into()] },
        title: title.unwrap_or_else(|| shell_name(&shell)),
        program: shell,
        env,
        windows_verbatim_args: false,
    }
}

fn cmd_command(comspec: &str, command: &str) -> (String, Vec<String>) {
    // Alacritty appends the executable directly to the CreateProcessW command line.
    let program = comspec.trim().trim_matches('"');
    let program = if program.contains(char::is_whitespace) { format!("\"{program}\"") } else { program.into() };
    (program, vec!["/d".into(), "/s".into(), "/c".into(), format!("\"{command}\"")])
}

fn shell_name(shell: &str) -> String {
    std::path::Path::new(shell)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Terminal".into())
}

#[cfg(test)]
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
            model: None,
        }
    }

    #[test]
    #[cfg(unix)]
    fn custom_profile_sets_config_dir() {
        let settings = Settings { shell: Some("/bin/zsh".into()), ..Settings::default() };
        let spec = process_spec(&Launch::Agent(profile(false)), &settings, None);
        assert_eq!(spec.env.get("CLAUDE_CONFIG_DIR").map(String::as_str), Some("/h/.claude-work"));
        assert!(spec.args[3].starts_with("claude --dangerously-skip-permissions;"));
        assert_eq!(spec.title, "Claude · work");
    }

    #[test]
    #[cfg(unix)]
    fn a_chosen_model_goes_to_the_cli() {
        let settings = Settings { shell: Some("/bin/zsh".into()), skip_permissions: false, ..Settings::default() };
        let chosen = AgentProfile { model: Some("claude-opus-5-5[1m]".into()), ..profile(true) };
        let spec = process_spec(&Launch::Agent(chosen), &settings, None);
        assert!(spec.args[3].starts_with("claude --model 'claude-opus-5-5[1m]';"));
        let unsafe_name = AgentProfile { model: Some("x'; rm -rf ~".into()), ..profile(true) };
        assert!(process_spec(&Launch::Agent(unsafe_name), &settings, None).args[3].starts_with("claude;"));
    }

    #[test]
    fn codex_offers_its_listed_models_by_priority() {
        let cache = r#"{"models":[{"slug":"b","priority":2,"visibility":"list"},{"slug":"hidden","priority":0,"visibility":"hide"},{"slug":"a","priority":1,"visibility":"list"}]}"#;
        assert_eq!(codex_models(cache), ["a", "b"]);
        assert!(codex_models("not json").is_empty());
    }

    #[test]
    #[cfg(unix)]
    fn builtin_profile_keeps_default_dir() {
        let settings = Settings { shell: Some("/bin/zsh".into()), skip_permissions: false, ..Settings::default() };
        let spec = process_spec(&Launch::Agent(profile(true)), &settings, None);
        assert!(!spec.env.contains_key("CLAUDE_CONFIG_DIR"));
        assert!(spec.args[3].starts_with("claude;"));
    }

    #[test]
    #[cfg(unix)]
    fn gemini_profile_sets_its_home_and_session() {
        let settings = Settings { shell: Some("/bin/zsh".into()), ..Settings::default() };
        let profile = AgentProfile { provider: Provider::Gemini, dir: PathBuf::from("/h/.gemini-work"), ..profile(false) };
        let spec = process_spec(&Launch::Agent(profile.clone()), &settings, Some("0f3c9a2e-1111-2222-3333-444455556666"));
        assert_eq!(spec.env.get("GEMINI_CLI_HOME").map(String::as_str), Some("/h/.gemini-work"));
        assert!(spec.args[3].starts_with("gemini --approval-mode=yolo --session-id 0f3c9a2e-1111-2222-3333-444455556666;"));
        assert_eq!(profile.data_dir(), PathBuf::from("/h/.gemini-work/.gemini"));
        assert_eq!(AgentProfile { builtin: true, ..profile }.data_dir(), Provider::Gemini.default_dir());
    }

    #[test]
    #[cfg(unix)]
    fn resume_uses_the_saved_provider_account_and_exact_id() {
        let settings = Settings { shell: Some("/bin/zsh".into()), skip_permissions: false, ..Settings::default() };
        let id = Uuid::new_v4();
        let claude = profile(false);
        let spec = resume_spec(&claude, &settings, Some(id));
        assert!(spec.args[3].starts_with(&format!("claude --resume {id};")));
        assert_eq!(spec.env["CLAUDE_CONFIG_DIR"], "/h/.claude-work");

        let codex = AgentProfile { provider: Provider::Codex, dir: "/h/.codex-work".into(), ..claude };
        let spec = resume_spec(&codex, &settings, Some(id));
        assert!(spec.args[3].starts_with(&format!("codex resume {id} -c ")));
        assert_eq!(spec.env["CODEX_HOME"], "/h/.codex-work");
        let picker = resume_spec(&codex, &settings, None);
        assert!(picker.args[3].starts_with("codex resume -c "));
    }

    #[test]
    fn codex_receives_the_terminal_title_as_a_toml_array() {
        let settings = Settings { skip_permissions: false, ..Settings::default() };
        let codex = AgentProfile { provider: Provider::Codex, ..profile(true) };
        let spec = process_spec(&Launch::Agent(codex), &settings, None);
        let command = &spec.args[3];
        let output = if cfg!(windows) {
            std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command"])
                .arg(command.replacen("codex", "cmd.exe /d /c echo", 1))
                .output()
        } else {
            let (command, _) = command.split_once("; exec ").unwrap();
            std::process::Command::new("/bin/sh")
                .arg("-c")
                .arg(format!(r#"codex() {{ printf '%s\n' "$@"; }}; {command}"#))
                .output()
        }
        .unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let stdout = String::from_utf8(output.stdout).unwrap();
        let mut args = stdout.split_ascii_whitespace();
        assert_eq!(args.next(), Some("-c"));
        let config: toml::Value = toml::from_str(args.next().unwrap()).unwrap();
        assert_eq!(
            config["tui"]["terminal_title"].as_array().unwrap().iter()
                .map(|item| item.as_str().unwrap()).collect::<Vec<_>>(),
            ["spinner", "app-name", "thread"],
        );
        assert_eq!(args.next(), None);
    }

    #[test]
    fn cmd_keeps_inner_quotes_for_native_and_wsl_commands() {
        let native = r#"set "PRESET_VALUE=two words"&& set PRESET_VALUE"#;
        let (program, args) = cmd_command(r"C:\Windows Kits\cmd.exe", native);
        assert_eq!(program, r#""C:\Windows Kits\cmd.exe""#);
        assert_eq!(args, ["/d", "/s", "/c", r#""set "PRESET_VALUE=two words"&& set PRESET_VALUE""#]);

        let wsl = r#"wsl.exe -d Ubuntu --exec bash -lic "npm run dev""#;
        let (program, args) = cmd_command("cmd.exe", wsl);
        assert_eq!(program, "cmd.exe");
        assert_eq!(args[3], r#""wsl.exe -d Ubuntu --exec bash -lic "npm run dev"""#);
    }

    #[test]
    fn presets_use_platform_shell_and_keep_their_title() {
        let preset = TerminalPreset::from_fields(None, "Logs", "", "npm run dev").unwrap();
        let settings = Settings::default();
        let spec = process_spec(&Launch::Preset(preset), &settings, None);
        assert_eq!(spec.title, "Logs");
        if cfg!(windows) {
            assert_eq!(spec.args, ["/d", "/s", "/c", "\"npm run dev\""]);
            assert!(spec.windows_verbatim_args);
        } else {
            assert_eq!(spec.program, default_shell(&settings));
            assert_eq!(spec.args, ["-l", "-c", "npm run dev"]);
            assert!(!spec.windows_verbatim_args);
        }

        let blank = TerminalPreset::from_fields(None, "Plain", "", " ").unwrap();
        let interactive = process_spec(&Launch::Preset(blank), &settings, None);
        let shell = process_spec(&Launch::Shell, &settings, None);
        assert_eq!(interactive.title, "Plain");
        assert_eq!(interactive.program, shell.program);
        assert_eq!(interactive.args, shell.args);
        assert!(!interactive.windows_verbatim_args);
    }
}
