//! Welcome tour: shown at first start, skippable, and open again from
//! Settings → General. It shows the main features, creates one config
//! folder per extra AI account, and sets tabs and a few preferences.

use super::text_field::TextField;
use super::Superior;
use crate::agents::Provider;
use crate::state::{home_dir, valid_alias_dir};
use gpui::{Context, FocusHandle, KeyDownEvent, Window};

/// Most accounts of one provider the tour sets up, the default included.
pub const MAX_ACCOUNTS: usize = 9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Welcome,
    Accounts,
    Tabs,
    Preferences,
    Done,
}

impl Step {
    pub const ALL: [Step; 5] = [Step::Welcome, Step::Accounts, Step::Tabs, Step::Preferences, Step::Done];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    pub fn title(self) -> &'static str {
        match self {
            Step::Welcome => "Welcome",
            Step::Accounts => "AI accounts",
            Step::Tabs => "Worktree tabs",
            Step::Preferences => "Preferences",
            Step::Done => "Ready",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Step::Welcome => "What Superior does",
            Step::Accounts => "Claude, Codex, Gemini",
            Step::Tabs => "Tabs per worktree",
            Step::Preferences => "Theme and agent safety",
            Step::Done => "Start working",
        }
    }
}

/// New accounts of one provider, typed in the tour.
pub struct AccountDraft {
    pub provider: Provider,
    pub new: Vec<TextField>,
}

pub struct Onboarding {
    pub step: Step,
    pub accounts: [AccountDraft; Provider::ALL.len()],
    /// The account name field that receives typing: (provider, row).
    pub editing: Option<(usize, usize)>,
    pub focus: FocusHandle,
    pub error: Option<String>,
    /// Labels of the accounts the tour created.
    pub created: Vec<String>,
}

/// A free name for a new account folder, not in `taken`.
pub fn suggest_name(taken: &[String]) -> String {
    const NAMES: [&str; 4] = ["work", "personal", "client", "side"];
    NAMES
        .iter()
        .map(|n| n.to_string())
        .chain((2..).map(|n| format!("account-{n}")))
        .find(|n| !taken.contains(n))
        .unwrap_or_default()
}

/// Check the typed names of one provider. `taken` holds the names of its
/// accounts that already exist.
pub fn check_names(provider: Provider, names: &[String], taken: &[String]) -> Result<(), String> {
    let prefix = provider.dir_prefix();
    for (ix, name) in names.iter().enumerate() {
        if name.is_empty() {
            return Err(format!("Enter a name for each new {} account.", provider.label()));
        }
        if !valid_alias_dir(&format!("{prefix}{name}"), prefix) {
            return Err(format!("“{name}”: use lowercase letters, digits and “-”; start with a letter or digit."));
        }
        if taken.contains(name) || names[..ix].contains(name) {
            return Err(format!("{} already has an account “{name}”.", provider.label()));
        }
    }
    Ok(())
}

impl Superior {
    pub fn open_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        window.focus(&focus);
        self.launcher = None;
        self.onboarding = Some(Onboarding {
            step: Step::Welcome,
            accounts: Provider::ALL.map(|provider| AccountDraft { provider, new: Vec::new() }),
            editing: None,
            focus,
            error: None,
            created: Vec::new(),
        });
        cx.notify();
    }

    /// Names of the custom accounts `provider` already has.
    pub(super) fn account_names(&self, provider: Provider) -> Vec<String> {
        self.state.profiles.iter().filter(|p| p.provider == provider && !p.builtin).map(|p| p.name.clone()).collect()
    }

    /// Set how many accounts of a provider there are, the default included.
    pub(super) fn set_account_count(&mut self, slot: usize, count: usize, window: &mut Window, cx: &mut Context<Self>) {
        let provider = Provider::ALL[slot];
        let existing = self.account_names(provider);
        let Some(tour) = self.onboarding.as_mut() else { return };
        let wanted = count.clamp(1 + existing.len(), MAX_ACCOUNTS.max(1 + existing.len())) - 1 - existing.len();
        let draft = &mut tour.accounts[slot];
        while draft.new.len() > wanted {
            draft.new.pop();
        }
        while draft.new.len() < wanted {
            let mut taken = existing.clone();
            taken.extend(draft.new.iter().map(|f| f.text.clone()));
            draft.new.push(TextField { text: suggest_name(&taken), ..TextField::with_space('-') });
        }
        if tour.editing.is_some_and(|(s, row)| s == slot && row >= wanted) {
            tour.editing = None;
        }
        tour.error = None;
        window.focus(&tour.focus);
        cx.notify();
    }

    pub(super) fn edit_account_name(&mut self, slot: usize, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tour) = self.onboarding.as_mut() {
            tour.editing = Some((slot, row));
            window.focus(&tour.focus);
        }
        cx.notify();
    }

    /// Create `~/.<provider>-<name>` and add it as an account. Returns its label.
    /// Check the name with `check_names` first.
    pub(super) fn create_account_folder(&mut self, provider: Provider, name: &str) -> Result<String, String> {
        let dir = home_dir().join(format!("{}{name}", provider.dir_prefix()));
        std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
        self.state.add_profile(provider, &dir)?;
        Ok(format!("{} · {name}", provider.label()))
    }

    /// Create a folder and an agent profile for each new account.
    fn create_accounts(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        let Some(tour) = self.onboarding.as_ref() else { return Ok(()) };
        let plans: Vec<(Provider, Vec<String>)> = tour
            .accounts
            .iter()
            .map(|d| (d.provider, d.new.iter().map(|f| f.text.trim().trim_matches('-').to_string()).collect()))
            .collect();
        for (provider, names) in &plans {
            check_names(*provider, names, &self.account_names(*provider))?;
        }
        let mut created = Vec::new();
        for (provider, names) in plans {
            for name in names {
                created.push(self.create_account_folder(provider, &name)?);
            }
        }
        if !created.is_empty() {
            self.save();
            self.refresh_usage(crate::usage_cache::Refresh::Due, cx);
        }
        if let Some(tour) = self.onboarding.as_mut() {
            tour.created.extend(created);
            tour.accounts.iter_mut().for_each(|d| d.new.clear());
            tour.editing = None;
        }
        Ok(())
    }

    pub(super) fn onboarding_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(step) = self.onboarding.as_ref().map(|t| t.step) else { return };
        if step == Step::Done {
            return self.finish_onboarding(window, cx);
        }
        if step == Step::Accounts {
            if let Err(error) = self.create_accounts(cx) {
                if let Some(tour) = self.onboarding.as_mut() {
                    tour.error = Some(error);
                }
                cx.notify();
                return;
            }
        }
        if let Some(tour) = self.onboarding.as_mut() {
            tour.step = Step::ALL[(step.index() + 1).min(Step::ALL.len() - 1)];
            tour.error = None;
            tour.editing = None;
            window.focus(&tour.focus);
        }
        cx.notify();
    }

    pub(super) fn onboarding_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tour) = self.onboarding.as_mut() {
            tour.step = Step::ALL[tour.step.index().saturating_sub(1)];
            tour.error = None;
            tour.editing = None;
            window.focus(&tour.focus);
        }
        cx.notify();
    }

    /// Close the tour (finished or skipped); it does not open by itself again.
    pub(super) fn finish_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.onboarding = None;
        self.state.onboarded = true;
        self.save();
        self.focus_active(window, cx);
        cx.notify();
    }

    pub(super) fn onboarding_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        let Some(tour) = self.onboarding.as_mut() else { return };
        match (k.key.as_str(), tour.editing) {
            ("escape", Some(_)) => tour.editing = None,
            ("enter", Some(_)) => tour.editing = None,
            ("enter", None) => return self.onboarding_next(window, cx),
            (_, Some((slot, row))) => {
                let pasted = cx.read_from_clipboard().and_then(|c| c.text());
                let Some(field) = tour.accounts[slot].new.get_mut(row) else { return };
                if !field.key(k, || pasted) {
                    return;
                }
                field.text = field.text.to_lowercase();
                tour.error = None;
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_skip_taken_names() {
        assert_eq!(suggest_name(&[]), "work");
        assert_eq!(suggest_name(&["work".into(), "personal".into()]), "client");
        let all: Vec<String> = ["work", "personal", "client", "side", "account-2"].map(String::from).to_vec();
        assert_eq!(suggest_name(&all), "account-3");
    }

    #[test]
    fn names_must_be_valid_and_unique() {
        let ok = |names: &[&str], taken: &[&str]| {
            let names: Vec<String> = names.iter().map(|s| s.to_string()).collect();
            let taken: Vec<String> = taken.iter().map(|s| s.to_string()).collect();
            check_names(Provider::Claude, &names, &taken).is_ok()
        };
        assert!(ok(&["work", "client-2"], &["personal"]));
        assert!(!ok(&[""], &[]));
        assert!(!ok(&["Work"], &[]));
        assert!(!ok(&["-x"], &[]));
        assert!(!ok(&["work", "work"], &[]));
        assert!(!ok(&["work"], &["work"]));
    }
}
