//! The usage limit rule in the app: an agent that stops at the usage limit
//! of its account gets a successor on the next account of the rule. The
//! successor opens in the same tab and folder and reads a handoff file.
//! `superior agent` calls for the old pane go to the successor, so a lead
//! that waits for a role gets the result of the new agent.

use super::tab_place::TabPlace;
use super::Superior;
use crate::agents::Launch;
use crate::chat::ChatItem;
use crate::control::MAX_PROMPT;
use crate::handoff::{self, Handoff};
use crate::limit_fallback;
use crate::roles;
use crate::terminal::Activity;
use gpui::{Context, SharedString};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// A successor shows as working this long at most before its first turn.
const PENDING_FOR: Duration = Duration::from_secs(180);

#[derive(Default)]
pub struct Fallbacks {
    /// Pane at its limit → the pane that continues its work.
    next: HashMap<String, String>,
    /// Successors before their first turn, since their start.
    pending: HashMap<String, Instant>,
    /// Accounts that a chain of successors used, by its newest pane.
    used: HashMap<String, Vec<String>>,
    /// Panes at their limit with no account left. A new turn clears them.
    stuck: HashSet<String>,
}

impl Fallbacks {
    /// The pane that does the work of pane `id` now: `id` is the uuid, or a
    /// unique prefix of the uuid, of a pane at its limit.
    pub fn follow(&self, id: &str) -> Option<String> {
        let first = self.next.get(id).cloned().or_else(|| {
            if id.len() < 4 {
                return None;
            }
            let mut found = self.next.iter().filter(|(old, _)| old.starts_with(id));
            match (found.next(), found.next()) {
                (Some((_, new)), None) => Some(new.clone()),
                _ => None,
            }
        })?;
        let mut current = first;
        for _ in 0..32 {
            match self.next.get(&current) {
                Some(new) => current = new.clone(),
                None => break,
            }
        }
        Some(current)
    }

    /// The successor waits for its first turn.
    pub fn is_pending(&self, uuid: &str) -> bool {
        self.pending.contains_key(uuid)
    }
}

/// What the background task needs to write the handoff file.
struct Work {
    old: String,
    new: String,
    provider: crate::agents::Provider,
    log: Option<PathBuf>,
    items: Vec<ChatItem>,
    cwd: PathBuf,
    from: String,
    to: String,
    role: Option<roles::AgentRole>,
    lead: Option<String>,
    notes: Option<PathBuf>,
    new_profile: String,
    project: Option<String>,
}

impl Superior {
    /// The rule covers the agent in pane `uuid`.
    pub(super) fn fallback_applies(&self, uuid: &str) -> bool {
        let rule = &self.state.settings.limit_fallback;
        if !rule.enabled {
            false
        } else if self.projects.agents.values().any(|u| u == uuid) {
            true
        } else if self.agent_team.contains_key(uuid) {
            rule.role_agents
        } else {
            rule.all_agents
        }
    }

    /// The request to keep notes for agent `uuid`, when the rule asks for notes.
    pub(super) fn notes_request(&self, uuid: &str) -> String {
        let wanted = self.state.settings.limit_fallback.agent_notes && self.fallback_applies(uuid);
        match handoff::notes_for(uuid).filter(|_| wanted) {
            Some(file) => handoff::notes_instruction(&file),
            None => String::new(),
        }
    }

    /// The pane header text of a pane whose work went to another account.
    pub(super) fn fallback_label(&self, uuid: &str) -> Option<SharedString> {
        let new = self.fallbacks.next.get(uuid)?;
        let account = self.find_session(new).and_then(|s| s.account.clone()).unwrap_or_else(|| "another account".into());
        Some(format!("usage limit → {account}").into())
    }

    /// Find agents at their usage limit and start their successors.
    /// Returns the panes whose work moved.
    pub(super) fn check_limits(&mut self, cx: &mut Context<Self>) -> Vec<String> {
        let mut at_limit = Vec::new();
        let mut started = Vec::new();
        let mut working = Vec::new();
        for session in self.panes.values().flat_map(|p| p.sessions.iter()) {
            let state = session.activity(cx);
            if session.provider.is_none() {
                continue;
            }
            if !session.agent_activity.limit_hit() {
                if state == Activity::Working {
                    working.push(session.uuid.clone());
                }
                if let Some(since) = self.fallbacks.pending.get(&session.uuid) {
                    if state == Activity::Working || state == Activity::Exited || since.elapsed() > PENDING_FOR {
                        started.push(session.uuid.clone());
                    }
                }
                continue;
            }
            let known = self.fallbacks.next.contains_key(&session.uuid) || self.fallbacks.stuck.contains(&session.uuid);
            if !known && self.fallback_applies(&session.uuid) {
                at_limit.push(session.uuid.clone());
            }
        }
        for uuid in started {
            self.fallbacks.pending.remove(&uuid);
        }
        for uuid in working {
            self.fallbacks.stuck.remove(&uuid);
        }
        // A successor that was never found stays pending for no one.
        let live: HashSet<String> = self.panes.values().flat_map(|p| p.sessions.iter().map(|s| s.uuid.clone())).collect();
        self.fallbacks.pending.retain(|uuid, _| live.contains(uuid));
        at_limit.into_iter().filter(|uuid| self.continue_elsewhere(uuid, cx)).collect()
    }

    /// Start the successor of the agent in pane `uuid`. `false` when no
    /// account is left or the start fails.
    fn continue_elsewhere(&mut self, uuid: &str, cx: &mut Context<Self>) -> bool {
        let found = self.panes.iter().find_map(|(target, panes)| panes.sessions.iter().find(|s| s.uuid == uuid).map(|s| (target.clone(), s)));
        let Some((target, session)) = found else { return false };
        let Launch::Agent(current) = &session.launch else { return false };
        let (pane, current) = (session.id, current.clone());
        let from = session.account.as_ref().map_or_else(|| current.label(), |a| a.to_string());
        let (log, items) = match &session.chat {
            Some(chat) => (chat.log.path.clone(), chat.log.items.clone()),
            None => (None, Vec::new()),
        };
        let Some(cwd) = self.state.target_path(&target) else { return false };
        let mut used = self.fallbacks.used.get(uuid).cloned().unwrap_or_default();
        if !used.contains(&current.id) {
            used.push(current.id.clone());
        }
        let now = crate::usage::now_ms();
        let usage = &self.usage;
        let next = limit_fallback::next_account(&self.state.settings.limit_fallback, &self.state.profiles, &current.id, &used, |id| {
            usage.get(id).is_some_and(|r| limit_fallback::exhausted(r, now))
        })
        .cloned();
        let Some(next) = next else {
            self.fallbacks.stuck.insert(uuid.to_string());
            self.notice = Some(format!(
                "{from} hit its usage limit. No account of the usage limit rule has usage left: add one in Settings → Agents."
            ));
            cx.notify();
            return false;
        };
        let to = next.label();
        let intelligence = self.intelligence_options(&target.workspace);
        let project = intelligence.handoff.then(|| target.workspace.clone());
        if intelligence.handoff && intelligence.checkpoints.before_limit {
            self.limit_checkpoint(&target, uuid);
        }
        let new = match self.launch_in(target, Launch::Agent(next.clone()), TabPlace::With(pane), cx) {
            Ok((new, _)) => new,
            Err(error) => {
                self.fallbacks.stuck.insert(uuid.to_string());
                self.notice = Some(format!("{from} hit its usage limit. Cannot start {to}: {error}"));
                cx.notify();
                return false;
            }
        };
        used.push(next.id.clone());
        self.fallbacks.used.remove(uuid);
        self.fallbacks.used.insert(new.clone(), used);
        self.fallbacks.next.insert(uuid.to_string(), new.clone());
        self.fallbacks.pending.insert(new.clone(), Instant::now());
        let (lead, role) = self.move_agent_assignment(uuid, &new);
        let role = role.and_then(|id| self.state.agent_roles.iter().find(|r| r.id == id).cloned());
        let notes = handoff::notes_for(uuid).filter(|_| self.state.settings.limit_fallback.agent_notes);
        let work = Work {
            old: uuid.to_string(), new: new.clone(), provider: current.provider, log, items, cwd, from: from.clone(),
            to: to.clone(), role, lead, notes, project, new_profile: next.id.clone(),
        };
        self.send_handoff(work, cx);
        self.notice = Some(format!("{from} hit its usage limit. {to} continues the work in the same tab."));
        cx.notify();
        true
    }

    /// Move the role and its children only once the successor takes the task.
    pub(super) fn move_agent_assignment(&mut self, uuid: &str, new: &str) -> (Option<String>, Option<String>) {
        let team = self.agent_team.remove(uuid);
        self.child_news.remove(uuid);
        for (lead, _) in self.agent_team.values_mut().filter(|(lead, _)| lead == uuid) {
            *lead = new.to_owned();
        }
        let (lead, role) = team.clone().unzip();
        if let Some(team) = team {
            self.agent_team.insert(new.to_owned(), team);
        }
        for agent in self.projects.agents.values_mut().filter(|a| *a == uuid) {
            *agent = new.to_owned();
        }
        self.save_terminals();
        (lead, role.flatten())
    }

    /// Write the handoff file in the background, then give the successor its prompt.
    fn send_handoff(&mut self, mut work: Work, cx: &mut Context<Self>) {
        let items = std::mem::take(&mut work.items);
        // Link the successor before starting background work. Clearing project
        // data while Git runs cannot re-create the task later.
        let context = work.project.as_ref().and_then(|project| {
            let original = items.iter().find(|i| i.kind == crate::chat::ChatKind::User).map_or("", |i| i.text.as_str());
            crate::intelligence::Db::open(project).and_then(|db| db.continue_task(&work.old, &work.new, original)).ok()
        });
        let written = cx.background_executor().spawn({
            let (old, provider, log, cwd) = (work.old.clone(), work.provider, work.log.clone(), work.cwd.clone());
            let (from, to, role, notes) = (work.from.clone(), work.to.clone(), work.role.as_ref().map(|r| r.name.clone()), work.notes.is_some());
            async move {
                let plan = log.as_deref().map(|log| handoff::last_plan(provider, log)).unwrap_or_default();
                let status = crate::git::run(&cwd, &["status", "--short"]).ok();
                let branch = crate::git::read_branch(&cwd);
                let notes = notes.then(|| handoff::read_notes(&old)).flatten();
                let mut text = handoff::render(&Handoff {
                    role: role.as_deref(), from: &from, to: &to, cwd: &cwd, branch: branch.as_deref(), items: &items,
                    plan: &plan, git_status: status.as_deref(), notes: notes.as_deref(),
                });
                if let Some(context) = context {
                    text = crate::intelligence::clean(&format!("## Ongoing task\n\n{context}\n\n{text}"));
                }
                (handoff::write(&old, &text), text)
            }
        });
        cx.spawn(async move |this, cx| {
            let (file, text) = written.await;
            let _ = this.update(cx, |this, cx| {
                let task = match &file {
                    Ok(file) => handoff::prompt(file, &work.from),
                    // Without the file, the handoff goes in the prompt.
                    Err(_) => {
                        let room = MAX_PROMPT / 2;
                        let cut = (0..=room.min(text.len())).rev().find(|&i| text.is_char_boundary(i)).unwrap_or(0);
                        format!("You continue the work of another agent. It stopped at the usage limit of {}.\n\n{}", work.from, &text[..cut])
                    }
                };
                let mut prompt = match &work.role {
                    Some(role) if role.id == roles::ORCHESTRATOR => {
                        let task = format!("{task}\n\nThe roles that the agent started still run. See them with: superior agent team");
                        roles::orchestrator_prompt(role, &this.state.agent_roles, &this.state.profiles, Some(&work.new_profile), &task)
                    }
                    Some(role) => roles::role_prompt(role, &task),
                    None => task,
                };
                if let Some(lead) = &work.lead {
                    prompt.push_str(&format!(
                        "\n\nIf you are stuck, tell your lead: superior agent prompt {} \"...\"",
                        super::agent_notes::short(lead)
                    ));
                }
                prompt.push_str(&this.notes_request(&work.new));
                if let Err(error) = &file {
                    this.notice = Some(format!("Cannot write the handoff file ({error}). The prompt has the handoff."));
                }
                this.submit_when_ready(work.new.clone(), prompt, cx);
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_for_a_replaced_pane_go_to_the_newest_successor() {
        let mut f = Fallbacks::default();
        f.next.insert("aaaa1111".into(), "bbbb2222".into());
        f.next.insert("bbbb2222".into(), "cccc3333".into());
        assert_eq!(f.follow("aaaa1111").as_deref(), Some("cccc3333"));
        assert_eq!(f.follow("aaaa").as_deref(), Some("cccc3333"));
        assert_eq!(f.follow("bbbb2222").as_deref(), Some("cccc3333"));
        assert_eq!(f.follow("cccc3333"), None);
        assert_eq!(f.follow("aa"), None, "a short prefix does not count");
        f.next.insert("aaaa9999".into(), "dddd4444".into());
        assert_eq!(f.follow("aaaa"), None, "an ambiguous prefix does not count");
    }
}
