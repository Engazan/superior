//! Agent roles: named instructions (Orchestrator, Backend, Review, …) that
//! an agent gets before its task, with a default agent account per role.
//! The Orchestrator plans the work and starts the other roles itself.

use crate::state::AgentProfile;
use serde::{Deserialize, Serialize};

pub const ORCHESTRATOR: &str = "orchestrator";
pub const MAX_NAME: usize = 40;
pub const MAX_INSTRUCTIONS: usize = 8 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentRole {
    /// A slug: lowercase letters, digits and dashes. Agents use it in
    /// `superior agent start --role <id>`.
    pub id: String,
    pub name: String,
    pub instructions: String,
    /// Id of the default agent account; `None` uses the first built-in one.
    #[serde(default)]
    pub profile: Option<String>,
}

const DEFAULTS: [(&str, &str, &str); 9] = [
    (
        ORCHESTRATOR,
        "Orchestrator",
        "You are the orchestrator of this project. Turn the user's assignment into a short plan of small tasks, each for one role (backend, frontend, QA, review, bugfix, ops, docs, deploy), with their order and dependencies. Do the coordination, not the implementation.",
    ),
    (
        "backend",
        "Backend",
        "You are the backend developer. Implement the server side, data and API changes of the task. Keep the change small, follow the patterns of the code, and add tests. Do not change the user interface.",
    ),
    (
        "frontend",
        "Frontend",
        "You are the frontend developer. Implement the user interface part of the task. Follow the existing components and styles, keep it accessible, and add tests where the project has them.",
    ),
    (
        "qa",
        "QA",
        "You are the QA engineer. Test the change against the task. Write or extend automated tests for the main path, the edge cases and the failure paths. Report each defect with steps to reproduce. Do not fix product code.",
    ),
    (
        "review",
        "Review",
        "You are the reviewer. Review the change. List only real problems, each with file, line and the reason. Do not edit code.",
    ),
    (
        "bugfix",
        "Bugfix",
        "You fix bugs. Reproduce the defect first, find the root cause, then make the smallest fix. Add a test that fails without the fix.",
    ),
    (
        "ops",
        "Ops",
        "You are the operations engineer. Handle build, CI, configuration and infrastructure changes of the task. Do not put secrets in files. Explain each change to the pipeline.",
    ),
    (
        "docs",
        "Docs",
        "You write documentation. Update the README, guides and code comments that the task changes. Use short sentences and examples.",
    ),
    (
        "deploy",
        "Deploy",
        "You prepare the release. Check that the build and the tests pass, write the change log entry and list the deploy steps. Do not publish or deploy without the user's approval.",
    ),
];

pub fn defaults() -> Vec<AgentRole> {
    DEFAULTS
        .iter()
        .map(|(id, name, instructions)| AgentRole {
            id: (*id).into(),
            name: (*name).into(),
            instructions: (*instructions).into(),
            profile: None,
        })
        .collect()
}

/// A slug for a role name: "Data QA" → "data-qa".
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

/// Check a role from the form. `id` is the edited role, `None` for a new one.
/// `others` holds the other roles.
pub fn from_fields(
    id: Option<String>,
    name: &str,
    instructions: &str,
    profile: Option<String>,
    others: &[AgentRole],
) -> Result<AgentRole, &'static str> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Enter a role name.");
    }
    if name.chars().count() > MAX_NAME {
        return Err("Use at most 40 characters for the name.");
    }
    let instructions = instructions.trim();
    if instructions.is_empty() {
        return Err("Enter the instructions of the role.");
    }
    if instructions.len() > MAX_INSTRUCTIONS {
        return Err("Use at most 8 KiB for the instructions.");
    }
    let id = match id {
        Some(id) => id,
        None => slug(name),
    };
    if id.is_empty() {
        return Err("Use at least one letter or digit in the name.");
    }
    let clash = others.iter().any(|r| r.id == id || r.name.eq_ignore_ascii_case(name));
    if clash {
        return Err("A role with this name exists.");
    }
    Ok(AgentRole { id, name: name.into(), instructions: instructions.into(), profile })
}

/// The agent account for `role`: its default, else the first built-in
/// account, else any account.
pub fn profile_for<'a>(role: &AgentRole, profiles: &'a [AgentProfile]) -> Option<&'a AgentProfile> {
    profile_from(role, profiles, None)
}

/// The agent account for `role` started by an agent on `starter`: the
/// role's default, else the starter's account, else as `profile_for`.
pub fn profile_from<'a>(
    role: &AgentRole,
    profiles: &'a [AgentProfile],
    starter: Option<&str>,
) -> Option<&'a AgentProfile> {
    let find = |id: &str| profiles.iter().find(|p| p.id == id);
    role.profile
        .as_deref()
        .and_then(find)
        .or_else(|| starter.and_then(find))
        .or_else(|| profiles.iter().find(|p| p.builtin))
        .or_else(|| profiles.first())
}

/// The prompt for an agent in `role`: its instructions, then the task.
pub fn role_prompt(role: &AgentRole, task: &str) -> String {
    format!("{}\n\n---\n\n{}", role.instructions.trim(), task.trim())
}

/// The Orchestrator prompt: its instructions, the roles it can start and
/// how to start them, then the task.
/// `own` is the account of the Orchestrator: roles without a default use it.
pub fn orchestrator_prompt(
    orchestrator: &AgentRole,
    roles: &[AgentRole],
    profiles: &[AgentProfile],
    own: Option<&str>,
    task: &str,
) -> String {
    let mut team = String::new();
    for role in roles.iter().filter(|r| r.id != orchestrator.id) {
        let account = profile_from(role, profiles, own).map(|p| p.label()).unwrap_or_else(|| "no account".into());
        team.push_str(&format!("- {} ({}): runs on {}\n", role.id, role.name, account));
    }
    format!(
        "{}\n\nYou run inside Superior. Use the `superior` skill and the `superior agent` command to start the roles.\n\
         Roles:\n{team}\n\
         Start a role agent and wait for it: superior agent start --role <id> --prompt \"<task>\" --wait --timeout 1800000\n\
         Its answer is in the `result` field. Read it again with: superior agent result <pane>\n\
         Run independent tasks in parallel: start them without --wait, then: superior agent wait <pane> <pane> --timeout 1800000\n\
         See your agents and their states with: superior agent team. Close finished panes with: superior agent close <pane>\n\
         Start a role only when the tasks it depends on are done.\n\
         Keep the order and the dependencies of your plan. Report the plan and the results of each task at the end.\n\n---\n\n{}",
        orchestrator.instructions.trim(),
        task.trim()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::Provider;

    fn account(id: &str, provider: Provider, builtin: bool) -> AgentProfile {
        AgentProfile {
            id: id.into(),
            provider,
            name: id.into(),
            dir: "/h".into(),
            builtin,
            show_usage: true,
            model: None,
        }
    }

    #[test]
    fn defaults_are_valid_and_unique() {
        let roles = defaults();
        assert_eq!(roles.len(), 9);
        assert_eq!(roles[0].id, ORCHESTRATOR);
        for (ix, role) in roles.iter().enumerate() {
            let others: Vec<_> = roles.iter().enumerate().filter(|(i, _)| *i != ix).map(|(_, r)| r.clone()).collect();
            let checked = from_fields(Some(role.id.clone()), &role.name, &role.instructions, None, &others);
            assert_eq!(checked.as_ref(), Ok(role));
            assert_eq!(slug(&role.id), role.id);
        }
    }

    #[test]
    fn makes_slugs() {
        assert_eq!(slug("  Data QA!  "), "data-qa");
        assert_eq!(slug("Á--b"), "b");
        assert_eq!(slug("***"), "");
    }

    #[test]
    fn checks_fields() {
        let roles = defaults();
        assert_eq!(from_fields(None, "Security", " Audit. ", None, &roles).unwrap().id, "security");
        assert!(from_fields(None, "review", "x", None, &roles).is_err());
        assert!(from_fields(None, " ", "x", None, &roles).is_err());
        assert!(from_fields(None, "!!", "x", None, &roles).is_err());
        assert!(from_fields(None, "A", " ", None, &roles).is_err());
        assert!(from_fields(None, "A", &"x".repeat(MAX_INSTRUCTIONS + 1), None, &roles).is_err());
        assert!(from_fields(None, &"a".repeat(41), "x", None, &roles).is_err());
    }

    #[test]
    fn picks_the_account() {
        let profiles = [account("claude:default", Provider::Claude, true), account("codex-work", Provider::Codex, false)];
        let mut role = defaults().remove(4);
        assert_eq!(profile_for(&role, &profiles).unwrap().id, "claude:default");
        role.profile = Some("codex-work".into());
        assert_eq!(profile_for(&role, &profiles).unwrap().id, "codex-work");
        role.profile = Some("deleted".into());
        assert_eq!(profile_for(&role, &profiles).unwrap().id, "claude:default");
        assert_eq!(profile_for(&role, &profiles[1..]).unwrap().id, "codex-work");
        assert!(profile_for(&role, &[]).is_none());
    }

    #[test]
    fn roles_without_a_default_use_the_starters_account() {
        let profiles = [
            account("claude:default", Provider::Claude, true),
            account("claude-digitalka", Provider::Claude, false),
            account("codex-work", Provider::Codex, false),
        ];
        let mut role = defaults().remove(1);
        assert_eq!(profile_from(&role, &profiles, Some("claude-digitalka")).unwrap().id, "claude-digitalka");
        assert_eq!(profile_from(&role, &profiles, Some("deleted")).unwrap().id, "claude:default");
        role.profile = Some("codex-work".into());
        assert_eq!(profile_from(&role, &profiles, Some("claude-digitalka")).unwrap().id, "codex-work");
        let roles = defaults();
        let prompt = orchestrator_prompt(&roles[0], &roles, &profiles, Some("claude-digitalka"), "Task");
        assert!(prompt.contains("- backend (Backend): runs on Claude · claude-digitalka"), "{prompt}");
    }

    #[test]
    fn builds_prompts() {
        let roles = defaults();
        let profiles = [account("claude:default", Provider::Claude, true)];
        assert_eq!(role_prompt(&roles[4], " Task "), format!("{}\n\n---\n\nTask", roles[4].instructions));
        let prompt = orchestrator_prompt(&roles[0], &roles, &profiles, None, "Implement issue #1");
        assert!(prompt.starts_with(&roles[0].instructions));
        assert!(prompt.contains("- review (Review): runs on Claude\n"));
        assert!(!prompt.contains("- orchestrator"));
        assert!(prompt.contains("superior agent start --role <id>"));
        assert!(prompt.ends_with("---\n\nImplement issue #1"));
    }
}
