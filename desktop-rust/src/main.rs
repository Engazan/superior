//! Superior desktop app, Rust + GPUI rewrite (work in progress).

mod agents;
mod forge;
mod git;
mod gitdata;
mod panes;
mod profiles;
mod icons;
mod usage;
mod state;
mod terminal;
mod theme;
mod ui;
mod workspace_image;

use gpui::{
    point, px, size, App, AppContext, Application, Bounds, KeyBinding, Menu, MenuItem, TitlebarOptions,
    WindowBounds, WindowOptions,
};
use terminal::{Clear, Copy, Paste};
use ui::{ToggleSidebar, CloseTerminal, DecreaseFont, IncreaseFont, NewTerminal, NextTab, OpenSettings, PrevTab, Quit, Superior};

fn key_bindings() -> Vec<KeyBinding> {
    let m = if cfg!(target_os = "macos") { "cmd" } else { "ctrl-shift" };
    let term = Some("Terminal");
    vec![
        KeyBinding::new(&format!("{m}-t"), NewTerminal, None),
        KeyBinding::new(&format!("{m}-w"), CloseTerminal, None),
        KeyBinding::new(&format!("{m}-,"), OpenSettings, None),
        KeyBinding::new(&format!("{m}-b"), ToggleSidebar, None),
        KeyBinding::new(&format!("{m}-="), IncreaseFont, None),
        KeyBinding::new(&format!("{m}--"), DecreaseFont, None),
        KeyBinding::new(&format!("{m}-]"), NextTab, None),
        KeyBinding::new(&format!("{m}-["), PrevTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PrevTab, None),
        KeyBinding::new(&format!("{m}-q"), Quit, None),
        KeyBinding::new(&format!("{m}-v"), Paste, term),
        KeyBinding::new(&format!("{m}-c"), Copy, term),
        KeyBinding::new(&format!("{m}-k"), Clear, term),
    ]
}

fn main() {
    Application::new().with_assets(icons::Assets).run(|cx: &mut App| {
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
            |window, cx| cx.new(|cx| Superior::new(window, cx)),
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
