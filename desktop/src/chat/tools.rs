//! Tool calls of the agents' logs as short, readable actions: a verb
//! ("Ran", "Edited", "Read") and the command or the file.

use serde_json::Value;

/// One line of a tool's input: the command, the file, or the pattern.
pub fn tool_summary(input: &Value) -> String {
    for key in ["command", "cmd", "file_path", "absolute_path", "path", "pattern", "url", "query", "description", "prompt"] {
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

/// The verb for a tool name of Claude Code, Codex or Gemini CLI.
pub fn tool_verb(name: &str) -> String {
    let verb = match name {
        "Bash" | "shell" | "local_shell_call" | "exec_command" | "run_shell_command" | "Shell" | "BashOutput" => "Ran",
        "Edit" | "MultiEdit" | "apply_patch" | "replace" | "Edit File" | "NotebookEdit" => "Edited",
        "Write" | "write_file" | "WriteFile" => "Wrote",
        "Read" | "read_file" | "ReadFile" | "read_many_files" | "ReadManyFiles" | "view_image" => "Read",
        "Grep" | "Glob" | "search_file_content" | "glob" | "SearchText" | "FindFiles" | "list_directory" | "ReadFolder" | "LS" => "Searched",
        "WebFetch" | "web_fetch" | "WebFetchTool" => "Fetched",
        "WebSearch" | "google_web_search" | "web_search" | "GoogleSearch" => "Searched web",
        "Task" | "Agent" => "Delegated",
        "TodoWrite" | "update_plan" | "write_todos" | "WriteTodos" => "Planned",
        "write_stdin" => "Waited",
        other => other,
    };
    verb.to_string()
}

/// Read a JavaScript string literal (`"…"`, `'…'` or `` `…` ``) at the start of `s`.
fn js_string(s: &str) -> Option<String> {
    let mut chars = s.chars();
    let quote = chars.next().filter(|c| matches!(c, '"' | '\'' | '`'))?;
    let mut out = String::new();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                other => out.push(other),
            },
            c if c == quote => return Some(out),
            c => out.push(c),
        }
    }
    Some(out)
}

/// The string after `key:` in `s`, if it is a literal.
fn js_field(s: &str, key: &str) -> Option<String> {
    let at = s.find(&format!("{key}:"))? + key.len() + 1;
    js_string(s[at..].trim_start())
}

/// Files a patch touches, by kind: `*** Update File: path` and the like.
fn patch_files(patch: &str) -> Vec<(&'static str, String)> {
    patch
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let (verb, rest) = if let Some(rest) = line.strip_prefix("*** Update File: ") {
                ("Edited", rest)
            } else if let Some(rest) = line.strip_prefix("*** Add File: ") {
                ("Created", rest)
            } else if let Some(rest) = line.strip_prefix("*** Delete File: ") {
                ("Deleted", rest)
            } else {
                return None;
            };
            Some((verb, rest.trim().to_string()))
        })
        .collect()
}

/// Actions of a Codex `exec` call: JavaScript that calls `tools.exec_command`,
/// `tools.apply_patch`, `tools.write_stdin`, … one or several times.
pub fn codex_exec_actions(code: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = code;
    while let Some(at) = rest.find("tools.") {
        let call = &rest[at + "tools.".len()..];
        let name: String = call.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        let args = call[name.len()..].trim_start().strip_prefix('(').unwrap_or("");
        match name.as_str() {
            "exec_command" => {
                let cmd = js_field(args, "cmd").unwrap_or_default();
                out.push(("Ran".to_string(), cmd.lines().next().unwrap_or("").trim().to_string()));
            }
            "apply_patch" => {
                let patch = js_string(args.trim_start()).unwrap_or_default();
                let files = patch_files(&patch);
                if files.is_empty() {
                    out.push(("Edited".to_string(), String::new()));
                }
                out.extend(files.into_iter().map(|(verb, file)| (verb.to_string(), file)));
            }
            "write_stdin" => {
                let chars = js_field(args, "chars").unwrap_or_default();
                if chars.is_empty() {
                    out.push(("Waited".to_string(), "for command output".to_string()));
                } else {
                    out.push(("Typed".to_string(), chars.lines().next().unwrap_or("").to_string()));
                }
            }
            "" => {}
            other => out.push((tool_verb(other), js_field(args, "path").or_else(|| js_field(args, "query")).unwrap_or_default())),
        }
        rest = &call[name.len()..];
    }
    if out.is_empty() {
        out.push(("Ran".to_string(), code.lines().next().unwrap_or("").trim().to_string()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_codex_exec_code() {
        let one = r#"text(await tools.exec_command({cmd:"git status --short && rg -n 'x' src",yield_time_ms:1000}))"#;
        assert_eq!(codex_exec_actions(one), vec![("Ran".into(), "git status --short && rg -n 'x' src".into())]);

        let many = "const r=await Promise.allSettled([tools.write_stdin({session_id:38142,chars:\"\",yield_time_ms:1000}),tools.exec_command({cmd:`cargo check\\n--locked`})])";
        assert_eq!(codex_exec_actions(many), vec![
            ("Waited".into(), "for command output".into()),
            ("Ran".into(), "cargo check".into()),
        ]);

        let patch = "text(await tools.apply_patch(`*** Begin Patch\n*** Update File: desktop/src/ui/update.rs\n@@\n-a\n+b\n*** Add File: desktop/src/ui/update/install.rs\n+x\n*** End Patch`))";
        assert_eq!(codex_exec_actions(patch), vec![
            ("Edited".into(), "desktop/src/ui/update.rs".into()),
            ("Created".into(), "desktop/src/ui/update/install.rs".into()),
        ]);

        assert_eq!(codex_exec_actions("console.log(1)"), vec![("Ran".into(), "console.log(1)".into())]);
    }

    #[test]
    fn names_tools_with_verbs() {
        assert_eq!(tool_verb("Bash"), "Ran");
        assert_eq!(tool_verb("run_shell_command"), "Ran");
        assert_eq!(tool_verb("Edit"), "Edited");
        assert_eq!(tool_verb("mcp__x__y"), "mcp__x__y");
        assert_eq!(tool_summary(&serde_json::json!({"absolute_path": "/a/b.rs"})), "/a/b.rs");
    }
}
