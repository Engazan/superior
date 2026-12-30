//! Superior desktop app, Rust + GPUI rewrite (work in progress).

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod agents;
mod attachments;
mod chat;
mod control;
mod docker;
mod file_content;
mod file_finder;
mod file_types;
mod forge;
mod git;
mod git_graph;
mod gitdata;
mod handoff;
mod intelligence;
mod limit_fallback;
mod output_links;
mod panes;
mod profiles;
mod process;
mod project_files;
mod projects;
mod relay;
mod roles;
mod shortcuts;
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

use gpui::{point, px, size, App, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowOptions};
use ui::{Quit, Superior};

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
    "GEMINI_CLI_HOME",
    "SUPERIOR_AGENT_PROVIDER",
    "CODEX_HOME",
    "CODEX_THREAD_ID",
    "CODEX_SANDBOX",
    "CODEX_SANDBOX_NETWORK_DISABLED",
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|arg| control::cli::is_command(arg)) {
        std::process::exit(control::cli::run(args));
    }
    // Before any thread starts: removing variables is not thread safe.
    for var in INHERITED_AGENT_VARS {
        std::env::remove_var(var);
    }
    // A nested app must not pass its parent pane's project access to children.
    std::env::remove_var(control::ENV_PROJECT_KEY);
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
    gpui_platform::application().with_assets(icons::Assets).run(|cx: &mut App| {
        gpui_component::init(cx);
        // gpui-component moves the focus on Tab before a view sees the key, so
        // forms lost the focus. Our forms and terminals handle Tab themselves.
        cx.bind_keys([
            gpui::KeyBinding::new("tab", gpui::NoAction, Some("Root")),
            gpui::KeyBinding::new("shift-tab", gpui::NoAction, Some("Root")),
        ]);
        // Default keys until the window loads the user's (Superior::new).
        ui::apply_shortcuts(&Default::default(), false, cx);
        cx.on_action(|_: &Quit, cx| cx.quit());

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
        cx.spawn(async move |cx| {
            if let Err(err) = window.await {
                eprintln!("superior: cannot open window: {err}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}
