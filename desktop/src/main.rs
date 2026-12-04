//! Superior desktop app, Rust + GPUI rewrite (work in progress).

mod agents;
mod attachments;
mod chat;
mod file_content;
mod forge;
mod git;
mod gitdata;
mod panes;
mod profiles;
mod project_files;
mod relay;
mod icons;
mod usage;
mod usage_cache;
mod usage_reset;
mod state;
mod terminal;
mod theme;
mod ui;
mod workspace_image;
mod workspace_layout;

use gpui::{
    point, px, size, App, AppContext, Application, Bounds, KeyBinding, Menu, MenuItem, TitlebarOptions,
    WindowBounds, WindowOptions,
};
use terminal::{Clear, Copy, Paste};
use ui::{
    CloseTab, CloseTerminal, DecreaseFont, IncreaseFont, NewTab, NewTerminal, NextPane, NextTab, OpenSettings, PrevPane, PrevTab,
    Quit, SelectTab, Superior, ToggleSidebar,
    SaveFile,
};

fn key_bindings() -> Vec<KeyBinding> {
    let m = if cfg!(target_os = "macos") { "cmd" } else { "ctrl-shift" };
    let term = Some("Terminal");
    // Tabs: Cmd+Shift on macOS, Ctrl+Alt elsewhere (Ctrl+Shift is the main modifier there).
    let t = if cfg!(target_os = "macos") { "cmd-shift" } else { "ctrl-alt" };
    let digit = if cfg!(target_os = "macos") { "cmd" } else { "ctrl-alt" };
    let select_tab = (1..=9).map(|n| KeyBinding::new(&format!("{digit}-{n}"), SelectTab(n - 1), None));
    vec![
        KeyBinding::new(&format!("{m}-t"), NewTerminal, None),
        KeyBinding::new(&format!("{m}-w"), CloseTerminal, None),
        KeyBinding::new(&format!("{m}-,"), OpenSettings, None),
        KeyBinding::new(&format!("{m}-b"), ToggleSidebar, None),
        KeyBinding::new(&format!("{m}-="), IncreaseFont, None),
        KeyBinding::new(&format!("{m}--"), DecreaseFont, None),
        KeyBinding::new(&format!("{m}-]"), NextPane, None),
        KeyBinding::new(&format!("{m}-["), PrevPane, None),
        KeyBinding::new(&format!("{t}-t"), NewTab, None),
        KeyBinding::new(&format!("{t}-w"), CloseTab, None),
        KeyBinding::new(&format!("{t}-]"), NextTab, None),
        KeyBinding::new(&format!("{t}-["), PrevTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PrevTab, None),
        KeyBinding::new(&format!("{m}-q"), Quit, None),
        KeyBinding::new(if cfg!(target_os = "macos") { "cmd-s" } else { "ctrl-s" }, SaveFile, Some("FileEditor")),
        KeyBinding::new(&format!("{m}-v"), Paste, term),
        KeyBinding::new(&format!("{m}-c"), Copy, term),
        KeyBinding::new(&format!("{m}-k"), Clear, term),
    ]
    .into_iter()
    .chain(select_tab)
    .collect()
}

/// Variables that tie a process to the agent session that started this app
/// (for example `cargo run` inside Claude Code). Terminals must not inherit
/// them: Claude Code then stops saving its transcript, and the "default"
/// account would use the parent's config folder.
const INHERITED_AGENT_VARS: &[&str] = &[
    "CLAUDECODE",
    "CLAUDE_PID",
    "CLAUDE_EFFORT",
    "CLAUDE_CONFIG_DIR",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_CHILD_NOTES_DIR",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_SSE_PORT",
    "CODEX_HOME",
    "CODEX_THREAD_ID",
    "CODEX_SANDBOX",
    "CODEX_SANDBOX_NETWORK_DISABLED",
];

fn main() {
    // Before any thread starts: removing variables is not thread safe.
    for var in INHERITED_AGENT_VARS {
        std::env::remove_var(var);
    }
    if std::env::args_os().nth(1).is_some_and(|arg| arg == terminal::daemon::ARG) {
        if let Err(error) = terminal::daemon::run() {
            eprintln!("superior terminal daemon: {error:#}");
            std::process::exit(1);
        }
        return;
    }
    let _terminal_layout_lock = match ui::lock_terminal_layout() {
        Ok(lock) => lock,
        Err(error) => {
            eprintln!("superior: cannot open terminal layout: {error}");
            return;
        }
    };
    Application::new().with_assets(icons::Assets).run(|cx: &mut App| {
        gpui_component::init(cx);
        cx.bind_keys(key_bindings());
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.set_menus(vec![
            Menu {
                name: "Superior".into(),
                items: vec![
                    MenuItem::action("Settings…", OpenSettings),
                    MenuItem::separator(),
                    MenuItem::action("Quit Superior", Quit),
                ],
            },
            Menu {
                name: "Terminal".into(),
                items: vec![
                    MenuItem::action("New Terminal", NewTerminal),
                    MenuItem::action("Close Terminal", CloseTerminal),
                    MenuItem::action("Toggle Sidebar", ToggleSidebar),
                    MenuItem::separator(),
                    MenuItem::action("Copy", Copy),
                    MenuItem::action("Paste", Paste),
                    MenuItem::action("Clear", Clear),
                ],
            },
        ]);

        let bounds = Bounds::centered(None, size(px(1280.0), px(820.0)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                // macOS: hide the native title bar; our top bar draws under the traffic lights.
                titlebar: Some(TitlebarOptions {
                    title: None,
                    appears_transparent: cfg!(target_os = "macos"),
                    traffic_light_position: Some(point(px(13.0), px(12.0))),
                }),
                window_min_size: Some(size(px(720.0), px(420.0))),
                ..Default::default()
            },
            |window, cx| {
                let superior = cx.new(|cx| Superior::new(window, cx));
                cx.new(|cx| gpui_component::Root::new(superior, window, cx))
            },
        );
        if let Err(err) = window {
            eprintln!("superior: cannot open window: {err}");
            cx.quit();
        }
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}
