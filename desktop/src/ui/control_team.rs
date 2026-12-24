//! Control methods that help an agent lead others: the last reply of an
//! agent, the agents it started, and closing their panes.

use super::control::Answer;
use super::Superior;
use crate::chat::{ChatItem, ChatKind};
use crate::control::Failure;
use crate::terminal::Activity;
use gpui::Context;
use serde_json::{json, Value};

/// The agent's answer to the last message it got: its texts after the last
/// user message, joined. Tool calls are left out.
pub(super) fn last_reply(items: &[ChatItem]) -> Option<String> {
    let start = items.iter().rposition(|i| i.kind == ChatKind::User).map_or(0, |i| i + 1);
    let texts: Vec<&str> = items[start..]
        .iter()
        .filter(|i| i.kind == ChatKind::Assistant && !i.text.trim().is_empty())
        .map(|i| i.text.as_str())
        .collect();
    (!texts.is_empty()).then(|| texts.join("\n\n"))
}

impl Superior {
    pub(super) fn control_result(&mut self, params: &Value, cx: &mut Context<Self>) -> Answer {
        let id = params["id"].as_str().ok_or_else(|| Failure::new("bad_request", "Give a pane id."))?;
        let (_, session) = self.control_session(id)?;
        let chat = session.chat.as_ref().ok_or_else(|| Failure::new("no_chat", "The pane runs no agent with a session log."))?;
        let state = super::control::state_name(session.activity(cx));
        let text = last_reply(&chat.log.items);
        let uuid = session.uuid.clone();
        let mut answer = json!({ "id": uuid, "state": state, "result": text });
        if text.is_none() {
            answer["note"] = json!("The agent has no answer yet. Read its screen with agent read.");
        }
        self.note_seen(&uuid, params["caller"].as_str());
        Ok(answer)
    }

    /// The agents that the calling pane started, with their role and state.
    pub(super) fn control_team(&mut self, params: &Value, cx: &mut Context<Self>) -> Answer {
        let caller = params["caller"].as_str().ok_or_else(|| Failure::new("bad_request", "Run agent team inside a Superior pane."))?;
        let mut agents = Vec::new();
        for (target, panes) in &self.panes {
            for session in &panes.sessions {
                if self.agent_team.get(&session.uuid).is_some_and(|(starter, _)| starter == caller) {
                    agents.push(self.control_entry(target, session, cx));
                }
            }
        }
        Ok(json!({ "agents": agents }))
    }

    /// Close a pane. A working agent closes only with `force`; an agent
    /// cannot close its own pane.
    pub(super) fn control_close(&mut self, params: &Value, cx: &mut Context<Self>) -> Answer {
        let id = params["id"].as_str().ok_or_else(|| Failure::new("bad_request", "Give a pane id."))?;
        let (target, session) = self.control_session(id)?;
        let (target, pane, uuid) = (target.clone(), session.id, session.uuid.clone());
        if params["caller"].as_str() == Some(uuid.as_str()) {
            return Err(Failure::new("self", "An agent cannot close its own pane."));
        }
        let working = session.provider.is_some() && session.activity(cx) == Activity::Working;
        if working && params["force"].as_bool() != Some(true) {
            return Err(Failure::new("agent_working", "The agent works. Wait for it, or close it with --force."));
        }
        self.remove_session(&target, pane, cx);
        self.agent_team.remove(&uuid);
        Ok(json!({ "id": uuid, "closed": true }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: ChatKind, text: &str) -> ChatItem {
        ChatItem { kind, title: String::new(), text: text.into(), time: None }
    }

    #[test]
    fn the_last_reply_follows_the_last_user_message() {
        let items = [
            item(ChatKind::User, "first"),
            item(ChatKind::Assistant, "old answer"),
            item(ChatKind::User, "second"),
            item(ChatKind::Assistant, "Working on it."),
            item(ChatKind::Tool, "cargo test"),
            item(ChatKind::Assistant, "Done: 3 files changed."),
        ];
        assert_eq!(last_reply(&items).as_deref(), Some("Working on it.\n\nDone: 3 files changed."));
        assert_eq!(last_reply(&items[..3]), None);
        assert_eq!(last_reply(&[]), None);
    }
}
