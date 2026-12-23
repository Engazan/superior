//! Settings → Keyboard shortcuts: every command with its keys. Click a key
//! (or "+") and press the new keys; Esc cancels, Backspace removes the key.

use super::settings_kit::{card, empty_state, group, wrap_row};
use super::widgets::outlined;
use super::{CloseTerminal, NewTerminal, OpenSettings, Quit, RunCommand, Superior, ToggleSidebar};
use crate::shortcuts::{self, Overrides, COMMANDS, GROUPS, TERMINAL_INPUT_COMMANDS};
use crate::terminal::{Clear, Copy, Paste};
use crate::icons::icon;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, App, Context, KeyBinding, KeyDownEvent, Menu, MenuItem, Window};

/// Replace the app's own key bindings with `overrides` (others stay). While
/// a shortcut is recorded the app has none, so a key press reaches the page.
pub fn apply_shortcuts(overrides: &Overrides, recording: bool, cx: &mut App) {
    let names = shortcuts::action_names();
    let kept: Vec<KeyBinding> =
        cx.key_bindings().borrow().bindings().filter(|b| !names.contains(&b.action().name())).cloned().collect();
    cx.clear_key_bindings();
    cx.bind_keys(kept);
    if !recording {
        cx.bind_keys(shortcuts::key_bindings(overrides));
    }
    // Menus read their key equivalents from the keymap.
    cx.set_menus(vec![
        Menu {
            name: "Superior".into(),
            disabled: false,
            items: vec![
                MenuItem::action("Settings…", OpenSettings),
                MenuItem::action("Keyboard Shortcuts…", RunCommand("open-shortcuts")),
                MenuItem::separator(),
                MenuItem::action("Quit Superior", Quit),
            ],
        },
        Menu {
            name: "Terminal".into(),
            disabled: false,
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
}

/// A key as a small keycap.
fn keycap(text: String, active: bool) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .px_2()
        .h(px(24.0))
        .rounded_md()
        .border_1()
        .border_b_2()
        .text_sm()
        .when(!active, |el| el.font_family(theme::mono()))
        .when(active, |el| el.border_color(theme::accent()).bg(theme::accent_bg()).text_color(theme::accent()))
        .when(!active, |el| el.border_color(theme::edge()).bg(theme::panel()).text_color(theme::fg()))
        .child(text)
}

impl Superior {
    /// Label of a command's first key for hints in menus ("⌘T"), or "".
    pub(super) fn key_hint(&self, id: &str) -> String {
        shortcuts::first_label(id, &self.state.settings.shortcuts)
    }

    fn start_recording(&mut self, id: &'static str, index: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.shortcut_recording = Some((id, index));
        self.shortcut_note = None;
        window.focus(&self.shortcut_focus, cx);
        apply_shortcuts(&self.state.settings.shortcuts, true, cx);
        cx.notify();
    }

    /// Stop recording a shortcut and bind the keys again.
    pub(super) fn stop_recording(&mut self, cx: &mut Context<Self>) {
        if self.shortcut_recording.take().is_some() {
            apply_shortcuts(&self.state.settings.shortcuts, false, cx);
            cx.notify();
        }
    }

    fn set_keys(&mut self, id: &str, keys: Vec<String>) {
        let overrides = &mut self.state.settings.shortcuts;
        if keys == shortcuts::default_keys(id) {
            overrides.remove(id);
        } else {
            overrides.insert(id.to_string(), keys);
        }
    }

    fn shortcut_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some((id, index)) = self.shortcut_recording else { return };
        cx.stop_propagation();
        let k = &event.keystroke;
        let plain = !(k.modifiers.platform || k.modifiers.control || k.modifiers.alt || k.modifiers.shift);
        let mut keys = shortcuts::keys(id, &self.state.settings.shortcuts);
        match k.key.as_str() {
            "escape" if plain => return self.stop_recording(cx),
            "backspace" | "delete" if plain => {
                if let Some(ix) = index.filter(|ix| *ix < keys.len()) {
                    keys.remove(ix);
                    self.set_keys(id, keys);
                    self.save();
                }
                return self.stop_recording(cx);
            }
            _ => {}
        }
        let Some(key) = shortcuts::from_keystroke(k) else {
            if !matches!(k.key.as_str(), "shift" | "control" | "alt" | "platform" | "function") {
                self.shortcut_note = Some(Err(format!(
                    "Add {} to the key.",
                    if cfg!(target_os = "macos") { "⌘, ⌃ or ⌥" } else { "Ctrl or Alt" }
                )));
                cx.notify();
            }
            return;
        };
        if let Some(other) = shortcuts::used_by(&key, id, &self.state.settings.shortcuts) {
            let rest: Vec<String> =
                shortcuts::keys(other.id, &self.state.settings.shortcuts).into_iter().filter(|k| !shortcuts::same(k, &key)).collect();
            self.set_keys(other.id, rest);
            self.shortcut_note = Some(Ok(format!("{} was removed from “{}”.", shortcuts::label(&key), other.label)));
        }
        let target = index.unwrap_or(keys.len()).min(keys.len());
        if target < keys.len() {
            keys.remove(target);
        }
        let target = keys[..target].iter().filter(|k| !shortcuts::same(k, &key)).count();
        keys.retain(|k| !shortcuts::same(k, &key));
        keys.insert(target, key);
        self.set_keys(id, keys);
        self.save();
        self.stop_recording(cx);
    }

    fn reset_shortcuts(&mut self, id: Option<&str>, cx: &mut Context<Self>) {
        match id {
            Some(id) => {
                self.state.settings.shortcuts.remove(id);
            }
            None => self.state.settings.shortcuts.clear(),
        }
        self.shortcut_note = None;
        self.save();
        self.shortcut_recording = None;
        apply_shortcuts(&self.state.settings.shortcuts, false, cx);
        cx.notify();
    }

    fn render_shortcut_row(&self, ix: usize, command: &'static shortcuts::Command, cx: &Context<Self>) -> AnyElement {
        let id = command.id;
        let overrides = &self.state.settings.shortcuts;
        let keys = shortcuts::keys(id, overrides);
        let recording = self.shortcut_recording.filter(|(r, _)| *r == id).map(|(_, index)| index);
        let changed = overrides.contains_key(id);
        let caps = keys.iter().enumerate().map(|(n, key)| {
            let active = recording == Some(Some(n));
            keycap(if active { "Press keys…".into() } else { shortcuts::label(key) }, active)
                .id(("shortcut-key", ix * 8 + n))
                .cursor_pointer()
                .hover(|s| s.border_color(theme::accent()))
                .on_click(cx.listener(move |this, _, window, cx| this.start_recording(id, Some(n), window, cx)))
        });
        let adding = recording == Some(None);
        let add = div()
            .id(("shortcut-add", ix))
            .flex()
            .items_center()
            .justify_center()
            .h(px(24.0))
            .min_w(px(24.0))
            .px_1p5()
            .rounded_md()
            .border_1()
            .border_dashed()
            .text_sm()
            .cursor_pointer()
            .when(adding, |el| el.border_color(theme::accent()).bg(theme::accent_bg()).text_color(theme::accent()))
            .when(!adding, |el| el.border_color(theme::edge()).text_color(theme::fg_muted()).hover(|s| s.text_color(theme::fg()).border_color(theme::fg_muted())))
            .child(if adding { "Press keys…" } else if keys.is_empty() { "Add shortcut" } else { "+" })
            .on_click(cx.listener(move |this, _, window, cx| this.start_recording(id, None, window, cx)));
        let reset = div()
            .id(("shortcut-reset", ix))
            .flex()
            .items_center()
            .justify_center()
            .size(px(24.0))
            .rounded_md()
            .text_color(theme::fg_muted())
            .when(changed, |el| {
                el.cursor_pointer()
                    .hover(|s| s.bg(theme::hover()).text_color(theme::fg()))
                    .tooltip(super::widgets::Tooltip::text({
                        let keys = shortcuts::default_keys(id).iter().map(|k| shortcuts::label(k)).collect::<Vec<_>>().join(", ");
                        if keys.is_empty() { "Reset to no shortcut".to_string() } else { format!("Reset to {keys}") }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| this.reset_shortcuts(Some(id), cx)))
                    .child("↺")
            });
        let label = div()
            .flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .child(div().child(command.label))
            .when(changed, |el| el.child(div().flex_none().size(px(6.0)).rounded_full().bg(theme::accent())));
        let keys = div().flex().items_center().gap_1().child(div().flex().flex_wrap().items_center().gap_1().children(caps).child(add)).child(reset);
        div()
            .w_full()
            .px_4()
            .py_2()
            .when(recording.is_some(), |el| el.bg(theme::hover()))
            .child(wrap_row(label, keys))
            .into_any_element()
    }

    fn shortcut_feedback(&self) -> Option<gpui::Div> {
        self.shortcut_note.as_ref().map(|note| {
            let (color, text) = match note {
                Ok(text) => (theme::fg_dim(), text.clone()),
                Err(text) => (theme::danger(), text.clone()),
            };
            div().px_1().text_sm().text_color(color).child(text)
        })
    }

    fn shortcut_recorder(&self, id: &'static str, cx: &Context<Self>) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .track_focus(&self.shortcut_focus)
            .on_key_down(cx.listener(Self::shortcut_key))
            .flex()
            .flex_col()
    }

    pub(super) fn render_terminal_key_settings(&self, cx: &Context<Self>) -> AnyElement {
        let rows = COMMANDS
            .iter()
            .enumerate()
            .filter(|(_, command)| TERMINAL_INPUT_COMMANDS.contains(&command.id))
            .map(|(ix, command)| self.render_shortcut_row(ix, command, cx))
            .collect();
        self.shortcut_recorder("terminal-key-settings", cx)
            .gap_2()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.stop_recording(cx)))
            .child(group(
                "Keyboard shortcuts",
                Some("Click a key to change it. Esc cancels the edit. Backspace removes the key."),
                rows,
            ))
            .children(self.shortcut_feedback())
            .into_any_element()
    }

    fn shortcut_query_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if k.key == "escape" {
            self.shortcut_query.text.clear();
        } else if !self.shortcut_query.key(k, cx) {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// The filter field above the list: matches command names, groups and keys.
    fn render_shortcut_search(&self, window: &Window, cx: &Context<Self>) -> AnyElement {
        let focused = self.shortcut_query_focus.is_focused(window);
        div()
            .id("shortcut-search")
            .flex_grow_1()
            .flex_basis(px(220.0))
            .max_w(px(360.0))
            .cursor_text()
            .track_focus(&self.shortcut_query_focus)
            .on_key_down(cx.listener(Self::shortcut_query_key))
            .on_click(cx.listener(|this, _, window, cx| {
                this.stop_recording(cx);
                window.focus(&this.shortcut_query_focus, cx);
                cx.notify();
            }))
            .child(
                div()
                    .relative()
                    .child(self.shortcut_query.render_field("Search commands or keys", focused).pl(px(30.0)))
                    .child(div().absolute().left(px(10.0)).top(px(8.0)).child(icon("search", 14.0, theme::fg_muted()))),
            )
            .into_any_element()
    }

    pub(super) fn render_shortcut_settings(&self, window: &Window, cx: &Context<Self>) -> Vec<AnyElement> {
        let changed = self.state.settings.shortcuts.len();
        let query = self.shortcut_query.text.trim().to_lowercase();
        let overrides = &self.state.settings.shortcuts;
        let matches = |c: &shortcuts::Command| {
            query.is_empty()
                || c.label.to_lowercase().contains(&query)
                || c.group.to_lowercase().contains(&query)
                || shortcuts::keys(c.id, overrides).iter().any(|k| shortcuts::label(k).to_lowercase().contains(&query))
        };
        let groups: Vec<AnyElement> = GROUPS
            .into_iter()
            .filter_map(|name| {
                let rows: Vec<AnyElement> = COMMANDS
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.group == name && matches(c))
                    .map(|(ix, c)| self.render_shortcut_row(ix, c, cx))
                    .collect();
                (!rows.is_empty()).then(|| group(name, None, rows))
            })
            .collect();
        let reset = outlined("reset-all-shortcuts", if changed == 0 { "All default".to_string() } else { format!("Reset {changed} changed") })
            .when(changed == 0, |el| el.opacity(0.5).cursor_default())
            .when(changed > 0, |el| el.on_click(cx.listener(|this, _, _, cx| this.reset_shortcuts(None, cx))));
        let toolbar = div().flex().flex_wrap().items_center().justify_between().gap_3().child(self.render_shortcut_search(window, cx)).child(reset);
        let hint = div()
            .px_1()
            .text_xs()
            .text_color(theme::fg_muted())
            .child("Click a key and press the new keys. Esc cancels, Backspace removes the key. A dot marks a changed command.");
        let empty = groups.is_empty().then(|| {
            card(vec![empty_state("search", "No matching commands", "Try another name or key, such as tab or ⌘T.", None)])
        });
        vec![self.shortcut_recorder("shortcut-settings", cx)
            .gap_6()
            .child(div().flex().flex_col().gap_2().child(toolbar).child(hint))
            .children(self.shortcut_feedback())
            .children(groups)
            .children(empty)
            .into_any_element()]
    }
}
