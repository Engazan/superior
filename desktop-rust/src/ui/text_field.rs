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

    /// The field; `focused` draws the accent border and a caret right after
    /// the text. Multi-line fields grow with their lines, top aligned.
    pub fn render_field(&self, placeholder: &str, focused: bool) -> Div {
        let caret = || div().flex_none().w(px(1.5)).h(px(16.0)).bg(theme::accent());
        let shown = self.shown();
        let mut lines: Vec<String> = if self.multiline { shown.split('\n').map(str::to_string).collect() } else { vec![shown] };
        let last = lines.pop().unwrap_or_default();
        let last_line = if self.text.is_empty() {
            div()
                .flex()
                .items_center()
                .min_w_0()
                .when(focused, |el| el.child(caret()))
                .child(div().truncate().text_color(theme::fg_muted()).child(placeholder.to_string()))
        } else {
            div()
                .flex()
                .items_center()
                .min_w_0()
                .child(div().min_w_0().when(!self.multiline, |el| el.truncate()).child(last))
                .when(focused, |el| el.child(caret()))
        };
        let frame = div()
            .flex()
            .px_2()
            .rounded_md()
            .bg(theme::bar())
            .border_1()
            .border_color(if focused { theme::accent() } else { theme::edge() });
        if self.multiline {
            frame
                .flex_col()
                .min_h(px(64.0))
                .py_1p5()
                .children(lines.into_iter().map(|l| div().min_h(px(20.0)).child(l)))
                .child(last_line.min_h(px(20.0)))
        } else {
            frame.items_center().h(px(30.0)).child(last_line.flex_1())
        }
    }

    /// Only the lines and the caret, without border (for custom frames).
    pub fn render_lines(&self, placeholder: &str, focused: bool) -> Div {
        let caret = || div().flex_none().w(px(1.5)).h(px(16.0)).bg(theme::accent());
        let mut lines: Vec<String> = self.shown().split('\n').map(str::to_string).collect();
        let last = lines.pop().unwrap_or_default();
        let last_line = div().flex().items_center().min_h(px(20.0));
        let last_line = if self.text.is_empty() {
            last_line.when(focused, |el| el.child(caret())).child(div().text_color(theme::fg_muted()).child(placeholder.to_string()))
        } else {
            last_line.child(last).when(focused, |el| el.child(caret()))
        };
        div().flex().flex_col().children(lines.into_iter().map(|l| div().min_h(px(20.0)).child(l))).child(last_line)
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
