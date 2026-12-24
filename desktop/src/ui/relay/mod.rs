//! Phone access: the relay connection, pairing and the screen stream.
//! Protocol of the Electron app's `mobileRelay.service.ts`, so the mobile
//! app and the relay server work unchanged.

mod phone;
mod phone_manage;
mod phone_projects;
mod phone_files;

use super::Superior;
use crate::relay::conn::{self, Command, Event};
use crate::relay::crypto::{self, Direction};
use crate::relay::store::{self, Device, RelayConfig};
use crate::usage::now_ms;
use futures::StreamExt;
use gpui::Context;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::mpsc::Sender;

/// A pairing code on screen, until the phone uses it or it expires.
pub struct Invite {
    pub device_id: String,
    pub pairing: String,
    pub expires_at: i64,
}

enum Pending {
    Invite(Device, i64, String),
    Revoke(String),
}

/// How long a pairing code works.
const INVITE_LIFETIME_MS: i64 = 5 * 60_000;

/// How long the relay has to answer an invite or a revoke.
const ANSWER_MS: i64 = 10_000;

/// What a phone watches: the last screen sent per session.
#[derive(Default)]
struct Watch {
    generation: Option<u64>,
    agent_state: Option<&'static str>,
}

pub struct RelayRuntime {
    pub config: RelayConfig,
    pub connected: bool,
    pub error: Option<String>,
    pub invite: Option<Invite>,
    /// The result of the last invite or revoke, shown in Settings → Mobile.
    pub message: Option<String>,
    commands: Option<Sender<Command>>,
    pending: HashMap<String, (Pending, i64)>,
    watches: HashMap<String, HashMap<String, Watch>>,
    operations: HashMap<(String, String), Value>,
    catalogs: HashMap<String, (String, Vec<Value>, i64)>,
    uploads: phone_files::Uploads,
    _task: Option<gpui::Task<()>>,
}

impl RelayRuntime {
    pub fn new() -> Self {
        phone_files::clean_old(&phone_files::upload_dir());
        Self {
            config: store::load(),
            connected: false,
            error: None,
            invite: None,
            message: None,
            commands: None,
            pending: HashMap::new(),
            watches: HashMap::new(),
            operations: HashMap::new(),
            catalogs: HashMap::new(),
            uploads: phone_files::Uploads::default(),
            _task: None,
        }
    }

    pub fn running(&self) -> bool {
        self.commands.is_some()
    }

    /// Phones that get a push about `session` now: paired, and not watching it.
    fn push_targets(&self, session: &str) -> Vec<String> {
        if !self.connected || !self.config.notify {
            return Vec::new();
        }
        let watching = |device: &str| self.watches.get(device).is_some_and(|w| w.contains_key(session));
        self.config.devices.iter().filter(|d| d.paired && !watching(&d.id)).map(|d| d.id.clone()).collect()
    }

    /// A revoke of this phone waits for the relay's answer.
    pub fn removing(&self, device: &str) -> bool {
        self.pending.values().any(|(p, _)| matches!(p, Pending::Revoke(id) if id == device))
    }

    pub(super) fn is_watched(&self, session: &str) -> bool {
        self.connected && self.watches.values().any(|watches| watches.contains_key(session))
    }
}

/// Split long text into parts of at most `max` characters.
fn chunks(text: &str, max: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return vec![String::new()];
    }
    chars.chunks(max).map(|c| c.iter().collect()).collect()
}

impl Superior {
    pub fn relay_start(&mut self, cx: &mut Context<Self>) {
        let r = &mut self.relay;
        if r.running() || !r.config.enabled {
            return;
        }
        let url = match store::socket_url(r.config.url()) {
            Ok(url) => url,
            Err(err) => {
                r.error = Some(err);
                return;
            }
        };
        let hello = json!({ "v": 1, "t": "host.hello", "hostId": r.config.host_id, "token": r.config.host_token }).to_string();
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel();
        let (ev_tx, mut ev_rx) = futures::channel::mpsc::unbounded();
        std::thread::Builder::new()
            .name("relay".into())
            .spawn(move || conn::run(url, hello, cmd_rx, ev_tx))
            .ok();
        r.commands = Some(cmd_tx);
        r.error = None;
        r._task = Some(cx.spawn(async move |this, cx| {
            while let Some(event) = ev_rx.next().await {
                if this.update(cx, |this, cx| this.on_relay_event(event, cx)).is_err() {
                    break;
                }
            }
        }));
    }

    pub fn relay_stop(&mut self) {
        let r = &mut self.relay;
        if let Some(tx) = r.commands.take() {
            let _ = tx.send(Command::Stop);
        }
        r._task = None;
        r.connected = false;
        r.invite = None;
        r.watches.clear();
        r.pending.clear();
    }

    /// Ask the relay to push "waiting" or "done" to the phones. The push has
    /// no terminal text: only the default text, or the user's own text with
    /// the workspace and terminal names. The relay does not send it to a
    /// connected phone. A turn the agent started itself (a scheduled task,
    /// /loop) pushes "done" only when the user turned that on.
    pub(super) fn relay_notify(&mut self, session: &str, activity: crate::terminal::Activity, self_started: bool, cx: &gpui::App) {
        let (kind, title, body) = match activity {
            crate::terminal::Activity::Waiting => ("waiting", 0, 1),
            crate::terminal::Activity::Done if !self_started || self.relay.config.notify_self_started => ("done", 2, 3),
            _ => return,
        };
        let targets = self.relay.push_targets(session);
        if targets.is_empty() {
            return;
        }
        let (workspace, terminal) = self.push_names(session, cx);
        let lines = self.relay.config.push_text.lines();
        let title = store::fill_push_line(lines[title], &workspace, &terminal, store::PUSH_TITLE_MAX);
        let body = store::fill_push_line(lines[body], &workspace, &terminal, store::PUSH_BODY_MAX);
        for device in targets {
            let mut frame = json!({ "t": "host.notify", "deviceId": device, "sessionId": session, "kind": kind });
            if let Some(title) = &title {
                frame["title"] = json!(title);
            }
            if let Some(body) = &body {
                frame["body"] = json!(body);
            }
            self.relay_frame(frame);
        }
    }

    /// The workspace name and the terminal title of a session, for push text.
    fn push_names(&self, session: &str, cx: &gpui::App) -> (String, String) {
        for (target, panes) in &self.panes {
            let Some(s) = panes.sessions.iter().find(|s| s.uuid == session) else { continue };
            let workspace = self.state.workspace(&target.workspace).map(|w| w.name.clone()).unwrap_or_default();
            let (title, _) = s.titles(&s.term.read(cx).title);
            return (workspace, title.to_string());
        }
        (String::new(), String::new())
    }

    pub fn relay_set_notify(&mut self, notify: bool, cx: &mut Context<Self>) {
        self.relay.config.notify = notify;
        store::save(&self.relay.config);
        cx.notify();
    }

    pub fn relay_set_notify_self_started(&mut self, on: bool, cx: &mut Context<Self>) {
        self.relay.config.notify_self_started = on;
        store::save(&self.relay.config);
        cx.notify();
    }

    pub fn relay_set_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.relay.config.enabled = enabled;
        self.relay.message = None;
        store::save(&self.relay.config);
        if enabled {
            self.relay_start(cx);
        } else {
            self.relay_stop();
        }
        cx.notify();
    }

    /// Use the Electron app's host identity and paired phones.
    pub fn relay_import_electron(&mut self, cx: &mut Context<Self>) {
        let Some(mut imported) = store::load_electron() else {
            self.notice = Some("The Electron app has no paired phones to import.".into());
            return cx.notify();
        };
        let enabled = self.relay.config.enabled;
        self.relay_stop();
        imported.enabled = enabled;
        self.relay.config = imported;
        store::save(&self.relay.config);
        self.relay_start(cx);
        cx.notify();
    }

    fn relay_frame(&mut self, mut frame: Value) {
        frame["v"] = json!(1);
        if let Some(tx) = &self.relay.commands {
            let _ = tx.send(Command::Frame(frame.to_string()));
        }
    }

    /// Send an end-to-end encrypted payload to one phone.
    fn relay_encrypted(&mut self, device: &str, payload: Value) {
        let c = &self.relay.config;
        let Some(d) = c.device(device) else { return };
        if let Ok(packet) = crypto::encrypt(&payload, &d.master, &c.host_id, device, Direction::HostToPhone) {
            self.relay_frame(json!({ "t": "relay.data", "deviceId": device, "payload": packet }));
        }
    }

    pub fn relay_invite(&mut self, cx: &mut Context<Self>) {
        if !self.relay.connected {
            return;
        }
        let device_id = uuid::Uuid::new_v4().to_string();
        let master = crypto::random_secret();
        let expires_at = now_ms() + INVITE_LIFETIME_MS;
        let host = self.relay.config.host_id.clone();
        let Ok(auth) = crypto::auth(&master, &host, &device_id) else { return };
        let pairing = json!({ "v": 1, "url": self.relay.config.url(), "hostId": host, "deviceId": device_id, "master": master }).to_string();
        let device = Device {
            id: device_id.clone(),
            name: None,
            device_name: None,
            model: None,
            os: None,
            master,
            created_at: now_ms(),
            paired: false,
            processed_inputs: Vec::new(),
            last_phone_seq: 0,
        };
        let request = uuid::Uuid::new_v4().to_string();
        self.relay.message = None;
        self.relay.pending.insert(request.clone(), (Pending::Invite(device, expires_at, pairing), now_ms()));
        self.relay_frame(json!({ "t": "host.invite", "deviceId": device_id, "authHash": crypto::auth_hash(&auth), "expiresAt": expires_at, "requestId": request }));
        cx.notify();
    }

    pub fn relay_revoke(&mut self, device: &str, cx: &mut Context<Self>) {
        if !self.relay.connected {
            self.relay.message = Some("Connect to the relay to remove a phone.".into());
            return cx.notify();
        }
        if self.relay.removing(device) {
            return;
        }
        let request = uuid::Uuid::new_v4().to_string();
        self.relay.message = None;
        self.relay.pending.insert(request.clone(), (Pending::Revoke(device.to_string()), now_ms()));
        self.relay_frame(json!({ "t": "host.revoke", "deviceId": device, "requestId": request }));
        cx.notify();
    }

    /// Close the code on screen and withdraw its invite at the relay.
    pub fn relay_cancel_invite(&mut self, cx: &mut Context<Self>) {
        let Some(invite) = self.relay.invite.take() else { return };
        if self.relay.connected {
            self.relay_revoke(&invite.device_id, cx);
        }
        // Without a connection the relay drops the invite when it expires.
        self.relay.config.devices.retain(|d| d.paired || d.id != invite.device_id);
        store::save(&self.relay.config);
        cx.notify();
    }

    /// A request the relay did not answer means a dead connection that the
    /// socket did not report yet: connect again so the next try works.
    fn relay_check_answers(&mut self, cx: &mut Context<Self>) {
        let late = self.relay.pending.values().any(|(_, sent)| now_ms() - sent > ANSWER_MS);
        if !late {
            return;
        }
        self.relay_stop();
        self.relay.message = Some("The relay did not answer. Superior connects again; try again when it shows Connected.".into());
        self.relay_start(cx);
        cx.notify();
    }

    fn on_relay_event(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Open => {}
            Event::Closed(reason) => {
                self.relay.connected = false;
                self.relay.error = Some(reason);
                self.relay.watches.clear();
                if !self.relay.pending.is_empty() {
                    self.relay.pending.clear();
                    self.relay.message = Some("The connection to the relay was lost. Try again when it shows Connected.".into());
                }
            }
            Event::Frame(text) => {
                let Ok(msg) = serde_json::from_str::<Value>(&text) else { return };
                self.on_relay_frame(msg, cx);
            }
        }
        cx.notify();
    }

    fn on_relay_frame(&mut self, msg: Value, cx: &mut Context<Self>) {
        let r = &mut self.relay;
        let device = msg["deviceId"].as_str().unwrap_or("").to_string();
        match msg["t"].as_str() {
            Some("host.ready") => {
                r.connected = true;
                r.error = None;
                let paired: Vec<&str> = msg["devices"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
                for d in &mut r.config.devices {
                    d.paired = paired.contains(&d.id.as_str());
                }
                store::save(&r.config);
            }
            Some(kind @ ("ok" | "error")) => {
                let Some((pending, _)) = msg["requestId"].as_str().and_then(|id| r.pending.remove(id)) else { return };
                let ok = kind == "ok";
                match pending {
                    Pending::Invite(device, expires_at, pairing) if ok => {
                        r.invite = Some(Invite { device_id: device.id.clone(), pairing, expires_at });
                        r.config.devices.push(device);
                        store::save(&r.config);
                    }
                    Pending::Revoke(id) if ok => {
                        r.config.devices.retain(|d| d.id != id);
                        r.watches.remove(&id);
                        store::save(&r.config);
                    }
                    _ => r.message = Some(format!("The relay refused the request: {}", msg["code"].as_str().unwrap_or("error"))),
                }
            }
            Some("peer.paired") => {
                if let Some(d) = r.config.device_mut(&device) {
                    d.paired = true;
                }
                if r.invite.as_ref().is_some_and(|i| i.device_id == device) {
                    r.invite = None;
                }
                store::save(&r.config);
            }
            Some("peer.offline") => {
                r.watches.remove(&device);
            }
            Some("relay.data") => {
                let Some(packet) = msg["payload"].as_str() else { return };
                let c = &mut r.config;
                let host = c.host_id.clone();
                let Some(d) = c.device_mut(&device) else { return };
                let Ok(payload) = crypto::decrypt(packet, &d.master, &host, &device, Direction::PhoneToHost) else { return };
                // Each phone message has a growing sequence number: replays are dropped.
                let Some(seq) = payload["seq"].as_i64().filter(|s| *s > d.last_phone_seq) else { return };
                d.last_phone_seq = seq;
                store::save(c);
                let request = payload["requestId"].as_str().filter(|s| s.len() <= 80).map(str::to_string);
                let answer = match self.handle_phone(&device, &payload, cx) {
                    Ok(Some(body)) => Some(body),
                    Ok(None) => None,
                    Err(code) => Some(json!({ "type": "error", "code": code })),
                };
                if let Some(mut body) = answer {
                    body["v"] = json!(1);
                    if let Some(id) = request {
                        body["requestId"] = json!(id);
                    }
                    self.relay_encrypted(&device, body);
                }
            }
            _ => {}
        }
    }

    /// Send a fresh screen to phones whose watched terminal changed.
    pub(super) fn pump_relay(&mut self, cx: &mut Context<Self>) {
        self.relay_check_answers(cx);
        // The pairing code counts down on screen, then disappears.
        if let Some(invite) = &self.relay.invite {
            if invite.expires_at < now_ms() {
                self.relay.invite = None;
            }
            cx.notify();
        }
        // A code that no phone scanned in time can no longer pair.
        let before = self.relay.config.devices.len();
        self.relay.config.devices.retain(|d| d.paired || now_ms() - d.created_at < INVITE_LIFETIME_MS);
        if self.relay.config.devices.len() != before {
            store::save(&self.relay.config);
            cx.notify();
        }
        if !self.relay.connected || self.relay.watches.is_empty() {
            return;
        }
        let mut out: Vec<(String, Value)> = Vec::new();
        let mut gone: Vec<(String, String)> = Vec::new();
        for (device, watches) in &mut self.relay.watches {
            for (session, watch) in watches.iter_mut() {
                let found = self.panes.values().flat_map(|p| p.sessions.iter()).find(|s| &s.uuid == session);
                let Some(found) = found else {
                    out.push((device.clone(), json!({ "v": 1, "type": "session.exit", "sessionId": session, "exitCode": 0 })));
                    gone.push((device.clone(), session.clone()));
                    continue;
                };
                let agent_state = phone::agent_state_name(found.activity(cx));
                if watch.agent_state != Some(agent_state) {
                    watch.agent_state = Some(agent_state);
                    out.push((device.clone(), json!({ "v": 1, "type": "terminal.agentState", "sessionId": session, "agentState": agent_state })));
                }
                let t = found.term.read(cx);
                if watch.generation == Some(t.generation) {
                    continue;
                }
                watch.generation = Some(t.generation);
                // The size goes with each screen: the phone draws the rows at this width.
                let (cols, rows) = t.size();
                let parts = chunks(&t.snapshot(), 20_000);
                let count = parts.len();
                for (part, data) in parts.into_iter().enumerate() {
                    out.push((
                        device.clone(),
                        json!({ "v": 1, "type": "terminal.snapshot", "sessionId": session, "data": data, "seq": part, "part": part, "last": part + 1 == count, "cols": cols, "rows": rows }),
                    ));
                }
            }
        }
        for (device, session) in gone {
            if let Some(w) = self.relay.watches.get_mut(&device) {
                w.remove(&session);
            }
        }
        for (device, payload) in out {
            self.relay_encrypted(&device, payload);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn chunks_keep_characters_whole() {
        assert_eq!(super::chunks("", 3), vec![String::new()]);
        assert_eq!(super::chunks("abcdé", 2), vec!["ab", "cd", "é"]);
    }
}
