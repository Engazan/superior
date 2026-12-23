//! Keyboard shortcuts: the list of commands, their default keys per
//! platform, and the keys the user set in Settings → Keyboard shortcuts.

use crate::terminal::{Clear, Copy, InterruptProcess, Paste};
use crate::ui::{
    RunCommand, CloseTab, CloseTerminal, DecreaseFont, IncreaseFont, NewTab, NewTerminal, NextPane, NextTab, OpenSettings, PrevPane,
    PrevTab, Quit, SaveFile, SelectTab, ToggleSidebar,
};
use gpui::{KeyBinding, Keystroke, OperatingSystem};
use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;

const MAC: bool = cfg!(target_os = "macos");

/// The OS that `secondary-` and key names resolve for.
const OS: OperatingSystem = if MAC {
    OperatingSystem::Mac
} else if cfg!(windows) {
    OperatingSystem::Windows
} else {
    OperatingSystem::Linux
};

/// Parse one keystroke that the user typed or saved.
fn parse(key: &str) -> Result<Keystroke, gpui::InvalidKeystrokeError> {
    Keystroke::parse_with_os(key, OS)
}

/// A `'static` copy of `key`, for gpui key bindings. Each distinct key is
/// kept once, so binding the keys again does not use more memory.
fn intern(key: &str) -> &'static str {
    static KEYS: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let mut keys = KEYS.lock().unwrap_or_else(|e| e.into_inner());
    let keys = keys.get_or_insert_with(HashSet::new);
    if let Some(found) = keys.get(key) {
        return found;
    }
    let leaked: &'static str = Box::leak(key.to_string().into_boxed_str());
    keys.insert(leaked);
    leaked
}

/// Keys the user changed: command id → keystrokes ("cmd-t"). An empty list
/// removes the shortcut. Commands that are not here use their default keys.
pub type Overrides = BTreeMap<String, Vec<String>>;

pub struct Command {
    pub id: &'static str,
    pub label: &'static str,
    pub group: &'static str,
}

const fn cmd(id: &'static str, label: &'static str, group: &'static str) -> Command {
    Command { id, label, group }
}

pub const COMMANDS: &[Command] = &[
    cmd("new-terminal", "New terminal", "Terminals"),
    cmd("close-terminal", "Close terminal", "Terminals"),
    cmd("next-pane", "Next terminal", "Terminals"),
    cmd("prev-pane", "Previous terminal", "Terminals"),
    cmd("copy", "Copy", "Terminals"),
    cmd("paste", "Paste", "Terminals"),
    cmd("interrupt-process", "Interrupt process", "Terminals"),
    cmd("clear", "Clear the terminal", "Terminals"),
    cmd("new-tab", "New tab", "Tabs"),
    cmd("close-tab", "Close tab", "Tabs"),
    cmd("next-tab", "Next tab", "Tabs"),
    cmd("prev-tab", "Previous tab", "Tabs"),
    cmd("tab-1", "Go to tab 1", "Tabs"),
    cmd("tab-2", "Go to tab 2", "Tabs"),
    cmd("tab-3", "Go to tab 3", "Tabs"),
    cmd("tab-4", "Go to tab 4", "Tabs"),
    cmd("tab-5", "Go to tab 5", "Tabs"),
    cmd("tab-6", "Go to tab 6", "Tabs"),
    cmd("tab-7", "Go to tab 7", "Tabs"),
    cmd("tab-8", "Go to tab 8", "Tabs"),
    cmd("tab-9", "Go to tab 9", "Tabs"),
    cmd("toggle-sidebar", "Show or hide the sidebar", "Window"),
    cmd("increase-font", "Bigger font", "Window"),
    cmd("decrease-font", "Smaller font", "Window"),
    cmd("open-settings", "Open settings", "Window"),
    cmd("open-shortcuts", "Keyboard shortcuts", "Window"),
    cmd("command-palette", "Command palette", "Window"),
    cmd("quit", "Quit Superior", "Window"),
    cmd("save-file", "Save file", "Files"),
    cmd("find-file", "Find a file by name (also Shift Shift)", "Files"),
    cmd("maximize-pane", "Maximize or restore the terminal", "Terminals"),
    cmd("toggle-chat", "Show the chat or the terminal of an agent", "Terminals"),
    cmd("arrange-panes", "Arrange the terminals as a grid", "Terminals"),
    cmd("rename-tab", "Rename tab", "Tabs"),
    cmd("move-tab-left", "Move tab left", "Tabs"),
    cmd("move-tab-right", "Move tab right", "Tabs"),
    cmd("open-folder", "Open a folder as a workspace", "Workspace"),
    cmd("new-worktree", "New worktree", "Workspace"),
    cmd("rename-workspace", "Rename workspace", "Workspace"),
    cmd("reveal-workspace", "Show the folder in the file manager", "Workspace"),
    cmd("copy-workspace-path", "Copy the folder path", "Workspace"),
    cmd("workspace-layout", "Workspace layout", "Workspace"),
    cmd("remove-worktree", "Remove worktree", "Workspace"),
    cmd("mode-agents", "Agents", "Modes"),
    cmd("mode-git", "Git", "Modes"),
    cmd("mode-dashboard", "Dashboard", "Modes"),
    cmd("mode-files", "Files", "Modes"),
    cmd("mode-projects", "Projects", "Modes"),
    cmd("git-fetch", "Fetch", "Git"),
    cmd("git-pull", "Pull", "Git"),
    cmd("git-push", "Push", "Git"),
];

pub const GROUPS: [&str; 7] = ["Terminals", "Tabs", "Workspace", "Modes", "Git", "Window", "Files"];
pub const TERMINAL_INPUT_COMMANDS: [&str; 3] = ["copy", "paste", "interrupt-process"];

/// Default keys of a command on this platform.
pub fn default_keys(id: &str) -> Vec<String> {
    // Main modifier: Cmd on macOS, Ctrl+Shift elsewhere (Ctrl alone goes to the shell).
    let m = if MAC { "cmd" } else { "ctrl-shift" };
    // Tabs: Cmd+Shift on macOS, Ctrl+Alt elsewhere.
    let t = if MAC { "cmd-shift" } else { "ctrl-alt" };
    let digit = if MAC { "cmd" } else { "ctrl-alt" };
    let keys: Vec<String> = match id {
        "new-terminal" => vec![format!("{m}-t")],
        "close-terminal" => vec![format!("{m}-w")],
        "next-pane" => vec![format!("{m}-]")],
        "prev-pane" => vec![format!("{m}-[")],
        "paste" if cfg!(windows) => vec!["ctrl-shift-v".into(), "ctrl-v".into()],
        "copy" => vec![format!("{m}-c")],
        "paste" => vec![format!("{m}-v")],
        "interrupt-process" if cfg!(windows) => vec!["ctrl-c".into(), "ctrl-shift-x".into()],
        "interrupt-process" => vec!["ctrl-c".into()],
        // Cmd+K opens the command palette; clearing the terminal adds Shift.
        "command-palette" => vec![format!("{m}-k")],
        "find-file" => vec![format!("{m}-p")],
        "clear" => vec![if MAC { "cmd-shift-k".into() } else { "ctrl-alt-shift-k".into() }],
        "new-tab" => vec![format!("{t}-t")],
        "close-tab" => vec![format!("{t}-w")],
        "next-tab" => vec![format!("{t}-]"), "ctrl-tab".into()],
        "prev-tab" => vec![format!("{t}-["), "ctrl-shift-tab".into()],
        "toggle-sidebar" => vec![format!("{m}-b")],
        "increase-font" => vec![format!("{m}-=")],
        "decrease-font" => vec![format!("{m}--")],
        "open-settings" => vec![format!("{m}-,")],
        "quit" => vec![format!("{m}-q")],
        "save-file" => vec![if MAC { "cmd-s" } else { "ctrl-s" }.into()],
        "maximize-pane" => vec![format!("{m}-shift-enter")],
        "new-worktree" => vec![format!("{m}-alt-n")],
        "open-folder" => vec![format!("{m}-o")],
        mode if mode.starts_with("mode-") => {
            let n = ["mode-agents", "mode-git", "mode-dashboard", "mode-files", "mode-projects"].iter().position(|m| *m == mode).map_or(0, |i| i + 1);
            vec![if MAC { format!("cmd-alt-{n}") } else { format!("ctrl-alt-shift-{n}") }]
        }
        tab => match tab.strip_prefix("tab-") {
            Some(n) => vec![format!("{digit}-{n}")],
            None => Vec::new(),
        },
    };
    keys
}

/// Explicit assignments take precedence over defaults added in later versions.
pub fn keys(id: &str, overrides: &Overrides) -> Vec<String> {
    match overrides.get(id) {
        Some(keys) => keys.iter().filter(|k| valid(k)).cloned().collect(),
        None => default_keys(id)
            .into_iter()
            .filter(|key| {
                !COMMANDS.iter().any(|other| {
                    other.id != id
                        && overrides.get(other.id).is_some_and(|assigned| {
                            assigned.iter().any(|existing| same(existing, key))
                        })
                })
            })
            .collect(),
    }
}

/// One keystroke that gpui can parse ("cmd-shift-t").
pub fn valid(key: &str) -> bool {
    !key.is_empty() && !key.contains(' ') && parse(key).is_ok()
}

fn binding(id: &'static str, key: &str) -> Option<KeyBinding> {
    parse(key).ok()?;
    let key = intern(key);
    let term = Some("Terminal");
    Some(match id {
        "new-terminal" => KeyBinding::new(key, NewTerminal, None),
        "close-terminal" => KeyBinding::new(key, CloseTerminal, None),
        "next-pane" => KeyBinding::new(key, NextPane, None),
        "prev-pane" => KeyBinding::new(key, PrevPane, None),
        "copy" => KeyBinding::new(key, Copy, term),
        "paste" => KeyBinding::new(key, Paste, term),
        "interrupt-process" => KeyBinding::new(key, InterruptProcess, term),
        "clear" => KeyBinding::new(key, Clear, term),
        "new-tab" => KeyBinding::new(key, NewTab, None),
        "close-tab" => KeyBinding::new(key, CloseTab, None),
        "next-tab" => KeyBinding::new(key, NextTab, None),
        "prev-tab" => KeyBinding::new(key, PrevTab, None),
        "toggle-sidebar" => KeyBinding::new(key, ToggleSidebar, None),
        "increase-font" => KeyBinding::new(key, IncreaseFont, None),
        "decrease-font" => KeyBinding::new(key, DecreaseFont, None),
        "open-settings" => KeyBinding::new(key, OpenSettings, None),
        "quit" => KeyBinding::new(key, Quit, None),
        "save-file" => KeyBinding::new(key, SaveFile, Some("FileEditor")),
        tab if tab.starts_with("tab-") => {
            let n: usize = tab.strip_prefix("tab-")?.parse().ok()?;
            KeyBinding::new(key, SelectTab(n.checked_sub(1)?), None)
        }
        // Menu actions, modes and git: one action with the command's id.
        id => KeyBinding::new(key, RunCommand(id), None),
    })
}

/// The action a command's keys run, to run it from the command palette.
pub fn action(id: &'static str) -> Option<Box<dyn gpui::Action>> {
    binding(id, "f20").map(|b| b.action().boxed_clone())
}

/// All key bindings of the app with the user's keys.
pub fn key_bindings(overrides: &Overrides) -> Vec<KeyBinding> {
    COMMANDS
        .iter()
        .flat_map(|c| keys(c.id, overrides).into_iter().filter_map(move |k| binding(c.id, &k)))
        .collect()
}

/// Names of the actions this module binds, to replace only them in the keymap.
/// Every command counts, also one without default keys.
pub fn action_names() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = COMMANDS.iter().filter_map(|c| binding(c.id, "f20")).map(|b| b.action().name()).collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// Both keystrokes are the same keys, whatever the order of the modifiers.
pub fn same(a: &str, b: &str) -> bool {
    match (parse(a), parse(b)) {
        (Ok(a), Ok(b)) => a.modifiers == b.modifiers && a.key == b.key,
        _ => a == b,
    }
}

/// The command that uses `key` now, other than `except`.
pub fn used_by(key: &str, except: &str, overrides: &Overrides) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.id != except && keys(c.id, overrides).iter().any(|k| same(k, key)))
}

/// Keystroke of a key press for a shortcut. A shortcut needs Cmd, Ctrl or
/// Alt, except function keys. Returns `None` for a modifier key alone.
pub fn from_keystroke(k: &Keystroke) -> Option<String> {
    let key = k.key.as_str();
    if matches!(key, "shift" | "control" | "alt" | "platform" | "function" | "") {
        return None;
    }
    let m = &k.modifiers;
    let function_key = key.len() > 1 && key.starts_with('f') && key[1..].chars().all(|c| c.is_ascii_digit());
    if !(m.platform || m.control || m.alt || function_key) {
        return None;
    }
    let mut out = String::new();
    for (on, name) in [(m.control, "ctrl-"), (m.alt, "alt-"), (m.platform, "cmd-"), (m.shift, "shift-")] {
        if on {
            out.push_str(name);
        }
    }
    out.push_str(key);
    valid(&out).then_some(out)
}

/// A keystroke for people: "⌃⌥⇧⌘T" on macOS, "Ctrl+Alt+T" elsewhere.
pub fn label(key: &str) -> String {
    let Ok(k) = parse(key) else { return key.to_string() };
    let m = k.modifiers;
    let name = match k.key.as_str() {
        "tab" => if MAC { "⇥" } else { "Tab" }.to_string(),
        "enter" => if MAC { "↩" } else { "Enter" }.to_string(),
        "backspace" => if MAC { "⌫" } else { "Backspace" }.to_string(),
        "escape" => "Esc".to_string(),
        "space" => "Space".to_string(),
        "up" => "↑".to_string(),
        "down" => "↓".to_string(),
        "left" => "←".to_string(),
        "right" => "→".to_string(),
        other if other.chars().count() == 1 => other.to_uppercase(),
        other => {
            let mut c = other.chars();
            c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
        }
    };
    if MAC {
        let mut out = String::new();
        for (on, glyph) in [(m.control, '⌃'), (m.alt, '⌥'), (m.shift, '⇧'), (m.platform, '⌘')] {
            if on {
                out.push(glyph);
            }
        }
        out + &name
    } else {
        let mut parts: Vec<&str> = Vec::new();
        for (on, word) in [(m.control, "Ctrl"), (m.alt, "Alt"), (m.shift, "Shift"), (m.platform, "Super")] {
            if on {
                parts.push(word);
            }
        }
        parts.push(&name);
        parts.join("+")
    }
}

/// Label of the first key of a command, or "" when it has none.
pub fn first_label(id: &str, overrides: &Overrides) -> String {
    keys(id, overrides).first().map(|k| label(k)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn windows_supports_independent_copy_paste_and_interrupt_keys() {
        assert_eq!(default_keys("copy"), ["ctrl-shift-c"]);
        assert_eq!(default_keys("paste"), ["ctrl-shift-v", "ctrl-v"]);
        assert_eq!(default_keys("interrupt-process"), ["ctrl-c", "ctrl-shift-x"]);
        let overrides = Overrides::from([("copy".into(), vec!["ctrl-c".into()])]);
        assert_eq!(keys("copy", &overrides), ["ctrl-c"]);
        assert_eq!(keys("interrupt-process", &overrides), ["ctrl-shift-x"]);
    }

    #[test]
    fn terminal_copy_and_interrupt_are_separate_actions() {
        let copy = binding("copy", "ctrl-c").unwrap();
        let interrupt = binding("interrupt-process", "ctrl-c").unwrap();
        assert_ne!(copy.action().name(), interrupt.action().name());
        assert!(action_names().contains(&interrupt.action().name()));
        let overrides = Overrides::from([("interrupt-process".into(), default_keys("copy"))]);
        assert!(keys("copy", &overrides).is_empty());
        assert_eq!(keys("interrupt-process", &overrides), default_keys("copy"));
    }

    #[test]
    fn every_command_binds_and_its_default_keys_are_valid() {
        for c in COMMANDS {
            // Menu commands may have no default keys; the user can add them.
            assert!(binding(c.id, "f20").is_some(), "{}", c.id);
            for k in default_keys(c.id) {
                assert!(valid(&k), "{}: {k}", c.id);
            }
            assert!(GROUPS.contains(&c.group));
        }
        assert!(COMMANDS.iter().all(|c| COMMANDS.iter().filter(|o| o.id == c.id).count() == 1), "ids are unique");
    }

    #[test]
    fn default_keys_do_not_overlap() {
        let all: Vec<(&str, String)> = COMMANDS.iter().flat_map(|c| default_keys(c.id).into_iter().map(move |k| (c.id, k))).collect();
        for (i, (a, ka)) in all.iter().enumerate() {
            for (b, kb) in &all[i + 1..] {
                assert!(!same(ka, kb), "{a} and {b} share {ka}");
            }
        }
    }

    #[test]
    fn menu_commands_without_keys_still_replace_their_bindings() {
        let o = Overrides::from([("rename-tab".into(), vec!["cmd-alt-r".into()])]);
        assert!(key_bindings(&o).iter().any(|b| b.action().name() == binding("rename-tab", "f20").unwrap().action().name()));
        assert!(action_names().contains(&binding("rename-tab", "f20").unwrap().action().name()));
        assert!(default_keys("rename-tab").is_empty());
    }

    #[test]
    fn overrides_replace_or_remove_keys() {
        let mut o = Overrides::new();
        o.insert("new-tab".into(), vec!["ctrl-alt-n".into(), "not a key".into()]);
        o.insert("quit".into(), Vec::new());
        assert_eq!(keys("new-tab", &o), ["ctrl-alt-n"]);
        assert!(keys("quit", &o).is_empty());
        assert_eq!(keys("close-tab", &o), default_keys("close-tab"));
        assert_eq!(used_by("ctrl-alt-n", "x", &o).map(|c| c.id), Some("new-tab"));
        assert_eq!(used_by("ctrl-alt-n", "new-tab", &o).map(|c| c.id), None);
    }

    #[test]
    fn key_presses_need_a_modifier() {
        let k = |s: &str| from_keystroke(&parse(s).unwrap());
        assert_eq!(k("shift-cmd-t").as_deref(), Some("cmd-shift-t"));
        assert_eq!(k("t"), None);
        assert_eq!(k("shift-t"), None);
        assert_eq!(k("f5").as_deref(), Some("f5"));
        assert!(same("shift-cmd-t", "cmd-shift-t"));
        assert!(!same("cmd-t", "cmd-shift-t"));
    }

    #[test]
    fn labels_are_readable() {
        if MAC {
            assert_eq!(label("cmd-shift-t"), "⇧⌘T");
            assert_eq!(label("ctrl-tab"), "⌃⇥");
        } else {
            assert_eq!(label("ctrl-alt-t"), "Ctrl+Alt+T");
        }
    }
}
