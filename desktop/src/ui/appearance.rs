//! Terminal style from the settings, font size changes and the theme.

use super::Superior;
use crate::state::Appearance;
use crate::terminal::TerminalStyle;
use crate::theme;
use gpui::{Context, Window, WindowAppearance};

impl Superior {
    pub(super) fn style(&self) -> TerminalStyle {
        let s = &self.state.settings;
        TerminalStyle {
            font_family: s.font_family.clone().into(),
            font_size: s.font_size,
            option_as_meta: s.option_as_meta,
            line_height: s.line_height,
            cursor: match s.cursor {
                crate::state::CursorChoice::Block => alacritty_terminal::vte::ansi::CursorShape::Block,
                crate::state::CursorChoice::Bar => alacritty_terminal::vte::ansi::CursorShape::Beam,
                crate::state::CursorChoice::Underline => alacritty_terminal::vte::ansi::CursorShape::Underline,
            },
            scrollback: s.scrollback,
            copy_on_select: s.copy_on_select,
            padding: s.terminal_padding,
            seamless_lines: s.seamless_lines,
        }
    }

    /// Push changed font/keyboard settings to every open terminal.
    pub fn apply_settings(&mut self, cx: &mut Context<Self>) {
        let style = self.style();
        for panes in self.panes.values() {
            for s in &panes.sessions {
                s.term.update(cx, |t, cx| {
                    t.set_style(style.clone());
                    cx.notify();
                });
            }
        }
        self.save();
        cx.notify();
    }

    pub fn change_font_size(&mut self, delta: f32, cx: &mut Context<Self>) {
        let size = &mut self.state.settings.font_size;
        *size = (*size + delta).clamp(8.0, 32.0);
        self.apply_settings(cx);
    }

    /// Light or dark, from the setting or the system appearance.
    pub fn apply_appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let appearance = self.state.settings.appearance;
        let gradient = appearance == Appearance::Gradient;
        let dark = match appearance {
            Appearance::Dark => true,
            Appearance::Light | Appearance::Gradient => false,
            Appearance::System => matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark),
        };
        let editor_theme = if dark { gpui_component::ThemeMode::Dark } else { gpui_component::ThemeMode::Light };
        if cx.global::<gpui_component::Theme>().mode != editor_theme {
            gpui_component::Theme::change(editor_theme, None, cx);
        }
        if theme::is_dark() != dark || theme::is_gradient() != gradient {
            if gradient {
                theme::set_gradient();
            } else {
                theme::set_dark(dark);
            }
            for panes in self.panes.values() {
                for session in &panes.sessions {
                    session.term.read(cx).set_dark(dark);
                }
            }
        }
        window.refresh();
    }

    pub fn set_appearance(&mut self, appearance: Appearance, window: &mut Window, cx: &mut Context<Self>) {
        self.state.settings.appearance = appearance;
        self.save();
        self.apply_appearance(window, cx);
        cx.notify();
    }

}
