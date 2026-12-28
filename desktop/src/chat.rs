//! Chat view of an agent terminal: follows the agent's own session log
//! (Claude Code `projects/<cwd>/<session>.jsonl`, Codex `sessions/…/rollout-*.jsonl`,
//! Gemini CLI `tmp/<project>/chats/session-*-<id>.jsonl`)
//! and turns it into chat messages. Messages typed in the chat go to the
//! same terminal, so the chat and the terminal show one conversation.

mod tools;

use crate::agents::Provider;
use tools::{codex_exec_actions, tool_summary, tool_verb};
use serde_json::Value;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use uuid::Uuid;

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
    /// When the agent wrote it (Unix ms), from the log line.
    pub time: Option<i64>,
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
        Self { kind, title: title.to_string(), text, time: None }
    }
}

/// Text the user typed, without the CLI's own wrappers. `None` hides the message.
fn user_text(text: &str) -> Option<String> {
    let t = text.trim();
    // Generated project references are not user messages. Do not copy them into
    // search results or another handoff after the user disables the feature.
    let t = t.strip_suffix("\n</superior-project>")
        .and_then(|body| body.rsplit_once("\n<superior-project>"))
        .map_or(t, |(prompt, _)| prompt);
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
                            Some(ChatItem::new(ChatKind::Tool, &tool_verb(name), &tool_summary(&b["input"])))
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
        // New Codex versions run tools from JavaScript in one `exec` call.
        (Some("custom_tool_call"), _) if p["name"] == "exec" => codex_exec_actions(p["input"].as_str().unwrap_or(""))
            .into_iter()
            .map(|(verb, detail)| ChatItem::new(ChatKind::Tool, &verb, &detail))
            .collect(),
        (Some("function_call"), _) | (Some("custom_tool_call"), _) | (Some("local_shell_call"), _) => {
            let name = p["name"].as_str().unwrap_or("shell");
            let input = p["arguments"]
                .as_str()
                .and_then(|a| serde_json::from_str::<Value>(a).ok())
                .map(|v| tool_summary(&v))
                .or_else(|| p["input"].as_str().map(|s| s.lines().next().unwrap_or("").to_string()))
                .or_else(|| Some(tool_summary(&p["action"])))
                .unwrap_or_default();
            vec![ChatItem::new(ChatKind::Tool, &tool_verb(name), &input)]
        }
        _ => Vec::new(),
    }
}

/// Text of a Gemini message: a string or a list of parts with `text`.
fn gemini_text(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

/// Messages of one Gemini CLI log record, with the message id. The CLI
/// writes a message again (same id) when it adds tool calls to it.
pub fn parse_gemini(line: &Value) -> Option<(String, Vec<ChatItem>)> {
    let id = line["id"].as_str()?.to_string();
    let items = match line["type"].as_str()? {
        "user" => {
            let shown = gemini_text(&line["displayContent"]);
            let text = if shown.trim().is_empty() { gemini_text(&line["content"]) } else { shown };
            user_text(&text).map(|t| vec![ChatItem::new(ChatKind::User, "", &t)]).unwrap_or_default()
        }
        "gemini" => {
            let text = gemini_text(&line["content"]);
            let mut items: Vec<ChatItem> = Vec::new();
            if !text.trim().is_empty() {
                items.push(ChatItem::new(ChatKind::Assistant, "", &text));
            }
            for call in line["toolCalls"].as_array().into_iter().flatten() {
                let name = call["name"].as_str().or(call["displayName"].as_str()).unwrap_or("Tool");
                items.push(ChatItem::new(ChatKind::Tool, &tool_verb(name), &tool_summary(&call["args"])));
            }
            items
        }
        _ => return None,
    };
    Some((id, items))
}

/// Claude Code's folder name for a working directory.
pub fn claude_project_dir(cwd: &Path) -> String {
    cwd.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

fn codex_rollout_matches(path: &Path, id: Uuid) -> bool {
    let suffix = format!("-{id}.jsonl");
    path.file_name().and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with("rollout-") && name.ends_with(&suffix))
}

fn rollout_in(dir: &Path, thread: Uuid, depth: u8) -> Option<PathBuf> {
    std::fs::read_dir(dir).ok()?.flatten().find_map(|entry| {
        let kind = entry.file_type().ok()?;
        let path = entry.path();
        if depth == 0 {
            (kind.is_file() && codex_rollout_matches(&path, thread)).then_some(path)
        } else if kind.is_dir() {
            rollout_in(&path, thread, depth - 1)
        } else {
            None
        }
    })
}

/// Follows one agent session log as it grows.
pub struct ChatLog {
    provider: Provider,
    /// The account's data folder (see `AgentProfile::data_dir`).
    home: PathBuf,
    cwd: PathBuf,
    /// Claude, Gemini: the id given with `--session-id`.
    session_id: String,
    codex_thread: Option<Uuid>,
    started: SystemTime,
    pub path: Option<PathBuf>,
    offset: u64,
    partial: Vec<u8>,
    pub items: Vec<ChatItem>,
    /// Gemini: message id → (first item, item count), to replace rewrites.
    messages: Vec<(String, usize, usize)>,
}

impl ChatLog {
    pub fn new(provider: Provider, home: PathBuf, cwd: PathBuf, session_id: String) -> Self {
        Self {
            provider,
            home,
            cwd,
            session_id,
            codex_thread: None,
            started: SystemTime::now(),
            path: None,
            offset: 0,
            partial: Vec::new(),
            items: Vec::new(),
            messages: Vec::new(),
        }
    }

    /// The Gemini log whose name ends with the first 8 characters of the session id.
    fn find_gemini(&self) -> Option<PathBuf> {
        let short: String = self.session_id.chars().take(8).collect();
        if short.len() < 8 {
            return None;
        }
        let suffix = format!("-{short}.jsonl");
        std::fs::read_dir(self.home.join("tmp"))
            .ok()?
            .flatten()
            .filter_map(|project| std::fs::read_dir(project.path().join("chats")).ok())
            .flat_map(|chats| chats.flatten())
            .map(|e| e.path())
            .find(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("session-") && n.ends_with(&suffix)))
    }

    /// Add a Gemini message, or replace its earlier version.
    fn put_message(&mut self, id: String, items: Vec<ChatItem>) {
        let Some(at) = self.messages.iter().position(|(known, _, _)| *known == id) else {
            self.messages.push((id, self.items.len(), items.len()));
            self.items.extend(items);
            return;
        };
        let (_, start, len) = self.messages[at].clone();
        let grown = items.len() as isize - len as isize;
        self.items.splice(start..start + len, items);
        self.messages[at].2 = (len as isize + grown) as usize;
        for later in self.messages.iter_mut().filter(|(_, s, _)| *s > start) {
            later.1 = (later.1 as isize + grown) as usize;
        }
    }

    pub fn claude_transcript(home: &Path, cwd: &Path, session_id: &str) -> Option<PathBuf> {
        if session_id.is_empty() || !session_id.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-') {
            return None;
        }
        let projects = home.join("projects");
        let file = format!("{session_id}.jsonl");
        let direct = projects.join(claude_project_dir(cwd)).join(&file);
        if direct.is_file() {
            return Some(direct);
        }
        // Long paths get a shortened folder name: look in every project folder.
        std::fs::read_dir(&projects).ok()?.flatten().map(|e| e.path().join(&file)).find(|p| p.is_file())
    }

    pub fn set_codex_thread(&mut self, thread: Uuid) {
        self.codex_thread = Some(thread);
        if self.path.as_deref().is_some_and(|path| codex_rollout_matches(path, thread)) {
            return;
        }
        self.path = rollout_in(&self.home.join("sessions"), thread, 3);
        self.offset = 0;
        self.partial.clear();
        self.items.clear();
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
                if self.codex_thread.is_some_and(|id| !codex_rollout_matches(&path, id))
                    || (self.codex_thread.is_none() && (created < since || taken.contains(&path)))
                    || path.extension().is_none_or(|x| x != "jsonl")
                {
                    continue;
                }
                let mut head = String::new();
                let _ = File::open(&path).and_then(|f| f.take(64 * 1024).read_to_string(&mut head));
                let meta = head.lines().next().and_then(|l| serde_json::from_str::<Value>(l).ok());
                let cwd = meta.as_ref().and_then(|m| m["payload"]["cwd"].as_str()).map(PathBuf::from);
                if self.codex_thread.is_some() || cwd.is_some_and(|c| c == self.cwd || c.canonicalize().ok() == self.cwd.canonicalize().ok()) {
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
                Provider::Claude => Self::claude_transcript(&self.home, &self.cwd, &self.session_id),
                Provider::Codex => self.find_codex(taken),
                Provider::Gemini => self.find_gemini(),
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
            self.messages.clear();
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
        let mut changed = false;
        for line in complete.split(|b| *b == b'\n') {
            let Ok(value) = serde_json::from_slice::<Value>(line) else { continue };
            // Claude, Codex and Gemini put an RFC 3339 `timestamp` on each line.
            let time = value["timestamp"].as_str().and_then(crate::usage::rfc3339_ms);
            let stamp = |mut items: Vec<ChatItem>| {
                items.iter_mut().for_each(|item| item.time = time);
                items
            };
            let items = match self.provider {
                Provider::Claude => stamp(parse_claude(&value)),
                Provider::Codex => stamp(parse_codex(&value)),
                Provider::Gemini => {
                    if let Some((id, items)) = parse_gemini(&value) {
                        changed |= !items.is_empty() || self.messages.iter().any(|(known, _, _)| *known == id);
                        self.put_message(id, stamp(items));
                    }
                    continue;
                }
            };
            self.items.extend(items);
        }
        changed || self.items.len() != before
    }
}

/// (year, month, day) for days since the Unix epoch.
pub(crate) fn civil(days: i64) -> (i64, u32, u32) {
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
    fn gemini_records() {
        assert_eq!(parse_gemini(&json!({"sessionId": "s", "projectHash": "h"})), None);
        assert_eq!(parse_gemini(&json!({"$set": {"summary": "x"}})), None);
        let user = json!({"id": "u1", "type": "user", "content": [{"text": "Fix the login"}]});
        assert_eq!(parse_gemini(&user), Some(("u1".into(), vec![ChatItem::new(ChatKind::User, "", "Fix the login")])));
        let reply = json!({"id": "g1", "type": "gemini", "content": "Done.", "toolCalls": [
            {"id": "t1", "name": "run_shell_command", "displayName": "Shell", "args": {"command": "cargo test"}}
        ]});
        assert_eq!(parse_gemini(&reply).unwrap().1, vec![
            ChatItem::new(ChatKind::Assistant, "", "Done."),
            ChatItem::new(ChatKind::Tool, "Ran", "cargo test"),
        ]);
        assert_eq!(parse_gemini(&json!({"id": "i1", "type": "info", "content": "x"})), None);
    }

    #[test]
    fn gemini_log_is_found_and_rewrites_replace_messages() {
        let home = std::env::temp_dir().join(format!("superior-gemini-chat-{}", uuid::Uuid::new_v4()));
        let chats = home.join("tmp").join("project-hash").join("chats");
        std::fs::create_dir_all(&chats).unwrap();
        let file = chats.join("session-2026-12-04T09-30-0f3c9a2e.jsonl");
        let lines = [
            json!({"sessionId": "0f3c9a2e-1111", "projectHash": "h"}),
            json!({"id": "u1", "type": "user", "content": "Hi"}),
            json!({"id": "g1", "type": "gemini", "content": "Hello"}),
            json!({"id": "g1", "type": "gemini", "content": "Hello", "toolCalls": [{"name": "read_file", "args": {"file_path": "a.rs"}}]}),
            json!({"id": "u2", "type": "user", "content": "Thanks"}),
        ];
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        std::fs::write(&file, text).unwrap();
        let mut log = ChatLog::new(Provider::Gemini, home.clone(), PathBuf::from("/p"), "0f3c9a2e-1111-2222-3333-444455556666".into());
        assert!(log.poll(&[]));
        std::fs::remove_dir_all(home).unwrap();
        assert_eq!(log.path.as_deref(), Some(file.as_path()));
        let kinds: Vec<(ChatKind, &str)> = log.items.iter().map(|i| (i.kind, i.text.as_str())).collect();
        assert_eq!(kinds, vec![
            (ChatKind::User, "Hi"),
            (ChatKind::Assistant, "Hello"),
            (ChatKind::Tool, "a.rs"),
            (ChatKind::User, "Thanks"),
        ]);
    }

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
        assert_eq!((items[1].title.as_str(), items[1].text.as_str()), ("Ran", "git status"));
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
