//! Screen rules that tell what an agent CLI does: works, waits for an answer,
//! or shows its prompt. Each rule looks at one part of the screen: the prompt
//! box, the text after the last horizontal rule, or the bottom lines.
//! Rules adapted from herdr's detection manifests (Apache-2.0).

use super::activity_from_title;
use super::agent_activity::Observation;
use super::Activity;
use crate::agents::Provider;

/// A line of `─` (Claude draws its prompt box and dialogs with them).
fn is_rule(line: &str) -> bool {
    let trimmed = line.trim();
    let dashes = trimmed.chars().take_while(|&c| c == '─').count();
    dashes > 0 && (dashes >= 3 || trimmed.chars().skip(dashes).all(char::is_whitespace))
}

/// The lines between the last two horizontal rules: Claude's prompt box.
fn prompt_box<'a, 'b>(lines: &'b [&'a str]) -> Option<&'b [&'a str]> {
    let mut rules = lines.iter().enumerate().rev().filter(|(_, l)| is_rule(l)).map(|(i, _)| i);
    let bottom = rules.next()?;
    let top = rules.next()?;
    Some(&lines[top + 1..bottom])
}

/// The lines after the last horizontal rule: a live dialog, not old output.
fn after_last_rule<'a, 'b>(lines: &'b [&'a str]) -> &'b [&'a str] {
    lines.iter().rposition(|l| is_rule(l)).map_or(lines, |i| &lines[i + 1..])
}

fn lower(lines: &[&str]) -> String {
    lines.join("\n").to_lowercase()
}

/// A numbered Yes/No option line, with or without the selection arrow.
fn yes_no_option(line: &str) -> bool {
    let line = line.trim_start().trim_start_matches(['❯', '›', '>']).trim_start().to_ascii_lowercase();
    line.split_once(". ").is_some_and(|(index, text)| {
        !index.is_empty() && index.bytes().all(|c| c.is_ascii_digit()) && (text.starts_with("yes") || text.starts_with("no"))
    })
}

/// Claude's composer line: `❯` that is not a selected numbered option.
fn prompt(line: &str, marker: char) -> bool {
    let Some(rest) = line.strip_prefix(marker) else { return false };
    !rest.trim_start().split_once('.').is_some_and(|(number, text)| {
        !number.is_empty() && number.bytes().all(|c| c.is_ascii_digit()) && text.starts_with(' ')
    })
}

const NAVIGATE: [&str; 5] = ["tab/arrow keys to navigate", "arrow keys to navigate", "arrows to navigate", "↑/↓ to navigate", "↑↓ to navigate"];

fn claude_waiting(lines: &[&str]) -> bool {
    let recent = lower(lines);
    let live = lower(after_last_rule(lines));
    let options = lines.iter().any(|l| yes_no_option(l));
    let form = live.contains("esc to cancel")
        && (live.contains("enter to confirm") || (live.contains("enter to select") && NAVIGATE.iter().any(|n| live.contains(n))));
    let bash = recent.contains("do you want to proceed?")
        && ["bash command", "bash(", "contains expansion", "tab to amend", "ctrl+e to explain"].iter().any(|t| recent.contains(t))
        && options;
    let permission = live.contains("do you want to proceed?") && live.contains("esc to cancel") && options;
    let connection = recent.contains("do you want to allow this connection?") && options;
    let workflow = recent.contains("run a dynamic workflow?") && recent.contains("esc to cancel");
    let mcp = recent.contains("requests your input")
        && recent.contains("esc to cancel")
        && lines.iter().any(|l| {
            let l = l.trim_start().trim_start_matches('❯').trim_start();
            l.starts_with("Accept") || l.starts_with("Decline")
        });
    form || bash || permission || connection || workflow || mcp
}

fn claude_working(lines: &[&str]) -> bool {
    let bottom: Vec<&str> = lines.iter().rev().filter(|l| !l.trim().is_empty()).take(12).copied().collect();
    let footer = bottom.iter().any(|l| {
        let l = l.trim_start();
        l.starts_with(['⏸', '⏵']) && l.to_ascii_lowercase().contains("esc to interrupt")
            || l.to_ascii_lowercase().starts_with("esc to interrupt")
    });
    // A spinner line: "✻ Cogitating… (12s · ↑ 3k tokens)".
    let spinner = bottom.iter().any(|l| {
        let l = l.trim_start();
        l.starts_with(['*', '·', '✢', '✳', '✶', '✻', '✽'])
            && l.split_once('…').is_some_and(|(_, rest)| {
                let rest = rest.trim_start();
                rest.is_empty() || rest.strip_prefix('(').is_some_and(|t| t.starts_with(|c: char| c.is_ascii_digit()))
            })
    });
    let background = bottom.iter().any(|l| {
        let l = l.trim();
        (l.contains("Waiting for ") && (l.ends_with("background agents to finish") || l.ends_with("background agent to finish")))
            || (l.contains("MCP task") && l.ends_with("still running"))
    });
    let last5: Vec<&str> = bottom.iter().take(5).copied().collect();
    let btw = last5.iter().any(|l| l.trim_start().starts_with("/btw")) && last5.iter().any(|l| l.to_ascii_lowercase().trim_end().ends_with("esc to close"));
    footer || spinner || background || btw
}

/// Screens that change nothing: the transcript viewer and the model picker.
fn claude_frozen(lines: &[&str]) -> bool {
    let bottom: Vec<&str> = lines.iter().rev().filter(|l| !l.trim().is_empty()).take(3).copied().collect();
    let bottom = lower(&bottom);
    let transcript = bottom.contains("showing detailed transcript")
        && ["ctrl+o", "ctrl+e", "↑↓ scroll", "? for shortcuts"].iter().any(|t| bottom.contains(t));
    let recent = lower(lines);
    let picker = recent.contains("select model")
        && recent.contains("enter to set as default")
        && recent.contains("esc to cancel")
        && !recent.contains("do you want to proceed?")
        && !recent.contains("enter to select");
    transcript || picker
}

fn claude_ready(title: &str, lines: &[&str]) -> bool {
    let in_box = prompt_box(lines).is_some_and(|body| {
        let text = lower(body);
        body.iter().any(|l| prompt(l, '❯'))
            && !text.contains("enter to select")
            && !text.contains("esc to cancel")
            && !NAVIGATE.iter().any(|n| text.contains(n))
    });
    // Without a box (an older CLI), a composer near the bottom.
    let last_prompt = lines.iter().rposition(|l| prompt(l, '❯'));
    let composer = prompt_box(lines).is_none() && last_prompt.is_some_and(|row| lines.len() - row <= 5);
    in_box || composer || activity_from_title(title) == Some(Activity::Idle)
}

fn interrupted(lines: &[&str]) -> bool {
    lines.iter().rev().take(8).any(|line| {
        let line = line.trim_start_matches(['■', '•']).trim_start();
        line.starts_with("Conversation interrupted") || line.starts_with("Interrupted · What should Claude do instead?")
    })
}

fn detect_claude(title: &str, lines: &[&str]) -> Observation {
    if claude_frozen(lines) {
        return Observation::Frozen;
    }
    if claude_waiting(lines) {
        return Observation::Waiting;
    }
    if activity_from_title(title) == Some(Activity::Working) || claude_working(lines) {
        return Observation::Working;
    }
    if interrupted(lines) {
        return Observation::Interrupted;
    }
    if claude_ready(title, lines) {
        Observation::Ready
    } else {
        Observation::Unknown
    }
}

fn codex_spinner(title: &str) -> bool {
    title.split_whitespace().any(|word| word.chars().count() == 1 && "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏".contains(word))
}

fn detect_codex(title: &str, lines: &[&str]) -> Observation {
    let last_prompt = lines.iter().rposition(|l| prompt(l, '›'));
    let after_prompt = &lines[last_prompt.map_or(0, |row| row + 1)..];
    let before_prompt = &lines[..last_prompt.unwrap_or(lines.len())];
    let live = lower(after_prompt);
    let recent = lower(lines);
    let has_control = |text: &str| {
        after_prompt.iter().rev().filter(|l| !l.is_empty()).take(6).any(|l| {
            l.trim_start_matches(['│', '╰']).trim_start().to_ascii_lowercase().starts_with(text)
        })
    };
    let options = after_prompt.iter().any(|l| yes_no_option(l));
    if live.contains("↑/↓ to scroll") && live.contains("pgup/pgdn to") && live.contains("q to quit") {
        return Observation::Frozen;
    }
    let update = (recent.contains("update available!") && recent.contains("update now"))
        || (recent.contains("update available ·") && recent.contains("enter continue · esc skip"));
    let waiting = title.to_ascii_lowercase().contains("action required")
        || has_control("press enter to confirm or esc to cancel")
        || has_control("enter to submit answer")
        || has_control("enter to submit all")
        || ((live.contains("allow command?") || live.contains("would you like to run")) && (options || live.contains("esc to cancel")))
        || (recent.contains("trust this folder?") && recent.contains("trust and continue"))
        || (recent.contains("do you trust the contents of this directory?") && options)
        || update;
    if waiting {
        return Observation::Waiting;
    }
    let footer = lines.iter().rev().take(6).any(|l| {
        let l = l.to_ascii_lowercase();
        l.contains("esc to interrupt") && (l.starts_with("esc to interrupt") || l.ends_with("to interrupt)") || l.starts_with(['⏵', '⏸']))
    });
    // The live turn timer above the prompt: "• Working (12s • esc to interrupt)".
    let timer = before_prompt.iter().rev().filter(|l| !l.trim().is_empty()).take(4).any(|l| l.contains(" to interrupt)"));
    if codex_spinner(title) || footer || timer {
        return Observation::Working;
    }
    if interrupted(lines) {
        return Observation::Interrupted;
    }
    let composer = last_prompt.is_some_and(|row| lines.len() - row <= 5);
    if composer {
        Observation::ReadyWeak
    } else {
        Observation::Unknown
    }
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

/// Phrases of the usage limit messages of Claude Code, Codex and Gemini CLI.
/// They count at the start of a line or after an error mark.
const LIMIT_PHRASES: [&str; 7] = [
    "you've hit your limit",
    "you've hit your usage limit",
    "you've reached your usage limit",
    "usage limit reached",
    "weekly limit reached",
    "quota exceeded",
    "you have exhausted your daily quota",
];

/// Phrases only the CLIs print: they count anywhere in a line.
const LIMIT_MARKERS: [&str; 4] = ["limit reached · resets", "limit reached ∙ resets", "usage limit reached|", "usage_limit_reached"];

/// Marks the CLIs put before an error line: Claude `⎿`, Codex `■`, Gemini `✕`.
const ERROR_MARKS: [char; 5] = ['⎿', '■', '✕', '✗', '⚡'];

/// The bottom of the screen shows a usage limit message. Only error lines
/// count, so an answer that talks about limits is not taken for one.
pub(crate) fn limit_reached(screen: &[String]) -> bool {
    screen.iter().rev().filter(|l| !l.trim().is_empty()).take(12).any(|line| {
        let line = line.trim().to_lowercase().replace('’', "'");
        let text = line.trim_start_matches(ERROR_MARKS).trim_start();
        let marked = text.len() < line.len();
        LIMIT_MARKERS.iter().any(|p| text.contains(p))
            || LIMIT_PHRASES.iter().any(|p| text.starts_with(p) || (marked && text.contains(p)))
    })
}

pub(super) fn detect(provider: Provider, title: &str, screen: &[String]) -> Observation {
    let lines: Vec<&str> = screen.iter().map(|l| l.trim()).collect();
    let end = lines.iter().rposition(|l| !l.is_empty()).map_or(0, |row| row + 1);
    let lines = &lines[..end];
    match provider {
        Provider::Claude => detect_claude(title, lines),
        Provider::Codex => detect_codex(title, lines),
        Provider::Gemini => detect_gemini(title, lines),
    }
}

#[cfg(test)]
#[path = "agent_rules_tests.rs"]
mod tests;
