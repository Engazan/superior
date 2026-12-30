//! Handoff files: when an agent stops at its usage limit, Superior writes
//! what the agent did (from its session log, the git status and its own
//! notes) to a Markdown file. The agent that continues the work reads it.
//! The files live in the app's folder, not in the repository.

use crate::agents::Provider;
use crate::chat::{ChatItem, ChatKind};
use serde_json::Value;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The end of the session log that is read for the plan.
const PLAN_TAIL: u64 = 4 * 1024 * 1024;
/// Handoff and notes files older than this are deleted.
const KEEP: Duration = Duration::from_secs(14 * 86_400);
const MAX_TASK: usize = 16 * 1024;
const MAX_MESSAGE: usize = 2 * 1024;
const MAX_ANSWER: usize = 4 * 1024;
const MAX_NOTES: usize = 16 * 1024;
const MAX_STATUS: usize = 4 * 1024;

/// What the handoff file tells.
pub struct Handoff<'a> {
    /// The role of the agent, such as "Backend".
    pub role: Option<&'a str>,
    /// Account labels: the agent at its limit and the one that continues.
    pub from: &'a str,
    pub to: &'a str,
    pub cwd: &'a Path,
    pub branch: Option<&'a str>,
    pub items: &'a [ChatItem],
    /// Steps of the agent's last plan, with their state.
    pub plan: &'a [(String, String)],
    pub git_status: Option<&'a str>,
    pub notes: Option<&'a str>,
}

pub fn dir() -> PathBuf {
    crate::state::app_dir().join("handoff")
}

/// A pane id that is safe in a file name.
fn safe(uuid: &str) -> Option<&str> {
    (!uuid.is_empty() && uuid.len() <= 64 && uuid.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')).then_some(uuid)
}

/// The handoff file of the agent in pane `uuid`.
pub fn file_for(uuid: &str) -> Option<PathBuf> {
    Some(dir().join(format!("{}.md", safe(uuid)?)))
}

/// The file in which the agent of pane `uuid` keeps its notes.
pub fn notes_for(uuid: &str) -> Option<PathBuf> {
    Some(dir().join(format!("{}.notes.md", safe(uuid)?)))
}

/// Text cut to `max` bytes at a character boundary.
fn cut(text: &str, max: usize) -> String {
    let text = text.trim();
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

/// A block of text that cannot end the code fence around it.
fn fenced(text: &str) -> String {
    format!("````text\n{}\n````", text.replace("````", "` ` ` `"))
}

/// The files the agent changed, from its tool calls, without repeats.
fn changed_files(items: &[ChatItem]) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    for item in items.iter().filter(|i| i.kind == ChatKind::Tool) {
        let changes = ["Edited", "Wrote", "Created", "Deleted"].contains(&item.title.as_str());
        if changes && !item.text.is_empty() && !files.contains(&item.text) {
            files.push(item.text.clone());
        }
    }
    files
}

pub fn render(h: &Handoff) -> String {
    render_document(h,true)
}

pub fn checkpoint(h: &Handoff) -> String {
    render_document(h,false)
}

fn render_document(h: &Handoff, at_limit: bool) -> String {
    let mut out = String::new();
    let push = |out: &mut String, title: &str, body: String| {
        if !body.trim().is_empty() {
            out.push_str(&format!("\n## {title}\n\n{}\n", body.trim_end()));
        }
    };
    if at_limit {
        out.push_str("# Handoff\n\n");
        out.push_str(&format!(
            "The agent on {} stopped at its usage limit. You continue its work on {}.\n",
            h.from, h.to
        ));
    } else {
        out.push_str("# Checkpoint\n\n");
    }
    out.push_str("Superior wrote this file from the agent's session log. Check the facts against the files.\n\n");
    if let Some(role) = h.role {
        out.push_str(&format!("- Role: {role}\n"));
    }
    out.push_str(&format!("- Folder: {}\n", h.cwd.display()));
    if let Some(branch) = h.branch {
        out.push_str(&format!("- Branch: {branch}\n"));
    }
    let users: Vec<&ChatItem> = h.items.iter().filter(|i| i.kind == ChatKind::User).collect();
    if let Some(task) = users.first() {
        push(&mut out, "Task", fenced(&cut(&task.text, MAX_TASK)));
    }
    let later: Vec<String> = users.iter().skip(1).rev().take(20).rev().map(|i| fenced(&cut(&i.text, MAX_MESSAGE))).collect();
    push(&mut out, "Later messages to the agent", later.join("\n\n"));
    let plan: Vec<String> = h
        .plan
        .iter()
        .map(|(state, step)| {
            let mark = match state.as_str() {
                "completed" | "done" => "[x]",
                "in_progress" => "[~]",
                _ => "[ ]",
            };
            format!("- {mark} {}", cut(step, 500))
        })
        .collect();
    push(&mut out, "Plan ([x] done, [~] in progress)", plan.join("\n"));
    let files: Vec<String> = changed_files(h.items).into_iter().map(|f| format!("- {f}")).collect();
    push(&mut out, "Files the agent changed", files.join("\n"));
    let tools: Vec<&ChatItem> = h.items.iter().filter(|i| i.kind == ChatKind::Tool).collect();
    let steps: Vec<String> =
        tools.iter().rev().take(20).rev().map(|i| format!("- {}: {}", i.title, cut(&i.text, 300))).collect();
    push(&mut out, "Last steps", steps.join("\n"));
    let answers: Vec<&ChatItem> = h.items.iter().filter(|i| i.kind == ChatKind::Assistant).collect();
    let answers: Vec<String> = answers.iter().rev().take(3).rev().map(|i| fenced(&cut(&i.text, MAX_ANSWER))).collect();
    push(&mut out, "Last answers of the agent", answers.join("\n\n"));
    if let Some(status) = h.git_status {
        let status = if status.trim().is_empty() { "No changes.".to_string() } else { fenced(&cut(status, MAX_STATUS)) };
        push(&mut out, "Git status", status);
    }
    if let Some(notes) = h.notes {
        push(&mut out, "Notes of the agent", cut(notes, MAX_NOTES));
    }
    out
}

/// Write the handoff of pane `uuid` and delete old handoff files.
pub fn write(uuid: &str, text: &str) -> Result<PathBuf, String> {
    let path = file_for(uuid).ok_or("Bad pane id.")?;
    let dir = dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    prune(&dir);
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path)
}

fn prune(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let old = entry.metadata().and_then(|m| m.modified()).is_ok_and(|t| now.duration_since(t).unwrap_or_default() > KEEP);
        if old && entry.path().extension().is_some_and(|x| x == "md") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// The notes file of an agent, if it wrote one.
pub fn read_notes(uuid: &str) -> Option<String> {
    let text = std::fs::read_to_string(notes_for(uuid)?).ok()?;
    (!text.trim().is_empty()).then_some(text)
}

/// The prompt for the agent that continues the work.
pub fn prompt(file: &Path, from: &str) -> String {
    format!(
        "You continue the work of another agent. It stopped at the usage limit of {from}.\n\
         1. Read the handoff file: {}\n\
         It has the task, the messages, the plan, the changed files and the last steps.\n\
         2. Check the work with git status and git diff.\n\
         3. Do not do the finished steps again. Finish the task and report the result.",
        file.display()
    )
}

/// The request to keep notes, added to an agent's task.
pub fn notes_instruction(file: &Path) -> String {
    format!(
        "\n\nKeep short notes of your work in {}: the plan, your decisions, what is done and what is next. \
         Update the file after each step. If you stop at a usage limit, another agent continues from these notes.",
        file.display()
    )
}

/// Steps of one plan call: Claude `TodoWrite`, Codex `update_plan`, Gemini `write_todos`.
fn plan_of(provider: Provider, line: &Value) -> Option<Vec<(String, String)>> {
    let steps = |list: &Value, text: &str| -> Option<Vec<(String, String)>> {
        let steps: Vec<(String, String)> = list
            .as_array()?
            .iter()
            .filter_map(|s| Some((s["status"].as_str().unwrap_or("pending").to_string(), s[text].as_str()?.to_string())))
            .collect();
        (!steps.is_empty()).then_some(steps)
    };
    match provider {
        Provider::Claude => line["message"]["content"]
            .as_array()?
            .iter()
            .rev()
            .filter(|b| b["type"] == "tool_use" && b["name"] == "TodoWrite")
            .find_map(|b| steps(&b["input"]["todos"], "content")),
        Provider::Codex => {
            let p = &line["payload"];
            if p["type"] != "function_call" || p["name"] != "update_plan" {
                return None;
            }
            let args: Value = serde_json::from_str(p["arguments"].as_str()?).ok()?;
            steps(&args["plan"], "step")
        }
        Provider::Gemini => line["toolCalls"]
            .as_array()?
            .iter()
            .rev()
            .filter(|c| c["name"] == "write_todos")
            .find_map(|c| steps(&c["args"]["todos"], "description")),
    }
}

/// The agent's last plan, read from the end of its session log.
pub fn last_plan(provider: Provider, log: &Path) -> Vec<(String, String)> {
    let Ok(mut file) = File::open(log) else { return Vec::new() };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let start = len.saturating_sub(PLAN_TAIL);
    let mut text = String::new();
    if file.seek(SeekFrom::Start(start)).is_err() || file.take(PLAN_TAIL).read_to_string(&mut text).is_err() {
        return Vec::new();
    }
    // A cut first line is not JSON: it is skipped.
    text.lines().rev().filter_map(|l| serde_json::from_str::<Value>(l).ok()).find_map(|l| plan_of(provider, &l)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(kind: ChatKind, title: &str, text: &str) -> ChatItem {
        ChatItem { kind, title: title.into(), text: text.into(), time: None }
    }

    #[test]
    fn renders_the_work_of_the_agent() {
        let items = [
            item(ChatKind::User, "", "Implement issue #7: Login"),
            item(ChatKind::Assistant, "", "I start with the API."),
            item(ChatKind::Tool, "Edited", "src/api.rs"),
            item(ChatKind::Tool, "Ran", "cargo test"),
            item(ChatKind::Tool, "Edited", "src/api.rs"),
            item(ChatKind::User, "", "Use the new token type."),
            item(ChatKind::Assistant, "", "You've hit your limit · resets 3pm"),
        ];
        let plan = [("completed".to_string(), "Add the route".to_string()), ("in_progress".to_string(), "Add tests".to_string())];
        let text = render(&Handoff {
            role: Some("Backend"),
            from: "Claude · work",
            to: "Codex · work",
            cwd: Path::new("/repo"),
            branch: Some("issue-7-login"),
            items: &items,
            plan: &plan,
            git_status: Some(" M src/api.rs\n"),
            notes: Some("Next: the refresh token."),
        });
        assert!(text.contains("The agent on Claude · work stopped at its usage limit. You continue its work on Codex · work."));
        assert!(text.contains("- Role: Backend\n- Folder: /repo\n- Branch: issue-7-login"));
        assert!(text.contains("## Task\n\n````text\nImplement issue #7: Login\n````"));
        assert!(text.contains("## Later messages to the agent\n\n````text\nUse the new token type.\n````"));
        assert!(text.contains("- [x] Add the route\n- [~] Add tests"));
        assert!(text.contains("## Files the agent changed\n\n- src/api.rs\n\n"));
        assert!(text.contains("- Ran: cargo test"));
        assert!(text.contains("M src/api.rs"));
        assert!(text.ends_with("## Notes of the agent\n\nNext: the refresh token.\n"));
    }

    #[test]
    fn empty_parts_are_left_out() {
        let text = render(&Handoff {
            role: None, from: "a", to: "b", cwd: Path::new("/r"), branch: None, items: &[], plan: &[], git_status: Some(""), notes: None,
        });
        assert!(!text.contains("## Task") && !text.contains("## Plan") && !text.contains("Role:"));
        assert!(text.contains("## Git status\n\nNo changes."));
    }

    #[test]
    fn long_text_is_cut_and_fences_stay_closed() {
        assert_eq!(cut("ééé", 3), "é…");
        assert_eq!(fenced("a ```` b"), "````text\na ` ` ` ` b\n````");
    }

    #[test]
    fn file_names_need_a_pane_id() {
        assert!(file_for("0f3c9a2e-1111").unwrap().ends_with("0f3c9a2e-1111.md"));
        assert!(notes_for("0f3c9a2e").unwrap().ends_with("0f3c9a2e.notes.md"));
        assert!(file_for("../x").is_none() && file_for("").is_none());
    }

    #[test]
    fn reads_the_last_plan_of_each_cli() {
        let claude = json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "name": "TodoWrite", "input": {"todos": [{"content": "Fix", "status": "completed"}, {"content": "Test", "status": "pending"}]}}]}});
        assert_eq!(plan_of(Provider::Claude, &claude).unwrap()[1], ("pending".into(), "Test".into()));
        let args = json!({"plan": [{"step": "Read", "status": "in_progress"}]}).to_string();
        let codex = json!({"type": "response_item", "payload": {"type": "function_call", "name": "update_plan", "arguments": args}});
        assert_eq!(plan_of(Provider::Codex, &codex).unwrap(), vec![("in_progress".into(), "Read".into())]);
        let gemini = json!({"id": "g", "type": "gemini", "toolCalls": [{"name": "write_todos", "args": {"todos": [{"description": "Ship", "status": "pending"}]}}]});
        assert_eq!(plan_of(Provider::Gemini, &gemini).unwrap()[0].1, "Ship");
        assert!(plan_of(Provider::Claude, &json!({"type": "user"})).is_none());

        let log = std::env::temp_dir().join(format!("superior-handoff-{}.jsonl", uuid::Uuid::new_v4()));
        let old = json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "TodoWrite", "input": {"todos": [{"content": "Old", "status": "pending"}]}}]}});
        std::fs::write(&log, format!("{old}\n{claude}\n{{\"type\":\"user\"}}\n")).unwrap();
        let plan = last_plan(Provider::Claude, &log);
        std::fs::remove_file(&log).unwrap();
        assert_eq!(plan[0].1, "Fix");
    }

    #[test]
    fn the_prompt_names_the_file() {
        let text = prompt(Path::new("/app/handoff/x.md"), "Claude · work");
        assert!(text.contains("usage limit of Claude · work") && text.contains("handoff file: /app/handoff/x.md"));
        assert!(notes_instruction(Path::new("/n.md")).contains("notes of your work in /n.md"));
    }
}
