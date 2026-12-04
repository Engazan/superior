//! Requests from a paired phone, answered from the app's own state.
//! Message shapes follow the Electron app's `mobileRelayBridge.ts`.

use super::super::Superior;
use super::Watch;
use crate::agents::{Launch, Provider};
use crate::chat::ChatKind;
use crate::relay::store;
use crate::state::Target;
use crate::terminal::Activity;
use crate::usage::{now_ms, UsageStatus};
use gpui::Context;
use serde_json::{json, Value};

/// Actions this desktop supports; the phone hides the others.
const ACTIONS: &[&str] = &["catalog.get", "usage.get", "operations.get", "transcript.get", "terminals.create", "terminals.kill"];

pub(super) fn agent_state_name(activity: Activity) -> &'static str {
    match activity {
        Activity::Working => "working",
        Activity::Waiting => "waiting",
        Activity::Done => "done",
        Activity::Idle | Activity::Exited => "idle",
    }
}

fn status_name(s: UsageStatus) -> &'static str {
    match s {
        UsageStatus::Ready => "ready",
        UsageStatus::NotSignedIn => "notSignedIn",
        UsageStatus::Expired => "expired",
        UsageStatus::RateLimited => "rateLimited",
        UsageStatus::NoData => "noData",
        UsageStatus::Unavailable => "unavailable",
    }
}

fn host_name() -> String {
    std::process::Command::new("scutil")
        .args(["--get", "ComputerName"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Superior".into())
}

fn uuid_like(value: &str) -> bool {
    value.len() == 36 && value.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

impl Superior {
    fn mobile_sessions(&self, cx: &gpui::App) -> Vec<Value> {
        let mut out = Vec::new();
        for (target, panes) in &self.panes {
            let workspace = target.worktree.clone().unwrap_or_else(|| target.workspace.clone());
            for s in &panes.sessions {
                let t = s.term.read(cx);
                let (cols, rows) = t.size();
                let (title, _) = s.titles(&t.title);
                out.push(json!({
                    "id": s.uuid, "workspaceId": workspace, "label": title.chars().take(128).collect::<String>(),
                    "cols": cols, "rows": rows, "createdAt": 0,
                    "status": if t.exited.is_some() { "exited" } else { "running" },
                    "agentState": agent_state_name(s.activity(cx)),
                }));
            }
        }
        out
    }

    /// Profiles, projects, workspaces (default and worktrees), sessions and
    /// presets (the shell and each agent account) as catalog rows.
    fn catalog_rows(&self, cx: &gpui::App) -> Vec<Value> {
        let s = &self.state;
        let mut rows = Vec::new();
        for p in &s.workspace_profiles {
            rows.push(json!({ "kind": "profiles", "value": { "id": p.id, "name": p.name } }));
        }
        for ws in &s.workspaces {
            let Some(profile) = s.workspace_profiles.iter().find(|p| p.workspaces.contains(&ws.id)) else { continue };
            let path = ws.path.display().to_string();
            rows.push(json!({ "kind": "projects", "value": { "path": path, "profileId": profile.id, "name": ws.name, "kind": "local" } }));
            let default = Target { workspace: ws.id.clone(), worktree: None };
            rows.push(json!({ "kind": "workspaces", "value": {
                "id": ws.id, "folderPath": path, "name": "default", "branch": self.branches.get(&default), "worktree": false } }));
            for wt in &ws.worktrees {
                let target = Target { workspace: ws.id.clone(), worktree: Some(wt.id.clone()) };
                rows.push(json!({ "kind": "workspaces", "value": {
                    "id": wt.id, "folderPath": path, "name": wt.branch, "branch": self.branches.get(&target).unwrap_or(&wt.branch), "worktree": true } }));
            }
        }
        for session in self.mobile_sessions(cx) {
            rows.push(json!({ "kind": "sessions", "value": session }));
        }
        rows.push(json!({ "kind": "presets", "value": { "id": "shell", "name": "Terminal" } }));
        for p in &s.profiles {
            rows.push(json!({ "kind": "presets", "value": { "id": p.id, "name": p.label() } }));
        }
        for p in &s.terminal_presets {
            rows.push(json!({ "kind": "presets", "value": { "id": p.id, "name": p.name } }));
        }
        rows
    }

    fn catalog_page(&mut self, device: &str, msg: &Value, cx: &gpui::App) -> Result<Value, String> {
        let offset = msg["offset"].as_u64().unwrap_or(0) as usize;
        let token = msg["token"].as_str();
        if token.is_none() {
            let rows = self.catalog_rows(cx);
            self.relay.catalogs.insert(device.to_string(), (uuid::Uuid::new_v4().to_string(), rows, now_ms() + 60_000));
        }
        let (token_now, rows, expires) = self.relay.catalogs.get(device).ok_or("expired_cursor")?;
        if token.is_some_and(|t| t != token_now) || *expires < now_ms() {
            return Err("expired_cursor".into());
        }
        let (mut page, mut bytes, mut index) = (Vec::new(), 0, offset);
        while index < rows.len() {
            let len = rows[index].to_string().len();
            if bytes + len > 50_000 && !page.is_empty() {
                break;
            }
            page.push(rows[index].clone());
            bytes += len;
            index += 1;
        }
        let next = (index < rows.len()).then_some(index);
        Ok(json!({ "type": "catalog.page", "rows": page, "token": token_now, "nextOffset": next }))
    }

    /// Cached readings only; `force` asks for a refresh within the usual limits.
    fn usage_page(&mut self, msg: &Value, cx: &mut Context<Self>) -> Value {
        if msg["force"] == json!(true) {
            self.refresh_usage(crate::usage_cache::Refresh::Manual, cx);
        }
        let list: Vec<Value> = self
            .state
            .profiles
            .iter()
            .filter_map(|p| {
                let r = self.usage.get(&p.id)?;
                let updated = self.usage_meta.get(&p.id).and_then(|m| m.last_good).unwrap_or(0);
                Some(json!({
                    "id": p.id, "name": p.label(), "provider": if p.provider == Provider::Claude { "claude" } else { "codex" },
                    "status": status_name(r.status), "plan": r.plan,
                    "windows": r.windows.iter().map(|w| json!({ "id": w.label, "label": w.label, "usedPercent": w.used_percent, "resetsAt": w.resets_at })).collect::<Vec<_>>(),
                    "updatedAt": updated,
                    "resetCredits": r.reset_credits.as_ref().map(|c| json!({ "availableCount": c.available })),
                }))
            })
            .collect();
        json!({ "type": "usage", "list": list, "nextOffset": null })
    }

    fn transcript(&self, msg: &Value) -> Result<Value, String> {
        let id = msg["sessionId"].as_str().ok_or("invalid_session")?;
        let session = self.panes.values().flat_map(|p| p.sessions.iter()).find(|s| s.uuid == id).ok_or("invalid_session")?;
        let Some(chat) = session.chat.as_ref() else {
            return Ok(json!({ "type": "transcript", "available": false, "transcriptId": null, "messages": [], "offset": 0, "more": false }));
        };
        let transcript_id = chat.log.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned());
        let asked = msg["transcriptId"].as_str();
        let start = if asked.is_some() && asked != transcript_id.as_deref() { 0 } else { msg["offset"].as_u64().unwrap_or(0) as usize };
        let items = &chat.log.items;
        let end = (start + 200).min(items.len());
        let messages: Vec<Value> = items[start.min(end)..end]
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let role = match item.kind {
                    ChatKind::User => "user",
                    ChatKind::Assistant => "assistant",
                    ChatKind::Tool => "tool",
                };
                let mut m = json!({ "id": (start + i).to_string(), "role": role, "text": item.text, "at": 0 });
                if item.kind == ChatKind::Tool {
                    m["tool"] = json!(item.title);
                }
                m
            })
            .collect();
        Ok(json!({ "type": "transcript", "available": transcript_id.is_some(), "transcriptId": transcript_id, "messages": messages, "offset": end, "more": end < items.len() }))
    }

    fn find_target(&self, id: &str) -> Option<Target> {
        self.state.workspaces.iter().find_map(|ws| {
            if ws.id == id {
                return Some(Target { workspace: ws.id.clone(), worktree: None });
            }
            ws.worktrees.iter().find(|w| w.id == id).map(|w| Target { workspace: ws.id.clone(), worktree: Some(w.id.clone()) })
        })
    }

    /// terminals.create / terminals.kill, recorded like the Electron ledger.
    fn mutation(&mut self, device: &str, msg: &Value, cx: &mut Context<Self>) -> Result<Value, String> {
        let request = msg["requestId"].as_str().filter(|r| uuid_like(r)).ok_or("invalid_request")?.to_string();
        let key = (device.to_string(), request.clone());
        if let Some(done) = self.relay.operations.get(&key) {
            return Ok(json!({ "type": "operation", "operation": done }));
        }
        let started = now_ms();
        let result: Result<Value, String> = match msg["type"].as_str() {
            Some("terminals.create") => {
                let target = msg["workspaceId"].as_str().and_then(|id| self.find_target(id)).ok_or("not_found")?;
                let preset = msg["presetId"].as_str().unwrap_or("");
                let launch = match preset {
                    "shell" => Launch::Shell,
                    id => self.state.terminal_presets.iter().find(|p| p.id == id).cloned().map(Launch::Preset)
                        .or_else(|| self.state.profiles.iter().find(|p| p.id == id).cloned().map(Launch::Agent))
                        .ok_or("not_found")?,
                };
                self.launch_at(target, launch, cx).map(|(id, _)| json!({ "sessionId": id })).map_err(|_| "launch_failed".into())
            }
            Some("terminals.kill") => {
                if msg["confirmed"] != json!(true) {
                    return Err("invalid_session".into());
                }
                let id = msg["sessionId"].as_str().ok_or("invalid_session")?;
                let found = self.panes.iter().find_map(|(t, p)| p.sessions.iter().find(|s| s.uuid == id).map(|s| (t.clone(), s.id)));
                let (target, sid) = found.ok_or("invalid_session")?;
                self.remove_session(&target, sid, cx);
                Ok(json!({}))
            }
            _ => Err("unsupported_action".into()),
        };
        let operation = match result {
            Ok(result) => json!({ "requestId": request, "state": "done", "startedAt": started, "result": result }),
            Err(code) => json!({ "requestId": request, "state": "failed", "startedAt": started, "code": code }),
        };
        self.relay.operations.insert(key, operation.clone());
        Ok(json!({ "type": "operation", "operation": operation }))
    }

    /// Answer one phone message; `Ok(None)` sends nothing back.
    pub(super) fn handle_phone(&mut self, device: &str, msg: &Value, cx: &mut Context<Self>) -> Result<Option<Value>, String> {
        if !self.relay.config.enabled || self.relay.config.device(device).is_none() || msg["v"] != json!(1) {
            return Ok(None);
        }
        let kind = msg["type"].as_str().unwrap_or("");
        let body = match kind {
            "capabilities.get" => json!({
                "type": "capabilities", "protocol": 2, "desktopVersion": env!("CARGO_PKG_VERSION"), "hostName": host_name(),
                "actions": ACTIONS, "chatProviders": [], "chatAccounts": [],
            }),
            "catalog.get" => self.catalog_page(device, msg, cx)?,
            "usage.get" => self.usage_page(msg, cx),
            "transcript.get" => self.transcript(msg)?,
            "operations.get" => {
                let id = msg["operationId"].as_str().unwrap_or("").to_string();
                json!({ "type": "operation", "operation": self.relay.operations.get(&(device.to_string(), id)) })
            }
            "terminals.create" | "terminals.kill" => self.mutation(device, msg, cx)?,
            "workspaces.list" => json!({ "type": "workspaces", "list": self.state.workspaces.iter().map(|w| json!({ "id": w.id, "name": w.name })).collect::<Vec<_>>() }),
            "sessions.list" => json!({ "type": "sessions", "list": self.mobile_sessions(cx) }),
            "terminal.subscribe" | "terminal.unsubscribe" | "terminal.input" => {
                let session = msg["sessionId"].as_str().filter(|s| uuid_like(s)).ok_or("invalid_session")?.to_string();
                let term = self.panes.values().flat_map(|p| p.sessions.iter()).find(|s| s.uuid == session).map(|s| s.term.clone());
                match kind {
                    "terminal.unsubscribe" => {
                        if let Some(w) = self.relay.watches.get_mut(device) {
                            w.remove(&session);
                        }
                    }
                    "terminal.subscribe" => {
                        term.ok_or("session_not_running")?;
                        // A new watch sends the current screen on the next pump.
                        self.relay.watches.entry(device.to_string()).or_default().insert(session, Watch::default());
                    }
                    _ => {
                        let term = term.ok_or("session_not_running")?;
                        let request = msg["requestId"].as_str().ok_or("invalid_input")?.to_string();
                        let data = msg["data"].as_str().filter(|d| d.len() <= 8192).ok_or("invalid_input")?.to_string();
                        let d = self.relay.config.device_mut(device).ok_or("device_revoked")?;
                        if d.processed_inputs.contains(&request) {
                            return Err("duplicate_input".into());
                        }
                        // Remember the request before typing: a lost answer must not type twice.
                        d.processed_inputs.push(request);
                        let skip = d.processed_inputs.len().saturating_sub(256);
                        d.processed_inputs.drain(..skip);
                        store::save(&self.relay.config);
                        term.update(cx, |t, _| t.input(&data));
                    }
                }
                json!({ "type": "ok" })
            }
            _ => return Err("unsupported_action".into()),
        };
        Ok(Some(body))
    }
}
