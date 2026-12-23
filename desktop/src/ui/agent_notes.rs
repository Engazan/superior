//! Notes from role agents to the agent that started them. A role that waits
//! for permission or exits is news; the lead gets a short note when it is
//! free and has not read the role since. Roles close with their lead.
//! Adapted from herdr-core's parent notes (Apache-2.0).

use super::Superior;
use crate::terminal::Activity;
use gpui::Context;
use std::collections::HashSet;

/// Events of one role agent, counted.
#[derive(Default)]
pub struct ChildNews {
    /// Waits, exits and turn ends so far.
    news: u32,
    /// The lead read the role (`agent get/read/result/wait`) at this count.
    seen: u32,
    /// A note went out at this count.
    noted: u32,
    stuck: Option<Stuck>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stuck {
    Waiting,
    Exited,
}

/// The first 8 characters of a pane id, as agents type it.
pub(super) fn short(uuid: &str) -> &str {
    uuid.get(..8).unwrap_or(uuid)
}

fn note_text(child: &str, role: Option<&str>, stuck: Stuck, tail: Option<&str>) -> String {
    let who = match role {
        Some(role) => format!("{role} ({})", short(child)),
        None => short(child).to_string(),
    };
    let what = match stuck {
        Stuck::Waiting => "waits for permission or an answer",
        Stuck::Exited => "exited",
    };
    let mut text = format!("<superior>{who} {what}. See: superior agent read {child}</superior>");
    if let Some(tail) = tail.filter(|t| !t.trim().is_empty()) {
        text.push_str(&format!("\nIts last lines:\n{}", tail.trim_end()));
    }
    text
}

impl Superior {
    /// Count a state change of an agent that another agent started.
    pub(super) fn record_child_news(&mut self, uuid: &str, activity: Activity) {
        if !self.agent_team.contains_key(uuid) {
            return;
        }
        let stuck = match activity {
            Activity::Waiting => Some(Stuck::Waiting),
            Activity::Exited => Some(Stuck::Exited),
            Activity::Done => None,
            _ => return,
        };
        let news = self.child_news.entry(uuid.to_string()).or_default();
        news.news += 1;
        news.stuck = stuck;
    }

    /// The lead `caller` looked at its role `child`: its news is seen.
    pub(super) fn note_seen(&mut self, child: &str, caller: Option<&str>) {
        let Some(caller) = caller else { return };
        if self.agent_team.get(child).is_some_and(|(lead, _)| lead == caller) {
            if let Some(news) = self.child_news.get_mut(child) {
                news.seen = news.news;
            }
        }
    }

    /// Queue due notes for leads that are free to read them.
    pub(super) fn pump_notes(&mut self, cx: &mut Context<Self>) {
        let due: Vec<(String, String, Option<String>, Stuck)> = self
            .child_news
            .iter()
            .filter(|(_, n)| n.news > n.seen.max(n.noted))
            .filter_map(|(child, n)| {
                let (lead, role) = self.agent_team.get(child)?;
                Some((child.clone(), lead.clone(), role.clone(), n.stuck?))
            })
            .collect();
        for (child, lead, role, stuck) in due {
            let free = self.find_session(&lead).is_some_and(|s| {
                matches!(s.activity(cx), Activity::Idle | Activity::Done) && s.agent_activity.ready()
            });
            if !free || self.has_queued(&lead) {
                continue;
            }
            // A note about a role that answered or went back to work is stale.
            let now = self.find_session(&child).map(|s| s.activity(cx));
            let still = match stuck {
                Stuck::Waiting => now == Some(Activity::Waiting),
                Stuck::Exited => now.is_none_or(|a| a == Activity::Exited),
            };
            let tail = (stuck == Stuck::Exited)
                .then(|| self.find_session(&child).map(|s| s.term.read(cx).text(20, false)))
                .flatten();
            if let Some(news) = self.child_news.get_mut(&child) {
                news.noted = news.news;
            }
            if still {
                let text = note_text(&child, role.as_deref(), stuck, tail.as_deref());
                self.queue_prompt(&lead, text, false, cx);
            }
        }
    }

    /// A message from a role to its lead is marked as an agent's report, so
    /// the lead does not take it for the user's words.
    pub(super) fn tag_team_message(&self, target: &str, caller: Option<&str>, text: String) -> String {
        let Some(caller) = caller else { return text };
        let Ok((_, session)) = self.control_session(target) else { return text };
        match self.agent_team.get(caller) {
            Some((lead, role)) if *lead == session.uuid => {
                let role = role.as_deref().unwrap_or("agent");
                format!("<superior from=\"{} {role}\">\n{text}\n</superior>", short(caller))
            }
            _ => text,
        }
    }

    /// Close the role agents of the closed panes `closed`, and theirs.
    pub(super) fn close_children(&mut self, closed: &[String], cx: &mut Context<Self>) {
        let mut queue: Vec<String> = closed.to_vec();
        let mut done: HashSet<String> = HashSet::new();
        while let Some(lead) = queue.pop() {
            if !done.insert(lead.clone()) {
                continue;
            }
            self.agent_team.remove(&lead);
            self.child_news.remove(&lead);
            self.deliveries.remove(&lead);
            let children: Vec<String> =
                self.agent_team.iter().filter(|(_, (l, _))| *l == lead).map(|(child, _)| child.clone()).collect();
            for child in children {
                let place = self
                    .panes
                    .iter()
                    .find_map(|(target, panes)| panes.sessions.iter().find(|s| s.uuid == child).map(|s| (target.clone(), s.id)));
                if let Some((target, id)) = place {
                    self.remove_session_only(&target, id, cx);
                }
                queue.push(child);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_names_the_role_and_how_to_read_it() {
        let id = "a1b2c3d4-0000-0000-0000-000000000000";
        assert_eq!(
            note_text(id, Some("reviewer"), Stuck::Waiting, None),
            "<superior>reviewer (a1b2c3d4) waits for permission or an answer. See: superior agent read a1b2c3d4-0000-0000-0000-000000000000</superior>"
        );
        let exit = note_text(id, None, Stuck::Exited, Some("error: boom\n"));
        assert!(exit.starts_with("<superior>a1b2c3d4 exited."));
        assert!(exit.ends_with("Its last lines:\nerror: boom"));
    }
}
