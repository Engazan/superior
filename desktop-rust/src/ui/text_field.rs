//! A minimal one-line text field: typing, Backspace, Cmd/Ctrl+V. No IME or caret moves.

use crate::theme;
use gpui::{div, prelude::*, px, Div, Keystroke};

#[derive(Default)]
pub struct TextField {
    pub text: String,
    /// Replacement for a typed space (branch names use "-").
    pub space: Option<char>,
    /// Enter inserts a new line.
    pub multiline: bool,
    /// Show dots instead of the text (tokens).
    pub secret: bool,
}

impl TextField {
    pub fn with_space(space: char) -> Self {
        Self { space: Some(space), ..Self::default() }
    }

    pub fn multiline() -> Self {
        Self { multiline: true, ..Self::default() }
    }

    pub fn secret() -> Self {
        Self { secret: true, ..Self::default() }
    }

    fn shown(&self) -> String {
        if self.secret { "•".repeat(self.text.chars().count().min(40)) } else { self.text.clone() }
    }

    /// Apply a keystroke. Returns `true` when the text changed.
    pub fn key(&mut self, k: &Keystroke, clipboard: impl FnOnce() -> Option<String>) -> bool {
        let m = &k.modifiers;
        if k.key == "backspace" {
            if m.alt || m.platform {
                self.text.clear();
            } else {
                self.text.pop();
            }
            return true;
        }
        if (m.platform || m.control) && k.key == "v" {
            let pasted = clipboard().unwrap_or_default();
            if self.multiline {
                self.text.push_str(&pasted.replace("\r\n", "\n"));
            } else {
                self.text.push_str(pasted.lines().next().unwrap_or("").trim());
            }
            return true;
        }
        if m.platform || m.control {
            return false;
        }
        if self.multiline && k.key == "enter" {
            self.text.push('\n');
            return true;
        }
        match k.key_char.as_deref() {
            Some(" ") => self.text.push(self.space.unwrap_or(' ')),
            Some(ch) if !ch.chars().any(char::is_control) => self.text.push_str(ch),
            _ => return false,
        }
        true
    }

    /// The field; `focused` draws the accent border and caret.
    pub fn render_field(&self, placeholder: &str, focused: bool) -> Div {
        let caret = div().flex_none().w(px(1.5)).h(px(16.0)).bg(theme::accent());
        let text = if self.text.is_empty() {
            div().text_color(theme::fg_muted()).child(placeholder.to_string())
        } else {
            div().truncate().child(self.shown())
        };
        div()
            .flex()
            .when(!self.multiline, |el| el.items_center().h(px(30.0)))
            .when(self.multiline, |el| el.items_end().min_h(px(64.0)).py_1p5())
            .px_2()
            .rounded_md()
            .bg(theme::bar())
            .border_1()
            .border_color(if focused { theme::accent() } else { theme::edge() })
            .child(div().flex_1().min_w_0().child(text))
            .when(focused, |el| el.child(caret))
    }

    pub fn render(&self, placeholder: &str) -> Div {
        div()
            .flex()
            .items_center()
            .h(px(32.0))
            .px_2()
            .rounded_md()
            .bg(theme::bar())
            .border_1()
            .border_color(theme::accent())
            .child(if self.text.is_empty() {
                div().text_color(theme::fg_muted()).child(placeholder.to_string())
            } else {
                div().child(self.text.clone())
            })
            .child(div().w(px(1.5)).h(px(16.0)).bg(theme::accent()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(s: &str) -> Keystroke {
        let mut k = Keystroke::parse(s).unwrap();
        if k.key.chars().count() == 1 && !k.modifiers.platform {
            k.key_char = Some(k.key.clone());
        }
        if k.key == "space" {
            k.key_char = Some(" ".into());
        }
        k
    }

    #[test]
    fn edits_text() {
        let mut f = TextField::with_space('-');
        for key in ["a", "space", "b"] {
            assert!(f.key(&typed(key), || None));
        }
        assert_eq!(f.text, "a-b");
        f.key(&typed("backspace"), || None);
        assert_eq!(f.text, "a-");
        f.key(&typed("cmd-v"), || Some("x\ny".into()));
        assert_eq!(f.text, "a-x");
        assert!(!f.key(&typed("cmd-k"), || None));
    }
}
