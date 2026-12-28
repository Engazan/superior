//! Agent states inferred from live terminal titles and the bottom of the screen.
//! The screen rules live in `agent_rules`.

use super::Activity;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::Line;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::Term;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// A new agent's screen changes while its CLI starts: no state for this long.
const STARTUP_GRACE: Duration = Duration::from_secs(3);
/// A weak sign of the prompt must stay this many checks before a turn ends.
const READY_CHECKS: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Observation {
    Unknown,
    Working,
    Waiting,
    /// The CLI shows its prompt: a sure sign (Claude's prompt box, its title).
    Ready,
    /// A prompt that output can still follow (Codex's composer line).
    ReadyWeak,
    Interrupted,
    /// A screen that tells nothing new (a transcript viewer, a picker).
    Frozen,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct AgentActivity {
    state: Activity,
    turn_started: bool,
    #[serde(skip)]
    inspected_generation: Option<u64>,
    /// The CLI showed its input prompt at least once.
    #[serde(skip)]
    ready: bool,
    /// Input (keys, chat, phone, `superior agent send`) or a launch prompt
    /// arrived after the last turn started.
    #[serde(skip)]
    input_pending: bool,
    #[serde(skip)]
    input_seen: Option<Instant>,
    /// Input started the current or last turn. A turn without it comes from
    /// the agent itself: a scheduled task, /loop or background work.
    prompted: bool,
    /// First check of this agent, for the startup grace.
    #[serde(skip)]
    first_check: Option<Instant>,
    /// Weak prompt signs seen in a row while working.
    #[serde(skip)]
    weak_ready: u8,
    /// The turn ended with a usage limit message on the screen.
    #[serde(skip)]
    limit: bool,
}

impl AgentActivity {
    pub fn state(&self) -> Activity {
        self.state
    }

    pub fn ready(&self) -> bool {
        self.ready
    }

    /// The agent stopped at its usage limit: the CLI shows the message.
    pub fn limit_hit(&self) -> bool {
        self.limit
    }

    /// Note whether the screen shows a usage limit message. Only a settled
    /// agent is at its limit; a new turn clears it.
    pub(super) fn note_limit(&mut self, shown: bool) {
        self.limit = shown && matches!(self.state, Activity::Done | Activity::Idle);
    }

    /// A new agent: its first turn runs the prompt it was started with.
    pub fn launched() -> Self {
        Self { input_pending: true, ..Self::default() }
    }

    /// The agent started the current or last turn itself, without input.
    pub fn self_started(&self) -> bool {
        !self.prompted
    }

    /// Note the time of the terminal's last input.
    pub(super) fn note_input(&mut self, last_input: Option<Instant>) {
        if last_input.is_some() && last_input != self.input_seen {
            self.input_seen = last_input;
            self.input_pending = true;
        }
    }

    /// Check the screen when it changed, and again while a weak prompt sign
    /// waits for confirmation. Nothing is checked in the startup grace.
    pub(super) fn should_inspect(&mut self, generation: u64) -> bool {
        let first = *self.first_check.get_or_insert_with(Instant::now);
        if first.elapsed() < STARTUP_GRACE {
            return false;
        }
        let changed = self.inspected_generation.replace(generation) != Some(generation);
        changed || self.weak_ready > 0
    }

    pub(super) fn observe(&mut self, observation: Observation) {
        // Input in a dialog of a running turn answers it; it starts no turn.
        if self.state == Activity::Waiting && observation != Observation::Waiting && self.turn_started {
            self.input_pending = false;
        }
        if observation != Observation::ReadyWeak {
            self.weak_ready = 0;
        }
        self.state = match observation {
            Observation::Unknown if self.state == Activity::Waiting => {
                if self.turn_started {
                    Activity::Working
                } else {
                    Activity::Idle
                }
            }
            Observation::Unknown | Observation::Frozen => return,
            Observation::ReadyWeak if self.state == Activity::Working => {
                self.weak_ready += 1;
                if self.weak_ready < READY_CHECKS {
                    return;
                }
                self.weak_ready = 0;
                return self.observe(Observation::Ready);
            }
            Observation::ReadyWeak => return self.observe(Observation::Ready),
            Observation::Working => {
                if !std::mem::replace(&mut self.turn_started, true) {
                    self.prompted = std::mem::take(&mut self.input_pending);
                }
                Activity::Working
            }
            Observation::Waiting => Activity::Waiting,
            Observation::Ready => {
                self.ready = true;
                if std::mem::take(&mut self.turn_started) || self.state == Activity::Done {
                    Activity::Done
                } else {
                    Activity::Idle
                }
            }
            Observation::Interrupted => {
                self.turn_started = false;
                Activity::Idle
            }
        };
    }

    pub fn mark_seen(&mut self) -> bool {
        if self.state == Activity::Done {
            self.state = Activity::Idle;
            true
        } else {
            false
        }
    }
}

pub(super) fn live_screen<T>(term: &Term<T>) -> Vec<String> {
    let grid = term.grid();
    let displayable = |cell: &alacritty_terminal::term::cell::Cell| {
        !cell
            .flags
            .intersects(Flags::HIDDEN | Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
    };
    let end = (0..grid.screen_lines())
        .rfind(|row| {
            (&grid[Line(*row as i32)])
                .into_iter()
                .any(|cell| displayable(cell) && cell.c != '\0' && !cell.c.is_whitespace())
        })
        .map_or(0, |row| row + 1);
    (end.saturating_sub(30)..end)
        .map(|row| {
            (&grid[Line(row as i32)])
                .into_iter()
                .filter_map(|cell| {
                    if cell
                        .flags
                        .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                    {
                        return None;
                    }
                    Some(if cell.c == '\0' || cell.flags.contains(Flags::HIDDEN) {
                        ' '
                    } else {
                        cell.c
                    })
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_requires_a_turn_and_stays_until_seen() {
        let mut tracker = AgentActivity::default();
        tracker.observe(Observation::Ready);
        assert_eq!(tracker.state(), Activity::Idle);
        tracker.observe(Observation::Waiting);
        assert_eq!(tracker.state(), Activity::Waiting);
        tracker.observe(Observation::Ready);
        assert_eq!(tracker.state(), Activity::Idle);

        tracker.observe(Observation::Working);
        tracker.observe(Observation::Unknown);
        assert_eq!(tracker.state(), Activity::Working);
        tracker.observe(Observation::Waiting);
        tracker.observe(Observation::Working);
        tracker.observe(Observation::Ready);
        tracker.observe(Observation::Ready);
        assert_eq!(tracker.state(), Activity::Done);
        assert!(tracker.mark_seen());
        tracker.observe(Observation::Ready);
        assert_eq!(tracker.state(), Activity::Idle);
    }

    #[test]
    fn a_turn_without_input_is_self_started() {
        let input = Instant::now();
        let mut tracker = AgentActivity::launched();
        tracker.observe(Observation::Working);
        tracker.observe(Observation::Ready);
        assert_eq!(tracker.state(), Activity::Done);
        assert!(!tracker.self_started(), "the launch prompt starts the first turn");

        // A scheduled task fires: no input since the last turn.
        tracker.observe(Observation::Working);
        tracker.observe(Observation::Ready);
        assert!(tracker.self_started());

        // The user answers a dialog in a self-started turn: still self-started.
        tracker.observe(Observation::Working);
        tracker.observe(Observation::Waiting);
        tracker.note_input(Some(input));
        tracker.observe(Observation::Working);
        tracker.observe(Observation::Ready);
        assert!(tracker.self_started());
        tracker.observe(Observation::Working);
        assert!(tracker.self_started(), "the answer does not start the next turn");
        tracker.observe(Observation::Ready);

        // The user types a prompt.
        tracker.note_input(Some(input + std::time::Duration::from_secs(1)));
        tracker.observe(Observation::Working);
        tracker.observe(Observation::Ready);
        assert!(!tracker.self_started());
    }

    #[test]
    fn a_weak_prompt_needs_confirmation_and_frozen_screens_change_nothing() {
        let mut tracker = AgentActivity::default();
        tracker.observe(Observation::Working);
        tracker.observe(Observation::ReadyWeak);
        tracker.observe(Observation::ReadyWeak);
        assert_eq!(tracker.state(), Activity::Working);
        tracker.observe(Observation::Frozen);
        tracker.observe(Observation::ReadyWeak);
        assert_eq!(tracker.state(), Activity::Working, "a frozen screen resets the count");
        tracker.observe(Observation::ReadyWeak);
        tracker.observe(Observation::ReadyWeak);
        assert_eq!(tracker.state(), Activity::Done);
        tracker.observe(Observation::Working);
        tracker.observe(Observation::Ready);
        assert_eq!(tracker.state(), Activity::Done, "a sure prompt ends the turn at once");
    }

    #[test]
    fn the_startup_grace_checks_nothing() {
        let mut tracker = AgentActivity::default();
        assert!(!tracker.should_inspect(1));
        tracker.first_check = Instant::now().checked_sub(STARTUP_GRACE);
        assert!(tracker.should_inspect(1));
        assert!(!tracker.should_inspect(1));
        tracker.weak_ready = 1;
        assert!(tracker.should_inspect(1), "a weak prompt is checked again");
    }

    #[test]
    fn only_a_settled_agent_is_at_its_limit() {
        let mut tracker = AgentActivity::default();
        tracker.observe(Observation::Working);
        tracker.note_limit(true);
        assert!(!tracker.limit_hit(), "the turn still runs");
        tracker.observe(Observation::Ready);
        tracker.note_limit(true);
        assert!(tracker.limit_hit());
        tracker.observe(Observation::Working);
        tracker.note_limit(false);
        assert!(!tracker.limit_hit());
    }

    #[test]
    fn interrupted_turn_does_not_finish() {
        let mut tracker = AgentActivity::default();
        tracker.observe(Observation::Working);
        tracker.observe(Observation::Interrupted);
        tracker.observe(Observation::Ready);
        assert_eq!(tracker.state(), Activity::Idle);
    }

}
