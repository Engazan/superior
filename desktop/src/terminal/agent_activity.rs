//! Agent states inferred from live terminal titles and the bottom of the screen.

use super::{activity_from_title, Activity};
use crate::agents::Provider;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::Line;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::Term;
use serde::{Deserialize, Serialize};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Observation {
    Unknown,
    Working,
    Waiting,
    Ready,
    Interrupted,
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
}

impl AgentActivity {
    pub fn state(&self) -> Activity {
        self.state
    }

    pub fn ready(&self) -> bool {
        self.ready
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

    pub(super) fn should_inspect(&mut self, generation: u64) -> bool {
        self.inspected_generation.replace(generation) != Some(generation)
    }

    pub(super) fn observe(&mut self, observation: Observation) {
        // Input in a dialog of a running turn answers it; it starts no turn.
        if self.state == Activity::Waiting && observation != Observation::Waiting && self.turn_started {
            self.input_pending = false;
        }
        self.state = match observation {
            Observation::Unknown if self.state == Activity::Waiting => {
                if self.turn_started {
                    Activity::Working
                } else {
                    Activity::Idle
                }
            }
            Observation::Unknown => return,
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

fn prompt(line: &str, marker: char) -> bool {
    let Some(rest) = line.strip_prefix(marker) else {
        return false;
    };
    // A selected numbered option uses the same arrow as Claude's composer.
    !rest
        .trim_start()
        .split_once('.')
        .is_some_and(|(number, text)| {
            !number.is_empty()
                && number.bytes().all(|c| c.is_ascii_digit())
                && text.starts_with(' ')
        })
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
    (end.saturating_sub(18)..end)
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

/// Gemini CLI puts its state in the window title (`ui.dynamicWindowTitle`,
/// on by default): ✋ Action Required, ✦ <thought> or ⏲ Working…, ◇ Ready.
/// Without it, the screen shows the dialogs and the "(esc to cancel, 3s)" timer.
fn detect_gemini(title: &str, lines: &[&str]) -> Observation {
    match title.trim_start().chars().next() {
        Some('✋') => return Observation::Waiting,
        Some('✦' | '⏲') => return Observation::Working,
        Some('◇') => return Observation::Ready,
        _ => {}
    }
    let recent: Vec<String> = lines.iter().rev().take(14).map(|l| l.to_ascii_lowercase()).collect();
    let has = |text: &str| recent.iter().any(|l| l.contains(text));
    if has("waiting for user confirmation") || has("allow execution of") || has("apply this change?") || has("do you trust") {
        Observation::Waiting
    } else if has("(esc to cancel, ") {
        Observation::Working
    } else if has("type your message") {
        Observation::Ready
    } else {
        Observation::Unknown
    }
}

pub(super) fn detect(provider: Provider, title: &str, screen: &[String]) -> Observation {
    let marker = match provider {
        Provider::Claude => '❯',
        Provider::Codex => '›',
        Provider::Gemini => {
            let lines: Vec<&str> = screen.iter().map(|line| line.trim()).collect();
            return detect_gemini(title, &lines);
        }
    };
    let lines: Vec<_> = screen.iter().map(|line| line.trim()).collect();
    let end = lines
        .iter()
        .rposition(|line| !line.is_empty())
        .map_or(0, |row| row + 1);
    let lines = &lines[..end];
    let last_prompt = lines.iter().rposition(|line| prompt(line, marker));
    let after_prompt = &lines[last_prompt.map_or(0, |row| row + 1)..];
    let live_dialog = after_prompt.join(" ").to_ascii_lowercase();
    let has = |text| live_dialog.contains(text);
    let footer = after_prompt
        .iter()
        .rev()
        .filter(|line| !line.is_empty())
        .take(6);
    let has_control = |text: &str| {
        footer.clone().any(|line| {
            line.trim_start_matches(['│', '╰'])
                .trim_start()
                .to_ascii_lowercase()
                .starts_with(text)
        })
    };
    let options = after_prompt.iter().any(|line| {
        let line = line
            .trim_start_matches(['❯', '›', '>'])
            .trim_start()
            .to_ascii_lowercase();
        line.split_once(". ").is_some_and(|(index, text)| {
            !index.is_empty()
                && index.bytes().all(|c| c.is_ascii_digit())
                && (text.starts_with("yes") || text.starts_with("no"))
        })
    });
    let working_title = activity_from_title(title) == Some(Activity::Working)
        || (provider == Provider::Codex
            && title
                .split_whitespace()
                .any(|word| word.chars().count() == 1 && "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏".contains(word)));

    let waiting = match provider {
        Provider::Claude => {
            let confirmation = has("do you want to proceed?")
                || has("do you want to allow this connection?")
                || has("run a dynamic workflow?");
            let form = has("esc to cancel")
                && (has_control("enter to confirm")
                    || (has_control("enter to select") && has("to navigate")));
            let permission = confirmation
                && options
                && (has("esc to cancel") || has("bash command") || has("tab to amend"));
            let mcp_question = has("requests your input")
                && has("esc to cancel")
                && has("accept")
                && has("decline");
            form || permission || mcp_question
        }
        Provider::Gemini => false,
        Provider::Codex => {
            title.to_ascii_lowercase().contains("action required")
                || has_control("press enter to confirm or esc to cancel")
                || has_control("enter to submit answer")
                || has_control("enter to submit all")
                || ((has("allow command?") || has("would you like to run"))
                    && (options || has("esc to cancel")))
                || (has("trust this folder?") && has("trust and continue"))
                || (has("do you trust the contents of this directory?") && options)
        }
    };
    if waiting {
        return Observation::Waiting;
    }

    let footer_working = lines.iter().rev().take(6).any(|line| {
        let line = line.to_ascii_lowercase();
        let interrupt_hint = line.contains("esc to interrupt")
            && (line.starts_with("esc to interrupt")
                || line.ends_with("to interrupt)")
                || line.starts_with(['⏵', '⏸']));
        let elapsed_spinner = provider == Provider::Claude
            && line.starts_with(['✳', '✶', '✻', '✽'])
            && line
                .split_once("… (")
                .is_some_and(|(_, timer)| timer.starts_with(|c: char| c.is_ascii_digit()));
        interrupt_hint || elapsed_spinner
    });
    if working_title || footer_working {
        return Observation::Working;
    }

    let interrupted = lines.iter().rev().take(8).any(|line| {
        let line = line.trim_start_matches(['■', '•']).trim_start();
        line.starts_with("Conversation interrupted")
            || line.starts_with("Interrupted · What should Claude do instead?")
    });
    if interrupted {
        return Observation::Interrupted;
    }

    // A composer is evidence of readiness only near the live footer.
    let composer = last_prompt.is_some_and(|row| lines.len() - row <= 5);
    match provider {
        Provider::Claude if activity_from_title(title) == Some(Activity::Idle) || composer => {
            Observation::Ready
        }
        Provider::Codex if composer => Observation::Ready,
        _ => Observation::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(provider: Provider, title: &str, text: &str) -> Observation {
        detect(
            provider,
            title,
            &text.lines().map(str::to_owned).collect::<Vec<_>>(),
        )
    }

    #[test]
    fn recognizes_supported_dialogs_and_working_titles() {
        assert_eq!(
            screen(
                Provider::Claude,
                "✳ Claude Code",
                "Bash command\nDo you want to proceed?\n❯ 1. Yes\n  2. No\nEsc to cancel"
            ),
            Observation::Waiting
        );
        assert_eq!(screen(Provider::Claude, "✳ Claude Code", "Choose a migration strategy\n❯ 1. Incremental\nEnter to select · Arrow keys to navigate · Esc to cancel"), Observation::Waiting);
        assert_eq!(
            screen(Provider::Codex, "Codex - Action Required", ""),
            Observation::Waiting
        );
        assert_eq!(
            screen(
                Provider::Codex,
                "Codex",
                "Can I run the tests?\n> 1. Yes (y)\nPress Enter to confirm or Esc to cancel"
            ),
            Observation::Waiting
        );
        assert_eq!(
            screen(Provider::Codex, "Codex ⠋", "› Explain this repository"),
            Observation::Working
        );
        assert_eq!(
            screen(Provider::Claude, "◐ Claude Code", "❯"),
            Observation::Working
        );
    }

    #[test]
    fn gemini_reads_its_title_and_screen() {
        assert_eq!(screen(Provider::Gemini, "✋  Action Required (superior)", ""), Observation::Waiting);
        assert_eq!(screen(Provider::Gemini, "✦  Reading the tests (superior)", ""), Observation::Working);
        assert_eq!(screen(Provider::Gemini, "⏲  Working… (superior)", ""), Observation::Working);
        assert_eq!(screen(Provider::Gemini, "◇  Ready (superior)", ""), Observation::Ready);
        let title = "Gemini CLI (superior)";
        assert_eq!(screen(Provider::Gemini, title, "Allow execution of [Shell]?\n● 1. Allow once"), Observation::Waiting);
        assert_eq!(screen(Provider::Gemini, title, "⠋ Thinking... (esc to cancel, 4s)"), Observation::Working);
        assert_eq!(screen(Provider::Gemini, title, "│ >   Type your message or @path/to/file │"), Observation::Ready);
        assert_eq!(screen(Provider::Gemini, title, "plain output"), Observation::Unknown);
    }

    #[test]
    fn ignores_old_dialogs_and_plain_text() {
        assert_eq!(screen(Provider::Codex, "Codex", "Press Enter to confirm or Esc to cancel\n• Done\n› New prompt\n  Type / for commands"), Observation::Ready);
        assert_eq!(
            screen(
                Provider::Claude,
                "✳ Claude Code",
                "Select model\nEnter to set as default · Esc to cancel\n❯ Sonnet"
            ),
            Observation::Ready
        );
        assert_eq!(
            screen(Provider::Codex, "Codex", "I could ask: Allow command?"),
            Observation::Unknown
        );
    }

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
    fn interrupted_turn_does_not_finish() {
        let mut tracker = AgentActivity::default();
        tracker.observe(Observation::Working);
        tracker.observe(screen(
            Provider::Codex,
            "Codex",
            "■ Conversation interrupted\n›",
        ));
        tracker.observe(Observation::Ready);
        assert_eq!(tracker.state(), Activity::Idle);
    }

    #[test]
    fn finds_dialog_above_blank_rows_in_a_live_terminal() {
        use alacritty_terminal::event::VoidListener;
        use alacritty_terminal::term::{test::TermSize, Config};
        use alacritty_terminal::vte::ansi::Processor;

        let mut term = Term::new(Config::default(), &TermSize::new(100, 40), VoidListener);
        let mut parser: Processor = Processor::new();
        parser.advance(
            &mut term,
            "Bash command\r\nDo you want to proceed?\r\n❯ 1. Yes\r\n2. No\r\nEsc to cancel"
                .as_bytes(),
        );
        assert_eq!(
            detect(Provider::Claude, "✳ Claude Code", &live_screen(&term)),
            Observation::Waiting
        );
    }
}
