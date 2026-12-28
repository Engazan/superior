//! Prompts that agents or the app type into a pane wait in a queue per
//! session. One goes in when the user has no unfinished draft, the agent
//! does not wait for an answer, and a new agent's screen has settled.
//! Adapted from herdr-core's send delivery (Apache-2.0).

use super::Superior;
use crate::terminal::Activity;
use gpui::Context;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// A new agent: its input box can still change after the first prompt shows.
const YOUNG: Duration = Duration::from_secs(10);
/// Output must stop this long before text goes into a new agent.
const SETTLE: Duration = Duration::from_millis(800);
/// A new agent that never stops output gets the text after this time.
const SETTLE_MAX: Duration = Duration::from_secs(5);

pub struct Outgoing {
    text: String,
    queued: Instant,
    /// On failure the text goes to the clipboard with a notice.
    to_clipboard: bool,
}

impl Superior {
    /// Queue `text` for the agent in pane `uuid`. Returns how long the user's
    /// typing holds it now.
    pub(super) fn queue_prompt(&mut self, uuid: &str, text: String, to_clipboard: bool, cx: &mut Context<Self>) -> Duration {
        let hold = self
            .find_session(uuid)
            .map(|s| s.term.read(cx).gate.hold())
            .unwrap_or_default();
        self.deliveries
            .entry(uuid.to_string())
            .or_default()
            .push_back(Outgoing { text, queued: Instant::now(), to_clipboard });
        self.pump_deliveries(cx);
        hold
    }

    /// Type the next queued prompt of each pane whose user and agent allow it.
    pub(super) fn pump_deliveries(&mut self, cx: &mut Context<Self>) {
        if self.deliveries.is_empty() {
            return;
        }
        let now_ms = crate::usage::now_ms();
        let uuids: Vec<String> = self.deliveries.keys().cloned().collect();
        for uuid in uuids {
            let Some(next) = self.deliveries.get(&uuid).and_then(|q| q.front()) else {
                self.deliveries.remove(&uuid);
                continue;
            };
            let queued = next.queued;
            let Some(session) = self.find_session_mut(&uuid) else {
                self.fail_deliveries(&uuid, "The agent closed before it got the text.", cx);
                continue;
            };
            let activity = session.activity(cx);
            if session.offline || activity == Activity::Exited {
                self.fail_deliveries(&uuid, "The agent exited before it got the text.", cx);
                continue;
            }
            let term = session.term.read(cx);
            // Typing would answer the agent's question.
            if activity == Activity::Waiting || !term.gate.hold().is_zero() {
                continue;
            }
            let young = session.created_at > 0 && now_ms - session.created_at < YOUNG.as_millis() as i64;
            let busy_output = term.last_output().is_some_and(|t| t.elapsed() < SETTLE);
            if young && busy_output && queued.elapsed() < SETTLE_MAX {
                continue;
            }
            // A finished turn from before must not count as the end of this one.
            session.agent_activity.mark_seen();
            let term = session.term.clone();
            let Some(item) = self.deliveries.get_mut(&uuid).and_then(VecDeque::pop_front) else { continue };
            let text = self.project_prompt(&uuid, item.text);
            term.update(cx, |t, cx| t.deliver(&text, cx));
        }
        self.deliveries.retain(|_, q| !q.is_empty());
    }

    fn fail_deliveries(&mut self, uuid: &str, reason: &str, cx: &mut Context<Self>) {
        let Some(queue) = self.deliveries.remove(uuid) else { return };
        let lost: Vec<String> = queue.into_iter().filter(|o| o.to_clipboard).map(|o| o.text).collect();
        if !lost.is_empty() {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(lost.join("\n\n")));
            self.notice = Some(format!("{reason} The text is in the clipboard."));
            cx.notify();
        }
    }

    pub(super) fn find_session(&self, uuid: &str) -> Option<&super::Session> {
        self.panes.values().flat_map(|p| p.sessions.iter()).find(|s| s.uuid == uuid)
    }

    pub(super) fn find_session_mut(&mut self, uuid: &str) -> Option<&mut super::Session> {
        self.panes.values_mut().flat_map(|p| p.sessions.iter_mut()).find(|s| s.uuid == uuid)
    }

    /// The pane `uuid` has queued text that has not gone in yet.
    pub(super) fn has_queued(&self, uuid: &str) -> bool {
        self.deliveries.get(uuid).is_some_and(|q| !q.is_empty())
    }
}
