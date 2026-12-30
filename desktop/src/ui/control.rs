//! Agent control in the app: answers `superior agent …` requests from the
//! panes' own state, and gives each new pane the variables that the
//! command needs.

use super::tab_place::TabPlace;
use super::{Session, Superior};
use crate::agents::{Launch, ProcessSpec};
use crate::control::{self, server::Call, Failure, Response, MAX_PROMPT};
use crate::state::Target;
use crate::terminal::Activity;
use futures::StreamExt;
use gpui::{App, Context, Task};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub(super) fn state_name(activity: Activity) -> &'static str {
    match activity {
        Activity::Working => "working",
        Activity::Waiting => "waiting",
        Activity::Done => "done",
        Activity::Idle => "idle",
        Activity::Exited => "exited",
    }
}

fn target_id(target: &Target) -> &str {
    target.worktree.as_deref().unwrap_or(&target.workspace)
}

pub(super) type Answer = Result<Value, Failure>;

impl Superior {
    /// Start the listener. Requests are answered on the UI thread.
    pub(super) fn start_control(cx: &mut Context<Self>) -> Option<Task<()>> {
        let (calls, mut incoming) = futures::channel::mpsc::unbounded::<Call>();
        if let Err(error) = control::server::start(calls) {
            eprintln!("superior: agent control is not available: {error}");
            return None;
        }
        Some(cx.spawn(async move |this, cx| {
            while let Some(call) = incoming.next().await {
                let answer = this.update(cx, |this, cx| this.answer_control(&call.method, &call.params, cx));
                let response = match answer {
                    Ok(Ok(value)) => Response::Ok(value),
                    Ok(Err(failure)) => Response::Error(failure),
                    Err(_) => break,
                };
                let _ = call.reply.send(response);
            }
        }))
    }

    /// Variables that let a process in the pane find and address it.
    pub(super) fn control_env(&self, spec: &mut ProcessSpec, uuid: &str, target: &Target) {
        if !self.state.settings.agent_control {
            return;
        }
        let options = self.intelligence_options(&target.workspace);
        if options.handoff || options.memory || options.skills || options.since.is_some() {
            spec.env.insert(control::ENV_PROJECT_KEY.into(), crate::state::new_id());
        }
        spec.env.insert(control::ENV_FLAG.into(), "1".into());
        spec.env.insert(control::ENV_PANE.into(), uuid.into());
        spec.env.insert(control::ENV_WORKSPACE.into(), target_id(target).into());
        if let Some(program) = control::install::program() {
            spec.env.insert(control::ENV_CLI.into(), program.display().to_string());
        }
        // `superior` works by name in the pane. A PATH from the spec wins.
        if let Some(path) = control::install::pane_path() {
            spec.env.entry("PATH".into()).or_insert(path);
        }
    }

    fn answer_control(&mut self, method: &str, params: &Value, cx: &mut Context<Self>) -> Answer {
        if method == "capabilities" {
            return self.capabilities(params);
        }
        if !self.state.settings.agent_control {
            return Err(Failure::new("disabled", "Agent control is off in Settings → Agents."));
        }
        let id = || params["id"].as_str().ok_or_else(|| Failure::new("bad_request", "Give a pane id."));
        match method {
            "intelligence" => self.intelligence_request(params,cx),
            "list" => {
                let mut agents: Vec<Value> = self
                    .panes
                    .iter()
                    .flat_map(|(target, panes)| panes.sessions.iter().map(move |s| (target, s)))
                    .map(|(target, s)| self.control_entry(target, s, cx))
                    .collect();
                agents.sort_by(|a, b| a["workspace_name"].as_str().cmp(&b["workspace_name"].as_str()));
                Ok(json!({ "agents": agents }))
            }
            "get" => {
                let (target, session) = self.control_session(id()?)?;
                let answer = self.control_entry(target, session, cx);
                self.note_seen(&session.uuid.clone(), params["caller"].as_str());
                Ok(answer)
            }
            "read" => {
                let (_, session) = self.control_session(id()?)?;
                let lines = params["lines"].as_u64().unwrap_or(80).clamp(1, 5000) as usize;
                let history = params["history"].as_bool().unwrap_or(true);
                let text = session.term.read(cx).text(lines, history);
                let answer = json!({ "id": session.uuid, "state": state_name(session.activity(cx)), "text": text });
                self.note_seen(&session.uuid.clone(), params["caller"].as_str());
                Ok(answer)
            }
            "prompt" | "keys" => self.control_type(method, id()?, params, cx),
            "start" => self.control_start(params, cx),
            "result" => self.control_result(params, cx),
            "team" => self.control_team(params, cx),
            "close" => self.control_close(params, cx),
            "roles" => {
                let starter = self.caller_profile(params);
                let roles: Vec<Value> = self
                    .state
                    .agent_roles
                    .iter()
                    .map(|r| {
                        let account = crate::roles::profile_from(r, &self.state.profiles, starter.as_deref()).map(|p| p.label());
                        json!({ "id": r.id, "name": r.name, "account": account })
                    })
                    .collect();
                Ok(json!({ "roles": roles }))
            }
            _ => Err(Failure::new("unknown_method", format!("Unknown method {method}."))),
        }
    }

    pub(super) fn control_entry(&self, target: &Target, s: &Session, cx: &App) -> Value {
        let t = s.term.read(cx);
        let (_, detail) = s.titles(&t.title);
        let workspace = self.state.workspaces.iter().find(|w| w.id == target.workspace);
        let mut workspace_name = workspace.map(|w| w.name.clone()).unwrap_or_default();
        if let Some(wt) = target.worktree.as_ref().and_then(|id| workspace?.worktrees.iter().find(|w| &w.id == id)) {
            workspace_name = format!("{workspace_name} / {}", wt.branch);
        }
        let kind = match &s.launch {
            Launch::Agent(p) => p.provider.key(),
            Launch::Preset(_) => "preset",
            Launch::Shell => "shell",
        };
        json!({
            "id": s.uuid,
            "kind": kind,
            "account": s.account.as_ref().map(|a| a.to_string()),
            "title": detail.map(|d| d.to_string()).unwrap_or_else(|| t.title.to_string()),
            // A successor before its first turn works for the agent it replaces.
            "state": if self.fallbacks.is_pending(&s.uuid) { "working" } else { state_name(s.activity(cx)) },
            "ready": s.provider.is_none() || s.agent_activity.ready(),
            "user_typing": t.gate.has_draft(),
            "queued": self.has_queued(&s.uuid),
            "workspace": target_id(target),
            "workspace_name": workspace_name,
            "cwd": self.state.target_path(target),
            "role": self.agent_team.get(&s.uuid).and_then(|(_, role)| role.clone()),
            "started_by": self.agent_team.get(&s.uuid).map(|(starter, _)| starter.clone()),
        })
    }

    /// The session with this id, or with this unique id prefix.
    /// A pane whose agent hit its usage limit leads to its successor.
    pub(super) fn control_session(&self, id: &str) -> Result<(&Target, &Session), Failure> {
        let followed = self.fallbacks.follow(id);
        let id = followed.as_deref().unwrap_or(id);
        let all = || self.panes.iter().flat_map(|(target, panes)| panes.sessions.iter().map(move |s| (target, s)));
        if let Some(found) = all().find(|(_, s)| s.uuid == id) {
            return Ok(found);
        }
        if id.len() < 4 {
            return Err(Failure::new("not_found", format!("No pane {id}. Give at least 4 characters of its id.")));
        }
        let mut matches = all().filter(|(_, s)| s.uuid.starts_with(id));
        match (matches.next(), matches.next()) {
            (Some(found), None) => Ok(found),
            (Some(_), Some(_)) => Err(Failure::new("ambiguous", format!("More than one pane id starts with {id}."))),
            _ => Err(Failure::new("not_found", format!("No pane {id}."))),
        }
    }

    /// Type a prompt (text and Enter) or raw keys into a pane.
    /// The role named in `params["role"]`; `None` when no role is given.
    fn control_role(&self, params: &Value) -> Result<Option<crate::roles::AgentRole>, Failure> {
        let Some(id) = params["role"].as_str() else { return Ok(None) };
        self.state
            .agent_roles
            .iter()
            .find(|r| r.id == id)
            .cloned()
            .map(Some)
            .ok_or_else(|| Failure::new("not_found", format!("No role {id}. Run superior agent roles.")))
    }

    fn control_type(&mut self, method: &str, id: &str, params: &Value, cx: &mut Context<Self>) -> Answer {
        let mut text = params["text"].as_str().unwrap_or_default().to_string();
        if method == "prompt" && !text.trim().is_empty() {
            if let Some(role) = self.control_role(params)? {
                text = crate::roles::role_prompt(&role, &text);
                if let Ok((_, target)) = self.control_session(id) {
                    text.push_str(&self.notes_request(&target.uuid.clone()));
                }
                if let Some(lead) = params["caller"].as_str() {
                    text.push_str(&format!(
                        "\n\nIf you are stuck, tell your lead: superior agent prompt {} \"...\"",
                        super::agent_notes::short(lead)
                    ));
                }
            }
            text = self.tag_team_message(id, params["caller"].as_str(), text);
        }
        let (_, session) = self.control_session(id)?;
        let (uuid, term, state) = (session.uuid.clone(), session.term.clone(), session.activity(cx));
        if session.offline || state == Activity::Exited {
            return Err(Failure::new("not_running", "The pane has no running process."));
        }
        if params["caller"].as_str() == Some(uuid.as_str()) && method == "prompt" {
            return Err(Failure::new("self", "An agent cannot prompt its own pane."));
        }
        if method == "prompt" {
            if text.trim().is_empty() || text.len() > MAX_PROMPT {
                return Err(Failure::new("bad_request", "The prompt is empty or too long."));
            }
            if state == Activity::Waiting {
                return Err(Failure::new(
                    "agent_waiting",
                    "The agent waits for an answer. Read its screen and answer with agent keys.",
                ));
            }
            let hold = self.queue_prompt(&uuid, text, false, cx);
            let queued = self.has_queued(&uuid);
            return Ok(json!({ "id": uuid, "sent": !queued, "queued": queued, "hold_ms": hold.as_millis() as u64 }));
        } else {
            if text.is_empty() || text.len() > 1024 {
                return Err(Failure::new("bad_request", "Give one or more keys."));
            }
            term.update(cx, |t, _| t.agent_keys(&text));
        }
        Ok(json!({ "id": uuid, "sent": true }))
    }

    /// Type `text` into the agent of pane `uuid` once its CLI shows the
    /// prompt. A question (such as "trust this folder?") waits for the user.
    /// After `READY_TIMEOUT` the text goes to the clipboard instead.
    pub fn submit_when_ready(&mut self, uuid: String, text: String, cx: &mut Context<Self>) {
        const READY_TIMEOUT: Duration = Duration::from_secs(120);
        let started = Instant::now();
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(250)).await;
            let done = this.update(cx, |this, cx| {
                let session = this.panes.values_mut().flat_map(|p| p.sessions.iter_mut()).find(|s| s.uuid == uuid);
                let Some(session) = session else { return true };
                let failure = match session.activity(cx) {
                    Activity::Idle | Activity::Done if session.agent_activity.ready() => {
                        this.queue_prompt(&uuid, text.clone(), true, cx);
                        return true;
                    }
                    Activity::Exited => "The agent exited before it got the task.",
                    _ if started.elapsed() > READY_TIMEOUT => "The agent did not show its prompt in 2 minutes.",
                    _ => return false,
                };
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
                this.notice = Some(format!("{failure} The task is in the clipboard."));
                cx.notify();
                true
            });
            if done.unwrap_or(true) {
                break;
            }
        })
        .detach();
    }

    /// Start an agent in a workspace, without moving the user's focus.
    /// The agent account of the pane that sent the request, if it runs an agent.
    fn caller_profile(&self, params: &Value) -> Option<String> {
        let caller = params["caller"].as_str()?;
        let session = self.panes.values().flat_map(|p| p.sessions.iter()).find(|s| s.uuid == caller)?;
        match &session.launch {
            Launch::Agent(profile) => Some(profile.id.clone()),
            _ => None,
        }
    }

    fn control_start(&mut self, params: &Value, cx: &mut Context<Self>) -> Answer {
        let workspace = params["workspace"].as_str().unwrap_or_default();
        let target = self
            .find_target(workspace)
            .ok_or_else(|| Failure::new("not_found", format!("No workspace {workspace}.")))?;
        let role = self.control_role(params)?;
        let starter = self.caller_profile(params);
        let profiles = &self.state.profiles;
        let profile = match (params["profile"].as_str(), params["kind"].as_str()) {
            (Some(name), _) => profiles.iter().find(|p| {
                p.id == name || p.name.eq_ignore_ascii_case(name) || p.label().eq_ignore_ascii_case(name)
            }),
            (None, Some(kind)) => {
                let of_kind = || profiles.iter().filter(|p| p.provider.key() == kind);
                of_kind().find(|p| p.builtin).or_else(|| of_kind().next())
            }
            (None, None) => role.as_ref().and_then(|r| crate::roles::profile_from(r, profiles, starter.as_deref())),
        }
        .cloned()
        .ok_or_else(|| Failure::new("not_found", "No agent account matches --kind, --profile or --role."))?;
        // A role agent joins the tab of the agent that starts it.
        let starter = params["caller"].as_str().and_then(|caller| {
            self.panes.get(&target)?.sessions.iter().find(|s| s.uuid == caller).map(|s| s.id)
        });
        let place = starter.map_or(TabPlace::Active, TabPlace::With);
        let (uuid, _) = self.launch_in(target, Launch::Agent(profile), place, cx).map_err(|e| Failure::new("launch_failed", e))?;
        if let Some(caller) = params["caller"].as_str() {
            self.agent_team.insert(uuid.clone(), (caller.to_string(), role.as_ref().map(|r| r.id.clone())));
        }
        let (target, session) = self.control_session(&uuid)?;
        Ok(self.control_entry(target, session, cx))
    }
}
