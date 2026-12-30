//! `superior agent …` and `superior skill …`: the command that agents run
//! inside Superior panes. Results are JSON on stdout. Errors are JSON on
//! stderr with exit status 1; usage errors exit with status 2.

use super::wait::{wait_all, wait_for, wait_ready, wait_turn, with_result, SETTLED};
use super::{Endpoint, Failure, Request, Response, ENV_PANE, ENV_WORKSPACE, MAX_LINE};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::time::Duration;

use super::skills::{install_cli, GUIDES};
use crate::agents::Provider;

const USAGE: &str = "\
Usage: superior <command>

Agents (run inside a Superior pane):
  superior capabilities
  superior agent list
  superior agent get <pane>|--current
  superior agent read <pane> [--lines N] [--visible]
  superior agent prompt <pane> <text>|- [--wait] [--timeout MS]
  superior agent keys <pane> <key>...
  superior agent wait <pane>... [--until working|waiting|done|idle|settled] [--any] [--timeout MS]
  superior agent start (--kind claude|codex|gemini | --profile NAME | --role ID) [--workspace ID] [--prompt TEXT] [--wait] [--timeout MS]
  superior agent result <pane>|--current
  superior agent team
  superior agent close <pane>... [--force]
  superior agent roles

Handoffs (enable Smart Handoff in Settings → Intelligence):
  superior handoff create [--name NAME]
  superior handoff checkpoint
  superior handoff status
  superior handoff latest
  superior handoff history
  superior handoff complete
  superior handoff list [--all-worktrees]
  superior handoff get ID
  superior handoff verify ID
  superior handoff diff ID
  superior handoff archive ID
  superior handoff resume ID [--confirm] [--cross-worktree]
  superior handoff transfer --to claude|codex|gemini
  superior handoff transfer --profile NAME
  superior handoff send PANE [--cross-worktree]

Project data (inside an enabled agent pane):
  superior history search <query>
  superior memory list
  superior memory search <query>
  superior memory propose
  superior skills list
  superior skills get <id>
  superior skills propose
  superior context get
  superior context update
  propose and update read a JSON object from stdin.

Skill:
  superior skill print [NAME]
  superior skill install [--claude|--codex|--gemini]
  superior help

<pane> is a pane id from `agent list`, or a unique prefix of it.
`--wait` also returns `result`: the agent's last answer as text.
Keys: enter, esc, tab, backspace, space, up, down, left, right, ctrl+<letter> or one character.";

/// The first argument starts a command, not the app.
pub fn is_command(arg: &str) -> bool {
    matches!(arg, "capabilities" | "handoff" | "history" | "memory" | "skills" | "context" | "agent" | "skill" | "help" | "--help")
}

pub(super) enum Error {
    Usage(String),
    Server(Failure),
}

impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        Error::Server(failure)
    }
}

fn usage(message: impl Into<String>) -> Error {
    Error::Usage(message.into())
}

/// Run the command and return the exit status.
pub fn run(args: Vec<String>) -> i32 {
    #[cfg(windows)]
    attach_console();
    match dispatch(&args) {
        Ok(Some(value)) => {
            println!("{}", serde_json::to_string_pretty(&value).unwrap_or_default());
            0
        }
        Ok(None) => 0,
        Err(Error::Usage(message)) => {
            eprintln!("superior: {message} Run `superior help` for the commands.");
            2
        }
        Err(Error::Server(failure)) => {
            eprintln!("{}", json!({ "error": { "code": failure.code, "message": failure.message } }));
            1
        }
    }
}

/// The app is a GUI program on Windows: write to the caller's console.
#[cfg(windows)]
fn attach_console() {
    use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

/// Arguments after the subcommand: positionals and `--flag [value]`.
struct Args {
    positional: Vec<String>,
    flags: Vec<(String, Option<String>)>,
}

const VALUE_FLAGS: &[&str] = &["--lines", "--timeout", "--until", "--kind", "--profile", "--role", "--workspace", "--prompt"];

impl Args {
    fn parse(raw: &[String]) -> Result<Self, Error> {
        let (mut positional, mut flags) = (Vec::new(), Vec::new());
        let mut it = raw.iter();
        while let Some(arg) = it.next() {
            if arg == "--" {
                positional.extend(it.by_ref().cloned());
            } else if VALUE_FLAGS.contains(&arg.as_str()) {
                let value = it.next().ok_or_else(|| usage(format!("{arg} needs a value.")))?;
                flags.push((arg.clone(), Some(value.clone())));
            } else if arg.starts_with("--") {
                flags.push((arg.clone(), None));
            } else {
                positional.push(arg.clone());
            }
        }
        Ok(Self { positional, flags })
    }

    fn has(&self, flag: &str) -> bool {
        self.flags.iter().any(|(f, _)| f == flag)
    }

    fn value(&self, flag: &str) -> Option<&str> {
        self.flags.iter().find(|(f, _)| f == flag).and_then(|(_, v)| v.as_deref())
    }

    fn number(&self, flag: &str) -> Result<Option<u64>, Error> {
        self.value(flag).map(|v| v.parse().map_err(|_| usage(format!("{flag} needs a number.")))).transpose()
    }

    fn only(&self, allowed: &[&str]) -> Result<(), Error> {
        match self.flags.iter().find(|(f, _)| !allowed.contains(&f.as_str())) {
            Some((flag, _)) => Err(usage(format!("Unknown option {flag}."))),
            None => Ok(()),
        }
    }

    /// The target pane: the first positional, or the caller with `--current`.
    fn pane(&self) -> Result<String, Error> {
        if self.has("--current") {
            return std::env::var(ENV_PANE).map_err(|_| usage("--current works only inside a Superior pane."));
        }
        self.positional.first().cloned().ok_or_else(|| usage("Give a pane id."))
    }
}

fn dispatch(args: &[String]) -> Result<Option<Value>, Error> {
    let (Some(group), rest) = (args.first().map(String::as_str), args.get(1..).unwrap_or_default()) else {
        return Err(usage("Give a command."));
    };
    match group {
        "help" | "--help" => {
            println!("{USAGE}");
            Ok(None)
        }
        "capabilities" if rest.is_empty() => {
            let workspace = std::env::var(ENV_WORKSPACE).map_err(|_| usage("Run inside a Superior pane."))?;
            Ok(Some(call("capabilities", json!({"workspace":workspace,"key":std::env::var(super::ENV_PROJECT_KEY).ok()}))?))
        }
        "skill" => skill(rest),
        "handoff" => {
            let (action, data) = handoff_args(rest)?;
            project_call("handoff",action,data)
        }
        "memory" | "history" | "skills" | "context" => {
            let action = rest.first().map(String::as_str).unwrap_or("");
            let data = match (group, action, rest.len()) {
                ("memory" | "skills", "propose", 1) | ("context", "update", 1) => {
                    let mut buf = Vec::new();
                    std::io::stdin().take(65537).read_to_end(&mut buf).map_err(|e| usage(e.to_string()))?;
                    if buf.len() > 65536 {
                        return Err(usage("Input exceeds 64 KiB."));
                    }
                    serde_json::from_slice(&buf).map_err(|_| usage("Expected a JSON object on stdin."))?
                }
                ("memory" | "skills", "list", 1) | ("context", "get", 1) => Value::Null,
                ("history" | "memory", "search", 2) | ("skills", "get", 2) => json!(rest[1]),
                _ => return Err(usage("Invalid project command. See superior help.")),
            };
            project_call(group,action,data)
        }
        "agent" => {
            let Some(command) = rest.first() else { return Err(usage("Give an agent command.")) };
            agent(command, &Args::parse(&rest[1..])?)
        }
        other => Err(usage(format!("Unknown command {other}."))),
    }
}

fn project_call(group: &str, action: &str, data: Value) -> Result<Option<Value>, Error> {
    let workspace = std::env::var(ENV_WORKSPACE).map_err(|_| usage("Run inside a Superior pane."))?;
    let key = std::env::var(super::ENV_PROJECT_KEY)
        .map_err(|_| usage("Open a new agent pane after enabling Intelligence."))?;
    let params = json!({ "key": key, "workspace": workspace, "feature": group, "action": action, "data": data });
    Ok(Some(call("intelligence", params)?))
}

fn handoff_args(args: &[String]) -> Result<(&str, Value), Error> {
    let Some((action, rest)) = args.split_first() else { return Err(usage("Give a handoff command.")) };
    let a: Vec<_> = rest.iter().map(String::as_str).collect();
    let data = match (action.as_str(), a.as_slice()) {
        ("create" | "checkpoint" | "status" | "latest" | "history" | "complete" | "list", []) => json!({}),
        ("create", ["--name", name]) if !name.trim().is_empty() => json!({"name":name}),
        ("list", ["--all-worktrees"]) => json!({"all":true}),
        ("get" | "verify" | "diff" | "archive" | "resume" | "send", [id]) if !id.starts_with('-') => json!({"id":id}),
        ("resume" | "send", [id, "--cross-worktree"]) => json!({"id":id,"cross":true}),
        ("resume", [id, "--confirm"]) => json!({"id":id,"confirm":true}),
        ("resume", [id, "--cross-worktree", "--confirm"] | [id, "--confirm", "--cross-worktree"]) => {
            json!({"id":id,"cross":true,"confirm":true})
        }
        ("transfer", ["--to", kind @ ("claude" | "codex" | "gemini")]) => json!({"kind":kind}),
        ("transfer", ["--profile", profile]) if !profile.is_empty() => json!({"profile":profile}),
        _ => return Err(usage("Invalid handoff command. See superior help.")),
    };
    Ok((action, data))
}

fn agent(command: &str, a: &Args) -> Result<Option<Value>, Error> {
    let caller = std::env::var(ENV_PANE).ok();
    let value = match command {
        "list" => {
            a.only(&[])?;
            let mut list = call("list", json!({}))?;
            if let (Some(agents), Some(me)) = (list["agents"].as_array_mut(), caller.as_deref()) {
                for agent in agents {
                    agent["current"] = json!(agent["id"] == me);
                }
            }
            list
        }
        "get" => {
            a.only(&["--current"])?;
            call("get", json!({ "id": a.pane()? }))?
        }
        "read" => {
            a.only(&["--current", "--lines", "--visible"])?;
            let lines = a.number("--lines")?.unwrap_or(80);
            call("read", json!({ "id": a.pane()?, "lines": lines, "history": !a.has("--visible") }))?
        }
        "prompt" => {
            a.only(&["--wait", "--timeout"])?;
            let id = a.pane()?;
            let text = match a.positional.get(1..).unwrap_or_default() {
                [] => return Err(usage("Give the prompt text, or - to read it from stdin.")),
                [dash] if dash == "-" => {
                    let mut text = String::new();
                    std::io::stdin().read_to_string(&mut text).map_err(|e| usage(e.to_string()))?;
                    text
                }
                words => words.join(" "),
            };
            let timeout = a.number("--timeout")?;
            let sent = call("prompt", json!({ "id": id, "text": text.trim_end(), "caller": caller }))?;
            if a.has("--wait") {
                with_result(wait_turn(sent["id"].as_str().unwrap_or(&id), timeout)?)
            } else {
                sent
            }
        }
        "keys" => {
            a.only(&[])?;
            let id = a.pane()?;
            let keys = a.positional.get(1..).unwrap_or_default();
            if keys.is_empty() {
                return Err(usage("Give one or more keys."));
            }
            let text = keys
                .iter()
                .map(|k| super::keys::bytes(k).ok_or_else(|| usage(format!("Unknown key {k}."))))
                .collect::<Result<String, _>>()?;
            call("keys", json!({ "id": id, "text": text, "caller": caller }))?
        }
        "wait" => {
            a.only(&["--current", "--until", "--timeout", "--any"])?;
            let until = a.value("--until").unwrap_or("settled");
            let states: &[&str] = match until {
                "settled" => SETTLED,
                "working" | "waiting" | "done" | "idle" => &[until],
                _ => return Err(usage("--until must be working, waiting, done, idle or settled.")),
            };
            let timeout = a.number("--timeout")?.map(Duration::from_millis);
            if a.positional.len() > 1 {
                wait_all(&a.positional, states, a.has("--any"), timeout)?
            } else {
                wait_for(&a.pane()?, states, timeout)?
            }
        }
        "result" => {
            a.only(&["--current"])?;
            call("result", json!({ "id": a.pane()? }))?
        }
        "team" => {
            a.only(&[])?;
            let Some(caller) = caller.as_deref() else { return Err(usage("Run agent team inside a Superior pane.")) };
            call("team", json!({ "caller": caller }))?
        }
        "close" => {
            a.only(&["--force"])?;
            if a.positional.is_empty() {
                return Err(usage("Give one or more pane ids."));
            }
            let closed = a
                .positional
                .iter()
                .map(|id| call("close", json!({ "id": id, "caller": caller, "force": a.has("--force") })))
                .collect::<Result<Vec<_>, _>>()?;
            json!({ "closed": closed })
        }
        "start" => {
            a.only(&["--kind", "--profile", "--role", "--workspace", "--prompt", "--wait", "--timeout"])?;
            let workspace = a.value("--workspace").map(String::from).or_else(|| std::env::var(ENV_WORKSPACE).ok());
            let Some(workspace) = workspace else {
                return Err(usage("Give --workspace, or run it inside a Superior pane."));
            };
            let role = a.value("--role");
            if a.value("--kind").is_none() && a.value("--profile").is_none() && role.is_none() {
                return Err(usage("Give --kind, --profile or --role."));
            }
            if role.is_some() && a.value("--prompt").is_none() {
                return Err(usage("Give --prompt with --role: the role's instructions go before it."));
            }
            let started = call(
                "start",
                json!({
                    "kind": a.value("--kind"),
                    "profile": a.value("--profile"),
                    "role": role,
                    "workspace": workspace,
                    "caller": caller,
                }),
            )?;
            let id = started["id"].as_str().unwrap_or_default().to_string();
            let timeout = a.number("--timeout")?;
            match a.value("--prompt") {
                Some(text) => {
                    // The CLI must show its prompt before it can take text.
                    wait_ready(&id, timeout)?;
                    call("prompt", json!({ "id": id, "text": text, "caller": caller, "role": role }))?;
                    if a.has("--wait") {
                        with_result(wait_turn(&id, timeout)?)
                    } else {
                        call("get", json!({ "id": id }))?
                    }
                }
                None => started,
            }
        }
        "roles" => {
            a.only(&[])?;
            call("roles", json!({ "caller": caller }))?
        }
        other => return Err(usage(format!("Unknown agent command {other}."))),
    };
    Ok(Some(value))
}

fn endpoint() -> Result<Endpoint, Failure> {
    let raw = std::fs::read(super::endpoint_path())
        .map_err(|_| Failure::new("not_running", "Superior is not running."))?;
    serde_json::from_slice(&raw).map_err(|_| Failure::new("not_running", "The control file is not valid."))
}

/// Send one request to the app and return its result.
/// The calling pane goes with every request, so the app knows who asks.
pub(super) fn call(method: &str, mut params: Value) -> Result<Value, Failure> {
    if let (Some(map), Ok(pane)) = (params.as_object_mut(), std::env::var(super::ENV_PANE)) {
        map.entry("caller").or_insert(Value::String(pane));
    }
    call_at(&endpoint()?, method, params)
}

fn call_at(endpoint: &Endpoint, method: &str, params: Value) -> Result<Value, Failure> {
    let not_running = |_| Failure::new("not_running", "Superior is not running.");
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, endpoint.port)).map_err(not_running)?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let request = Request { token: endpoint.token.clone(), method: method.into(), params };
    let mut bytes = serde_json::to_vec(&request).map_err(|e| Failure::new("bad_request", e.to_string()))?;
    bytes.push(b'\n');
    stream.write_all(&bytes).map_err(not_running)?;
    let mut line = String::new();
    BufReader::new(stream).take(MAX_LINE as u64 * 8).read_line(&mut line).map_err(not_running)?;
    match serde_json::from_str::<Response>(&line) {
        Ok(Response::Ok(value)) => Ok(value),
        Ok(Response::Error(failure)) => Err(failure),
        Err(_) => Err(Failure::new("bad_response", "Superior sent an answer that is not valid.")),
    }
}

fn skill(rest: &[String]) -> Result<Option<Value>, Error> {
    let a = Args::parse(rest.get(1..).unwrap_or_default())?;
    match rest.first().map(String::as_str) {
        Some("print") if a.positional.len() <= 1 => {
            a.only(&[])?;
            let name = a.positional.first().map_or("superior", String::as_str);
            let (_, body) = GUIDES.iter().find(|(n, _)| *n == name).ok_or_else(|| usage("Unknown skill."))?;
            print!("{body}");
            Ok(None)
        }
        Some("install") if a.positional.is_empty() => {
            a.only(&["--claude", "--codex", "--gemini"])?;
            if a.flags.len() > 1 {
                return Err(usage("Choose one provider."));
            }
            let key = a.flags.first().map(|(flag, _)| flag[2..].to_string())
                .or_else(|| std::env::var("SUPERIOR_AGENT_PROVIDER").ok()).unwrap_or_else(|| "claude".into());
            let provider = Provider::ALL.into_iter().find(|p| p.key() == key).ok_or_else(|| usage("Unknown provider."))?;
            let base = std::env::var_os(provider.env_var()).filter(|v| !v.is_empty())
                .map(std::path::PathBuf::from).map(|p| if provider == Provider::Gemini { p.join(".gemini") } else { p })
                .unwrap_or_else(|| provider.default_dir());
            let path = install_cli(&base).map_err(|e| Failure::new("install", e.to_string()))?;
            Ok(Some(json!({ "installed": path, "skills": GUIDES.len() })))
        }
        _ => Err(usage("Give print or install.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(raw: &[&str]) -> Args {
        Args::parse(&raw.iter().map(|s| s.to_string()).collect::<Vec<_>>()).ok().unwrap()
    }

    #[test]
    fn worktree_transfer_flags_are_explicit() {
        let parse = |s: &str| handoff_args(&s.split_whitespace().map(String::from).collect::<Vec<_>>()).map(|(_,d)|d);
        assert!(parse("send pane --cross-worktree").unwrap_or_default()["cross"]==true);
        assert!(parse("list --all-worktrees").unwrap_or_default()["all"]==true);
        assert!(parse("resume hf_123 --confirm").unwrap_or_default()["confirm"]==true);
        assert!(parse("resume hf_123 --all-worktrees").is_err());
        assert!(parse("latest --all-worktrees").is_err());
        assert!(parse("transfer --profile x --to codex").is_err());
        assert!(parse("transfer --to codex").is_ok());
    }

    #[test]
    fn flags_and_positionals() {
        let a = args(&["abcd", "fix", "it", "--wait", "--timeout", "500"]);
        assert_eq!(a.positional, ["abcd", "fix", "it"]);
        assert!(a.has("--wait"));
        assert_eq!(a.number("--timeout").ok().flatten(), Some(500));
        assert!(a.only(&["--wait"]).is_err());
        let a = args(&["abcd", "--", "--not-a-flag"]);
        assert_eq!(a.positional, ["abcd", "--not-a-flag"]);
    }

    #[test]
    fn a_request_goes_to_the_app_and_back() {
        let (calls, mut incoming) = futures::channel::mpsc::unbounded::<super::super::server::Call>();
        let endpoint = super::super::server::listen(calls).unwrap();
        std::thread::spawn(move || {
            while let Some(call) = futures::executor::block_on(futures::StreamExt::next(&mut incoming)) {
                let answer = Response::Ok(json!({ "method": call.method, "id": call.params["id"] }));
                let _ = call.reply.send(answer);
            }
        });
        let value = call_at(&endpoint, "get", json!({ "id": "abcd" })).ok().unwrap();
        assert_eq!(value, json!({ "method": "get", "id": "abcd" }));
        let wrong = Endpoint { token: "x".repeat(64), ..endpoint };
        assert_eq!(call_at(&wrong, "get", json!({})).err().unwrap().code, "unauthorized");
    }

    #[test]
    fn start_reads_the_role_and_its_prompt() {
        let a = args(&["--role", "backend", "--prompt", "Fix it", "--wait"]);
        assert_eq!((a.value("--role"), a.value("--prompt")), (Some("backend"), Some("Fix it")));
        assert!(a.positional.is_empty());
    }

    /// Every flag that the commands read with a value must take one.
    #[test]
    fn flags_read_with_a_value_take_a_value() {
        let source = include_str!("cli.rs");
        for part in source.split(".value(\"").skip(1) {
            let flag = &part[..part.find('"').unwrap()];
            if flag.starts_with("--") {
                assert!(VALUE_FLAGS.contains(&flag), "{flag} is missing in VALUE_FLAGS");
            }
        }
    }

    #[test]
    fn a_value_flag_needs_a_value() {
        assert!(Args::parse(&["--lines".to_string()]).is_err());
    }

    #[test]
    fn guides_cover_cli_usage() {
        let mut docs = String::new();
        for &(name, body) in GUIDES {
            assert!(body.starts_with(&format!("---\nname: {name}\ndescription: ")));
            docs.push_str(body);
        }
        for args in USAGE.lines().filter_map(|line| line.strip_prefix("  superior ")) {
            let words: Vec<_> = args.split_whitespace().take(2).collect();
            assert!(is_command(words[0]));
            let command = format!("superior {}", words.join(" "));
            assert!(docs.contains(&command), "{command}");
            for flag in args.split([' ', '[', ']', '|', '(', ')']).filter(|s| s.starts_with("--")) {
                assert!(docs.contains(flag), "{flag}");
            }
        }
    }
}
