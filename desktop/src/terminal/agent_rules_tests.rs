use super::*;
use crate::terminal::agent_activity::live_screen;
use alacritty_terminal::Term;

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
    assert_eq!(screen(Provider::Codex, "Codex", "Press Enter to confirm or Esc to cancel\n• Done\n› New prompt\n  Type / for commands"), Observation::ReadyWeak);
    assert_eq!(
        screen(
            Provider::Claude,
            "✳ Claude Code",
            "Select model\nEnter to set as default · Esc to cancel\n❯ Sonnet"
        ),
        Observation::Frozen,
        "the model picker changes no state"
    );
    assert_eq!(
        screen(Provider::Codex, "Codex", "I could ask: Allow command?"),
        Observation::Unknown
    );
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

const RULE: &str = "────────────────────────────────────────";

#[test]
fn claude_reads_the_prompt_box() {
    let ready = format!("● Done: 3 files changed.\n{RULE}\n❯ \n{RULE}\n  ? for shortcuts");
    assert_eq!(screen(Provider::Claude, "Claude Code", &ready), Observation::Ready);
    // A numbered choice in the box is a question, not the prompt.
    let choice = format!("{RULE}\n❯ 1. Incremental\n  2. Full\n{RULE}\nEnter to select · ↑/↓ to navigate · Esc to cancel");
    assert_eq!(screen(Provider::Claude, "Claude Code", &choice), Observation::Waiting);
    // An old dialog above the box does not count.
    let old = format!("Do you want to proceed?\n❯ 1. Yes\n  2. No\nEsc to cancel\n● Ran it.\n{RULE}\n❯ \n{RULE}");
    assert_eq!(screen(Provider::Claude, "Claude Code", &old), Observation::Ready);
}

#[test]
fn claude_working_cues() {
    let cases = [
        "✻ Cogitating… (12s · ↑ 3.1k tokens)",
        "  ⏵⏵ accept edits on (shift+tab to cycle) · esc to interrupt",
        "* Waiting for 2 background agents to finish",
        "✶ Running checks · 1 MCP task still running",
    ];
    for case in cases {
        let text = format!("{case}\n{RULE}\n❯ \n{RULE}");
        assert_eq!(screen(Provider::Claude, "Claude Code", &text), Observation::Working, "{case}");
    }
    let btw = "/btw how far are you?\n  Almost done with the tests.\n  Esc to close";
    assert_eq!(screen(Provider::Claude, "Claude Code", btw), Observation::Working);
    // A finished spinner line is history, not work.
    let done = format!("✻ Worked for 2m 3s\n{RULE}\n❯ \n{RULE}");
    assert_eq!(screen(Provider::Claude, "Claude Code", &done), Observation::Ready);
}

#[test]
fn claude_dialogs_wait() {
    let mcp = "MCP server \"github\" requests your input\n❯ Accept\n  Decline\nEsc to cancel";
    assert_eq!(screen(Provider::Claude, "Claude Code", mcp), Observation::Waiting);
    let workflow = "Run a dynamic workflow?\n❯ 1. Yes\n  2. No\nEsc to cancel";
    assert_eq!(screen(Provider::Claude, "Claude Code", workflow), Observation::Waiting);
    let form = format!("{RULE}\nPick a database\n❯ Postgres\n  SQLite\nEnter to confirm · Esc to cancel");
    assert_eq!(screen(Provider::Claude, "Claude Code", &form), Observation::Waiting);
}

#[test]
fn claude_transcript_viewer_is_frozen() {
    let text = "● Read 3 files\n  Showing detailed transcript · ctrl+o to toggle";
    assert_eq!(screen(Provider::Claude, "Claude Code", text), Observation::Frozen);
}

#[test]
fn codex_rules() {
    let timer = "• Working (12s • esc to interrupt)\n› ";
    assert_eq!(screen(Provider::Codex, "Codex", timer), Observation::Working);
    let update = "✨ Update available! 0.9 -> 1.0\n› 1. Update now\n  2. Skip\nPress enter to continue";
    assert_eq!(screen(Provider::Codex, "Codex", update), Observation::Waiting);
    let viewer = "› old prompt\n↑/↓ to scroll   pgup/pgdn to page   home/end to jump   q to quit   esc to edit prev";
    assert_eq!(screen(Provider::Codex, "Codex", viewer), Observation::Frozen);
}

fn limit(text: &str) -> bool {
    limit_reached(&text.lines().map(str::to_owned).collect::<Vec<_>>())
}

#[test]
fn recognizes_usage_limit_messages() {
    assert!(limit("> Fix the login\n  ⎿  You've hit your limit · resets 3pm (Europe/Bratislava)\n\n❯ "));
    assert!(limit("  ⎿  Claude AI usage limit reached|1767000000"));
    assert!(limit("■ You’ve hit your usage limit. Upgrade to Pro or try again in 2 days 3 hours.\n\n› Ask Codex"));
    assert!(limit("✕ Quota exceeded for quota metric 'Gemini 2.5 Pro Requests'"));
    assert!(limit("5-hour limit reached ∙ resets 5am\n/upgrade to increase your usage limit."));
}

#[test]
fn answers_about_limits_are_no_limit() {
    assert!(!limit("⏺ The CLI shows \"usage limit reached\" when the account is out of quota.\n❯ "));
    assert!(!limit("Approaching usage limit · resets at 3pm"));
    assert!(!limit(""));
    // Old output far above the bottom does not count.
    let old = format!("  ⎿  You've hit your limit\n{}", "line\n".repeat(20));
    assert!(!limit(&old));
}
