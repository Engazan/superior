use super::{default_shell, Provider};
use crate::state::{AgentProfile, Settings};
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Status {
    Shell,
    Checking,
    Active,
    Managed,
    Configured,
    Off,
    Unknown,
}

pub fn check(profile: &AgentProfile, cwd: &Path, settings: &Settings) -> Status {
    let dir = if profile.builtin {
        profile.provider.default_dir()
    } else {
        profile.dir.clone()
    };
    match profile.provider {
        Provider::Claude => claude_status(&dir, claude_managed_dir().as_deref()),
        Provider::Codex => match codex_effective_config(profile, cwd, settings) {
            Some(config) if codex_otel_configured(&config) => Status::Active,
            Some(_) => Status::Off,
            None => {
                let configured = fs::read_to_string(dir.join("config.toml"))
                    .ok()
                    .and_then(|contents| contents.parse::<toml::Table>().ok())
                    .and_then(|config| serde_json::to_value(config).ok())
                    .is_some_and(|config| codex_otel_configured(&config));
                if configured {
                    Status::Configured
                } else {
                    Status::Unknown
                }
            }
        },
    }
}

fn claude_managed_dir() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        Some("/Library/Application Support/ClaudeCode".into())
    } else if cfg!(windows) {
        Some(PathBuf::from(std::env::var_os("ProgramFiles")?).join("ClaudeCode"))
    } else if cfg!(target_os = "linux") {
        Some("/etc/claude-code".into())
    } else {
        None
    }
}

fn claude_status(dir: &Path, managed_dir: Option<&Path>) -> Status {
    const ENABLE: &str = "CLAUDE_CODE_ENABLE_TELEMETRY";
    let remote = dir.join("remote-settings.json");
    // Claude Code refreshes this account-scoped cache after startup.
    let fresh = fs::metadata(&remote)
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|modified| {
            modified
                .elapsed()
                .is_ok_and(|age| age < Duration::from_secs(86_400))
        });
    let managed_value = fresh
        .then(|| claude_setting(&remote, ENABLE))
        .flatten()
        .or_else(|| {
            let dir = managed_dir?;
            let mut drop_ins: Vec<_> = fs::read_dir(dir.join("managed-settings.d"))
                .into_iter()
                .flatten()
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
                .collect();
            drop_ins.sort();
            drop_ins
                .iter()
                .rev()
                .find_map(|path| claude_setting(path, ENABLE))
                .or_else(|| claude_setting(&dir.join("managed-settings.json"), ENABLE))
        });
    match managed_value.as_deref() {
        Some("1") => Status::Managed,
        Some(_) => Status::Unknown,
        None => {
            let enabled = claude_setting(&dir.join("settings.json"), ENABLE)
                .or_else(|| std::env::var(ENABLE).ok());
            if enabled.as_deref() == Some("1") {
                Status::Configured
            } else {
                Status::Unknown
            }
        }
    }
}

fn claude_setting(path: &Path, key: &str) -> Option<String> {
    let settings = serde_json::from_slice::<Value>(&fs::read(path).ok()?).ok()?;
    settings.get("env")?.get(key)?.as_str().map(str::to_owned)
}

fn codex_otel_configured(config: &Value) -> bool {
    let Some(otel) = config.get("otel") else {
        return false;
    };
    ["exporter", "trace_exporter", "metrics_exporter"]
        .into_iter()
        .any(|key| {
            let Some(exporter) = otel.get(key) else {
                return false;
            };
            if key == "metrics_exporter" && exporter.as_str() == Some("statsig") {
                return config
                    .pointer("/analytics/enabled")
                    .and_then(Value::as_bool)
                    != Some(false);
            }
            ["otlp-http", "otlp-grpc"].into_iter().any(|kind| {
                exporter
                    .get(kind)
                    .and_then(|options| options.get("endpoint"))
                    .and_then(Value::as_str)
                    .is_some_and(|endpoint| !endpoint.trim().is_empty())
            })
        })
}

fn codex_effective_config(
    profile: &AgentProfile,
    cwd: &Path,
    settings: &Settings,
) -> Option<Value> {
    // Use the same login shell as the pane so the CLI is on PATH in desktop launches.
    let mut command = Command::new(default_shell(settings));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
        command.args(["-NoLogo", "-Command", "codex app-server --listen stdio://"]);
    }
    #[cfg(not(windows))]
    command.args(["-l", "-i", "-c", "exec codex app-server --listen stdio://"]);
    if !profile.builtin {
        command.env(Provider::Codex.env_var(), &profile.dir);
    }
    command.current_dir(cwd);
    let response = read_codex_config(&mut command, cwd)?;
    response
        .get("config")
        .filter(|config| config.is_object())
        .cloned()
}

fn read_codex_config(command: &mut Command, cwd: &Path) -> Option<Value> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let result =
        (|| {
            let mut input = child.stdin.take()?;
            let output = child.stdout.take()?;
            let (send, receive) = mpsc::sync_channel(8);
            thread::Builder::new()
                .spawn(move || {
                    for line in BufReader::new(output).lines().map_while(Result::ok) {
                        if let Ok(message) = serde_json::from_str::<Value>(&line) {
                            if send.send(message).is_err() {
                                break;
                            }
                        }
                    }
                })
                .ok()?;
            let deadline = Instant::now() + Duration::from_secs(10);
            let response = |id| loop {
                let message = receive
                    .recv_timeout(deadline.checked_duration_since(Instant::now())?)
                    .ok()?;
                if message.get("id").and_then(Value::as_u64) == Some(id) {
                    break message.get("result").cloned();
                }
            };
            writeln!(input, "{}", json!({
            "id": 1, "method": "initialize",
            "params": {"clientInfo": {"name": "superior", "version": env!("CARGO_PKG_VERSION")}}
        })).ok()?;
            response(1)?;
            writeln!(input, "{}", json!({"method": "initialized"})).ok()?;
            writeln!(
                input,
                "{}",
                json!({"id": 2, "method": "config/read", "params": {"cwd": cwd}})
            )
            .ok()?;
            response(2)
        })();
    let _ = child.kill();
    let _ = child.wait();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_checks_the_profile_cache_and_managed_file_precedence() {
        let root = std::env::temp_dir().join(format!("superior-otel-{}", uuid::Uuid::new_v4()));
        let profile = root.join("profile");
        let managed = root.join("managed");
        let drop_ins = managed.join("managed-settings.d");
        fs::create_dir_all(&profile).unwrap();
        fs::create_dir_all(&drop_ins).unwrap();
        let on = r#"{"env":{"CLAUDE_CODE_ENABLE_TELEMETRY":"1"}}"#;
        let off = r#"{"env":{"CLAUDE_CODE_ENABLE_TELEMETRY":"0"}}"#;
        fs::write(profile.join("settings.json"), off).unwrap();
        assert_eq!(claude_status(&profile, Some(&managed)), Status::Unknown);
        fs::write(managed.join("managed-settings.json"), on).unwrap();
        assert_eq!(claude_status(&profile, Some(&managed)), Status::Managed);
        fs::write(drop_ins.join("10-otel.json"), off).unwrap();
        assert_eq!(claude_status(&profile, Some(&managed)), Status::Unknown);
        fs::write(profile.join("remote-settings.json"), on).unwrap();
        assert_eq!(claude_status(&profile, Some(&managed)), Status::Managed);
        assert_eq!(claude_status(&profile, None), Status::Managed);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn codex_otel_requires_an_enabled_exporter() {
        assert!(!codex_otel_configured(&json!({})));
        assert!(!codex_otel_configured(
            &json!({"otel": {"exporter": "none"}})
        ));
        assert!(codex_otel_configured(&json!({
            "otel": {"trace_exporter": {"otlp-grpc": {"endpoint": "http://localhost:4317"}}}
        })));
        assert!(!codex_otel_configured(&json!({
            "otel": {"metrics_exporter": "statsig"}, "analytics": {"enabled": false}
        })));
    }

    #[cfg(unix)]
    #[test]
    fn codex_reads_effective_config_over_stdio() {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", r#"
            read -r request
            case "$request" in *'"method":"initialize"'*) ;; *) exit 1 ;; esac
            echo '{"id":1,"result":{}}'
            read -r notification
            case "$notification" in *'"method":"initialized"'*) ;; *) exit 1 ;; esac
            read -r request
            case "$request" in *'"method":"config/read"'*) ;; *) exit 1 ;; esac
            echo '{"method":"config/notification"}'
            echo '{"id":2,"result":{"config":{"otel":{"metrics_exporter":{"otlp-grpc":{"endpoint":"http://localhost:4317"}}}}}}'
        "#]);
        let result = read_codex_config(&mut command, Path::new("/tmp")).unwrap();
        assert!(codex_otel_configured(&result["config"]));
    }
}
