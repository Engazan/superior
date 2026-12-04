//! Chat view of an agent terminal: follows the agent's own session log
//! (Claude Code `projects/<cwd>/<session>.jsonl`, Codex `sessions/…/rollout-*.jsonl`)
//! and turns it into chat messages. Messages typed in the chat go to the
//! same terminal, so the chat and the terminal show one conversation.

use crate::agents::Provider;
use serde_json::Value;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Read at most this much of a log per poll, so one poll stays short.
const CHUNK: u64 = 4 * 1024 * 1024;
const MAX_TEXT: usize = 200_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatKind {
    User,
    Assistant,
    Tool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatItem {
    pub kind: ChatKind,
    /// Tool name for tool calls.
    pub title: String,
    pub text: String,
}

impl ChatItem {
    fn new(kind: ChatKind, title: &str, text: &str) -> Self {
        let mut text = text.trim().to_string();
        if text.len() > MAX_TEXT {
            let mut cut = MAX_TEXT;
            while !text.is_char_boundary(cut) {
                cut -= 1;
            }
            text.truncate(cut);
            text.push('…');
        }
        Self { kind, title: title.to_string(), text }
    }
}

/// One line of a tool's input: the command, the file, or the pattern.
fn tool_summary(input: &Value) -> String {
    for key in ["command", "cmd", "file_path", "path", "pattern", "url", "query", "description", "prompt"] {
        let value = &input[key];
        if let Some(s) = value.as_str() {
            return s.lines().next().unwrap_or("").to_string();
        }
        if let Some(parts) = value.as_array() {
            let joined: Vec<&str> = parts.iter().filter_map(Value::as_str).collect();
            if !joined.is_empty() {
                return joined.join(" ");
            }
        }
    }
    String::new()
}

/// Text the user typed, without the CLI's own wrappers. `None` hides the message.
fn user_text(text: &str) -> Option<String> {
    let t = text.trim();
    if let Some(start) = t.find("<command-name>") {
        let rest = &t[start + "<command-name>".len()..];
        let name = rest.split("</command-name>").next().unwrap_or("").trim();
        let args = t
            .split("<command-args>")
            .nth(1)
            .and_then(|a| a.split("</command-args>").next())
            .map(str::trim)
            .filter(|a| !a.is_empty());
        return Some(match args {
            Some(a) => format!("{name} {a}"),
            None => name.to_string(),
        });
    }
    let hidden = ["<local-command", "<system-reminder>", "<environment_context>", "<user_instructions>", "<turn_aborted>", "Caveat:", "# AGENTS.md"];
    if t.is_empty() || hidden.iter().any(|h| t.starts_with(h)) {
        return None;
    }
    Some(t.to_string())
}

/// Messages of one Claude Code log line.
pub fn parse_claude(line: &Value) -> Vec<ChatItem> {
    if line["isSidechain"].as_bool() == Some(true) || line["isMeta"].as_bool() == Some(true) {
        return Vec::new();
    }
    let content = &line["message"]["content"];
    match line["type"].as_str() {
        Some("user") => {
            if let Some(text) = content.as_str() {
                return user_text(text).map(|t| vec![ChatItem::new(ChatKind::User, "", &t)]).unwrap_or_default();
            }
            let texts: Vec<&str> = content
                .as_array()
                .map(|blocks| blocks.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect())
                .unwrap_or_default();
            user_text(&texts.join("\n")).map(|t| vec![ChatItem::new(ChatKind::User, "", &t)]).unwrap_or_default()
        }
        Some("assistant") => content
            .as_array()
            .map(|blocks| {
                blocks
                    .iter()
                    .filter_map(|b| match b["type"].as_str() {
                        Some("text") => b["text"].as_str().filter(|t| !t.trim().is_empty()).map(|t| ChatItem::new(ChatKind::Assistant, "", t)),
                        Some("tool_use") => {
                            let name = b["name"].as_str().unwrap_or("Tool");
                            Some(ChatItem::new(ChatKind::Tool, name, &tool_summary(&b["input"])))
                        }
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// Messages of one Codex rollout line.
pub fn parse_codex(line: &Value) -> Vec<ChatItem> {
    if line["type"] != "response_item" {
        return Vec::new();
    }
    let p = &line["payload"];
    let texts = || -> String {
        p["content"]
            .as_array()
            .map(|c| c.iter().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n"))
            .unwrap_or_default()
    };
    match (p["type"].as_str(), p["role"].as_str()) {
        (Some("message"), Some("user")) => user_text(&texts()).map(|t| vec![ChatItem::new(ChatKind::User, "", &t)]).unwrap_or_default(),
        (Some("message"), Some("assistant")) => {
            let t = texts();
            if t.trim().is_empty() { Vec::new() } else { vec![ChatItem::new(ChatKind::Assistant, "", &t)] }
        }
        (Some("function_call"), _) | (Some("custom_tool_call"), _) | (Some("local_shell_call"), _) => {
            let name = p["name"].as_str().unwrap_or("shell");
            let input = p["arguments"]
                .as_str()
                .and_then(|a| serde_json::from_str::<Value>(a).ok())
                .map(|v| tool_summary(&v))
                .or_else(|| p["input"].as_str().map(|s| s.lines().next().unwrap_or("").to_string()))
                .or_else(|| Some(tool_summary(&p["action"])))
                .unwrap_or_default();
            vec![ChatItem::new(ChatKind::Tool, name, &input)]
        }
        _ => Vec::new(),
    }
}

/// Claude Code's folder name for a working directory.
pub fn claude_project_dir(cwd: &Path) -> String {
    cwd.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

/// Follows one agent session log as it grows.
pub struct ChatLog {
    provider: Provider,
    /// CLAUDE_CONFIG_DIR / CODEX_HOME of the account.
    home: PathBuf,
    cwd: PathBuf,
    /// Claude: the id given with `--session-id`.
    session_id: String,
    started: SystemTime,
    pub path: Option<PathBuf>,
    offset: u64,
    partial: Vec<u8>,
    pub items: Vec<ChatItem>,
}

impl ChatLog {
    pub fn new(provider: Provider, home: PathBuf, cwd: PathBuf, session_id: String) -> Self {
        Self {
            provider,
            home,
            cwd,
            session_id,
            started: SystemTime::now(),
            path: None,
            offset: 0,
            partial: Vec::new(),
            items: Vec::new(),
        }
    }

    fn find_claude(&self) -> Option<PathBuf> {
        let projects = self.home.join("projects");
        let file = format!("{}.jsonl", self.session_id);
        let direct = projects.join(claude_project_dir(&self.cwd)).join(&file);
        if direct.is_file() {
            return Some(direct);
        }
        // Long paths get a shortened folder name: look in every project folder.
        std::fs::read_dir(&projects).ok()?.flatten().map(|e| e.path().join(&file)).find(|p| p.is_file())
    }

    /// The newest rollout started after the terminal for this folder, not taken by another terminal.
    fn find_codex(&self, taken: &[PathBuf]) -> Option<PathBuf> {
        let since = self.started - Duration::from_secs(5);
        let mut days: Vec<PathBuf> = Vec::new();
        for back in [0u64, 1] {
            let t = SystemTime::now() - Duration::from_secs(back * 86_400);
            let secs = t.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs() as i64;
            let (y, m, d) = civil(secs.div_euclid(86_400));
            days.push(self.home.join("sessions").join(format!("{y:04}")).join(format!("{m:02}")).join(format!("{d:02}")));
        }
        let mut found: Vec<(SystemTime, PathBuf)> = Vec::new();
        for day in days {
            let Ok(entries) = std::fs::read_dir(day) else { continue };
            for e in entries.flatten() {
                let path = e.path();
                let Ok(created) = e.metadata().and_then(|m| m.created().or_else(|_| m.modified())) else { continue };
                if created < since || taken.contains(&path) || path.extension().is_none_or(|x| x != "jsonl") {
                    continue;
                }
                let mut head = String::new();
                let _ = File::open(&path).and_then(|f| f.take(64 * 1024).read_to_string(&mut head));
                let meta = head.lines().next().and_then(|l| serde_json::from_str::<Value>(l).ok());
                let cwd = meta.as_ref().and_then(|m| m["payload"]["cwd"].as_str()).map(PathBuf::from);
                if cwd.is_some_and(|c| c == self.cwd || c.canonicalize().ok() == self.cwd.canonicalize().ok()) {
                    found.push((created, path));
                }
            }
        }
        found.sort();
        found.into_iter().next().map(|(_, p)| p)
    }

    /// Read new lines. Returns `true` when messages were added.
    pub fn poll(&mut self, taken: &[PathBuf]) -> bool {
        if self.path.is_none() {
            self.path = match self.provider {
                Provider::Claude => self.find_claude(),
                Provider::Codex => self.find_codex(taken),
            };
        }
        let Some(path) = self.path.clone() else { return false };
        let Ok(mut file) = File::open(&path) else { return false };
        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
        if len < self.offset {
            // The file was replaced: read it again.
            self.offset = 0;
            self.partial.clear();
            self.items.clear();
        }
        if len == self.offset || file.seek(SeekFrom::Start(self.offset)).is_err() {
            return false;
        }
        let mut buf = Vec::new();
        if file.take(CHUNK).read_to_end(&mut buf).is_err() {
            return false;
        }
        self.offset += buf.len() as u64;
        self.partial.extend_from_slice(&buf);
        let Some(end) = self.partial.iter().rposition(|b| *b == b'\n') else { return false };
        let complete: Vec<u8> = self.partial.drain(..=end).collect();
        let before = self.items.len();
        for line in complete.split(|b| *b == b'\n') {
            let Ok(value) = serde_json::from_slice::<Value>(line) else { continue };
            let items = match self.provider {
                Provider::Claude => parse_claude(&value),
                Provider::Codex => parse_codex(&value),
            };
            self.items.extend(items);
        }
        self.items.len() != before
    }
}

/// (year, month, day) for days since the Unix epoch.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn claude_lines() {
        let user = json!({"type": "user", "message": {"role": "user", "content": "Fix the login"}});
        assert_eq!(parse_claude(&user), vec![ChatItem::new(ChatKind::User, "", "Fix the login")]);
        let cmd = json!({"type": "user", "message": {"content": "<command-name>/model</command-name>\n<command-args>opus</command-args>"}});
        assert_eq!(parse_claude(&cmd)[0].text, "/model opus");
        let hidden = json!({"type": "user", "message": {"content": "<local-command-stdout>x</local-command-stdout>"}});
        assert!(parse_claude(&hidden).is_empty());
        let result = json!({"type": "user", "message": {"content": [{"type": "tool_result", "content": "ok"}]}});
        assert!(parse_claude(&result).is_empty());
        let answer = json!({"type": "assistant", "message": {"content": [
            {"type": "thinking", "thinking": "hmm"},
            {"type": "text", "text": "Done."},
            {"type": "tool_use", "name": "Bash", "input": {"command": "git status\nmore"}}]}});
        let items = parse_claude(&answer);
        assert_eq!(items.len(), 2);
        assert_eq!((items[1].title.as_str(), items[1].text.as_str()), ("Bash", "git status"));
        assert!(parse_claude(&json!({"type": "assistant", "isSidechain": true, "message": {"content": [{"type": "text", "text": "x"}]}})).is_empty());
    }

    #[test]
    fn codex_lines() {
        let user = json!({"type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "Add tests"}]}});
        assert_eq!(parse_codex(&user)[0].text, "Add tests");
        let env = json!({"type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "<environment_context>x"}]}});
        assert!(parse_codex(&env).is_empty());
        let call = json!({"type": "response_item", "payload": {"type": "function_call", "name": "shell", "arguments": "{\"command\":[\"bash\",\"-lc\",\"ls\"]}"}});
        assert_eq!(parse_codex(&call)[0].text, "bash -lc ls");
        let dev = json!({"type": "response_item", "payload": {"type": "message", "role": "developer", "content": [{"type": "input_text", "text": "rules"}]}});
        assert!(parse_codex(&dev).is_empty());
    }

    #[test]
    fn project_dirs_and_dates() {
        assert_eq!(claude_project_dir(Path::new("/Users/a/my app.v2")), "-Users-a-my-app-v2");
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(19_844), (2024, 5, 1));
    }

    #[test]
    fn follows_a_growing_claude_log() {
        let home = std::env::temp_dir().join(format!("superior-chat-{}", std::process::id()));
        let cwd = PathBuf::from("/tmp/proj");
        let dir = home.join("projects").join(claude_project_dir(&cwd));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("abc.jsonl");
        let mut log = ChatLog::new(Provider::Claude, home.clone(), cwd, "abc".into());
        assert!(!log.poll(&[]));
        std::fs::write(&file, "{\"type\":\"user\",\"message\":{\"content\":\"hi\"}}\n{\"type\":\"assi").unwrap();
        assert!(log.poll(&[]));
        assert_eq!(log.items.len(), 1);
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().append(true).open(&file).unwrap();
        f.write_all(b"stant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"hello\"}]}}\n").unwrap();
        assert!(log.poll(&[]));
        assert_eq!(log.items[1].text, "hello");
        let _ = std::fs::remove_dir_all(home);
    }
}
