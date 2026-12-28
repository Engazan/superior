//! The usage limit rule: when an agent stops at the usage limit of its
//! account, Superior starts the same work on the next account of a list.
//! The rule is off by default.

use crate::state::AgentProfile;
use crate::usage::{UsageReading, UsageStatus};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LimitFallback {
    pub enabled: bool,
    /// Account ids in the order Superior tries them.
    pub accounts: Vec<String>,
    /// Also the agents that an agent started (`superior agent start --role`).
    pub role_agents: bool,
    /// Also the agents the user started, not only those of Projects.
    pub all_agents: bool,
    /// Agents keep notes of their progress for the next agent.
    pub agent_notes: bool,
}

impl Default for LimitFallback {
    fn default() -> Self {
        Self { enabled: false, accounts: Vec::new(), role_agents: true, all_agents: false, agent_notes: false }
    }
}

impl LimitFallback {
    /// Add the account at the end of the list, or take it out of the list.
    pub fn toggle(&mut self, id: &str) {
        match self.accounts.iter().position(|a| a == id) {
            Some(at) => {
                self.accounts.remove(at);
            }
            None => self.accounts.push(id.to_string()),
        }
    }

    /// Move the account one place up (`up`) or down in the list.
    pub fn shift(&mut self, id: &str, up: bool) {
        let Some(at) = self.accounts.iter().position(|a| a == id) else { return };
        let to = if up { at.checked_sub(1) } else { Some(at + 1).filter(|&t| t < self.accounts.len()) };
        if let Some(to) = to {
            self.accounts.swap(at, to);
        }
    }
}

/// The reading says that the account has no usage left now.
pub fn exhausted(reading: &UsageReading, now_ms: i64) -> bool {
    reading.status == UsageStatus::Ready
        && reading.windows.iter().any(|w| w.used_percent >= 100.0 && w.resets_at.is_none_or(|at| at > now_ms))
}

/// The account that continues the work of `current`: the next one in the
/// list after `current` (from the start when it is not in the list), then
/// around. Accounts that the work used (`used`) or that have no usage
/// left (`exhausted`) are skipped.
pub fn next_account<'a>(
    rule: &LimitFallback,
    profiles: &'a [AgentProfile],
    current: &str,
    used: &[String],
    exhausted: impl Fn(&str) -> bool,
) -> Option<&'a AgentProfile> {
    let start = rule.accounts.iter().position(|a| a == current).map_or(0, |at| at + 1);
    let count = rule.accounts.len();
    (0..count)
        .map(|step| &rule.accounts[(start + step) % count])
        .filter(|id| id.as_str() != current && !used.contains(id) && !exhausted(id))
        .find_map(|id| profiles.iter().find(|p| &p.id == id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::Provider;
    use crate::usage::UsageWindow;

    fn account(id: &str) -> AgentProfile {
        AgentProfile { id: id.into(), provider: Provider::Claude, name: id.into(), dir: "/h".into(), builtin: false, show_usage: true, model: None }
    }

    fn rule(ids: &[&str]) -> LimitFallback {
        LimitFallback { enabled: true, accounts: ids.iter().map(|s| s.to_string()).collect(), ..Default::default() }
    }

    #[test]
    fn the_rule_is_off_by_default_and_old_settings_read() {
        assert!(!LimitFallback::default().enabled);
        let read: LimitFallback = serde_json::from_str(r#"{"enabled": true}"#).unwrap();
        assert!(read.enabled && read.role_agents && !read.agent_notes);
    }

    #[test]
    fn picks_the_next_account_in_order() {
        let profiles = [account("a"), account("b"), account("c")];
        let none = |_: &str| false;
        let r = rule(&["a", "b", "c"]);
        assert_eq!(next_account(&r, &profiles, "a", &[], none).unwrap().id, "b");
        assert_eq!(next_account(&r, &profiles, "c", &[], none).unwrap().id, "a");
        assert_eq!(next_account(&r, &profiles, "x", &[], none).unwrap().id, "a");
        assert_eq!(next_account(&r, &profiles, "a", &["b".into()], none).unwrap().id, "c");
        assert_eq!(next_account(&r, &profiles, "a", &[], |id| id == "b").unwrap().id, "c");
        assert!(next_account(&r, &profiles, "a", &["b".into(), "c".into()], none).is_none());
        assert!(next_account(&rule(&["gone"]), &profiles, "a", &[], none).is_none());
        assert!(next_account(&rule(&[]), &profiles, "a", &[], none).is_none());
    }

    #[test]
    fn edits_the_list() {
        let mut r = rule(&["a", "b"]);
        r.toggle("c");
        r.shift("c", true);
        assert_eq!(r.accounts, ["a", "c", "b"]);
        r.shift("a", true);
        r.shift("b", false);
        r.toggle("a");
        assert_eq!(r.accounts, ["c", "b"]);
    }

    #[test]
    fn a_full_window_before_its_reset_is_exhausted() {
        let reading = |used: f64, resets_at: Option<i64>| UsageReading {
            windows: vec![UsageWindow { label: "5h".into(), used_percent: used, resets_at }],
            ..UsageReading::status(UsageStatus::Ready)
        };
        assert!(exhausted(&reading(100.0, Some(2_000)), 1_000));
        assert!(exhausted(&reading(100.0, None), 1_000));
        assert!(!exhausted(&reading(100.0, Some(500)), 1_000));
        assert!(!exhausted(&reading(99.0, None), 1_000));
        assert!(!exhausted(&UsageReading::status(UsageStatus::NoData), 1_000));
    }
}
