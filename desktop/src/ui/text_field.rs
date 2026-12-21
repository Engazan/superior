//! A small text field: typing, a caret that moves (arrows, Option for words,
//! Cmd for the line), Backspace and Delete at the caret, Cmd/Ctrl+V. No IME.

use crate::theme;
use gpui::{div, prelude::*, px, Div, Keystroke};

#[derive(Default)]
pub struct TextField {
    pub text: String,
    /// The caret as a char index; `None` is the end of the text, so code
    /// that sets `text` puts the caret at the end.
    pub cursor: Option<usize>,
    /// Replacement for a typed space (branch names use "-").
    pub space: Option<char>,
    /// Enter inserts a new line.
    pub multiline: bool,
    /// Show dots instead of the text (tokens).
    pub secret: bool,
}

/// The char index of the start of the word before `at`.
fn word_before(chars: &[char], at: usize) -> usize {
    let mut i = at;
    while i > 0 && !chars[i - 1].is_alphanumeric() {
        i -= 1;
    }
    while i > 0 && chars[i - 1].is_alphanumeric() {
        i -= 1;
    }
    i
}

/// The char index of the end of the word after `at`.
fn word_after(chars: &[char], at: usize) -> usize {
    let mut i = at;
    while i < chars.len() && !chars[i].is_alphanumeric() {
        i += 1;
    }
    while i < chars.len() && chars[i].is_alphanumeric() {
        i += 1;
    }
    i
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

    /// The caret as a char index within the text.
    pub fn caret(&self) -> usize {
        let len = self.text.chars().count();
        self.cursor.map_or(len, |c| c.min(len))
    }

    fn set_caret(&mut self, at: usize) {
        let len = self.text.chars().count();
        self.cursor = (at < len).then_some(at);
    }

    fn byte(&self, at: usize) -> usize {
        self.text.char_indices().nth(at).map_or(self.text.len(), |(b, _)| b)
    }

    fn insert(&mut self, s: &str) {
        let at = self.caret();
        let byte = self.byte(at);
        self.text.insert_str(byte, s);
        self.set_caret(at + s.chars().count());
    }

    /// Remove the chars between two char indexes; the caret goes to the start.
    fn remove(&mut self, from: usize, to: usize) -> bool {
        if from >= to {
            return false;
        }
        let (a, b) = (self.byte(from), self.byte(to));
        self.text.replace_range(a..b, "");
        self.set_caret(from);
        true
    }

    /// Start and end (char indexes) of the line that holds the caret.
    fn line_bounds(&self, chars: &[char], at: usize) -> (usize, usize) {
        let start = chars[..at].iter().rposition(|c| *c == '\n').map_or(0, |i| i + 1);
        let end = chars[at..].iter().position(|c| *c == '\n').map_or(chars.len(), |i| at + i);
        (start, end)
    }

    fn shown(&self) -> String {
        if self.secret { "•".repeat(self.text.chars().count().min(40)) } else { self.text.clone() }
    }

    /// Apply a keystroke. Returns `true` when the text or the caret changed.
    pub fn key(&mut self, k: &Keystroke, clipboard: impl FnOnce() -> Option<String>) -> bool {
        let m = &k.modifiers;
        let chars: Vec<char> = self.text.chars().collect();
        let at = self.caret();
        let (line_start, line_end) = self.line_bounds(&chars, at);
        match k.key.as_str() {
            "left" => {
                let to = if m.platform { line_start } else if m.alt { word_before(&chars, at) } else { at.saturating_sub(1) };
                self.set_caret(to);
                return true;
            }
            "right" => {
                let to = if m.platform { line_end } else if m.alt { word_after(&chars, at) } else { (at + 1).min(chars.len()) };
                self.set_caret(to);
                return true;
            }
            "home" => {
                self.set_caret(line_start);
                return true;
            }
            "end" => {
                self.set_caret(line_end);
                return true;
            }
            "backspace" => {
                let from = if m.platform { line_start } else if m.alt { word_before(&chars, at) } else { at.saturating_sub(1) };
                self.remove(from, at);
                return true;
            }
            "delete" => {
                let to = if m.platform { line_end } else if m.alt { word_after(&chars, at) } else { (at + 1).min(chars.len()) };
                self.remove(at, to);
                return true;
            }
            _ => {}
        }
        if (m.platform || m.control) && k.key == "v" {
            let pasted = clipboard().unwrap_or_default();
            if self.multiline {
                self.insert(&pasted.replace("\r\n", "\n"));
            } else {
                self.insert(pasted.lines().next().unwrap_or("").trim());
            }
            return true;
        }
        if m.control && !m.platform && (k.key == "a" || k.key == "e") {
            self.set_caret(if k.key == "a" { line_start } else { line_end });
            return true;
        }
        if m.platform || m.control {
            return false;
        }
        if self.multiline && k.key == "enter" {
            self.insert("\n");
            return true;
        }
        match k.key_char.as_deref() {
            Some(" ") => {
                let space = self.space.unwrap_or(' ').to_string();
                self.insert(&space);
            }
            Some(ch) if !ch.chars().any(char::is_control) => self.insert(ch),
            _ => return false,
        }
        true
    }

    /// The shown text as lines, each split at the caret when it holds it.
    fn lines_with_caret(&self) -> Vec<(String, Option<String>)> {
        let shown = self.shown();
        let caret = if self.secret { shown.chars().count() } else { self.caret() };
        let mut out = Vec::new();
        let mut index = 0;
        for line in shown.split('\n') {
            let len = line.chars().count();
            if caret >= index && caret <= index + len && out.iter().all(|(_, c): &(String, Option<String>)| c.is_none()) {
                let split = line.char_indices().nth(caret - index).map_or(line.len(), |(b, _)| b);
                out.push((line[..split].to_string(), Some(line[split..].to_string())));
            } else {
                out.push((line.to_string(), None));
            }
            index += len + 1;
        }
        out
    }

    /// One line: the text, with the caret where it is when `focused`.
    fn line(before: String, after: Option<String>, focused: bool, single: bool) -> Div {
        let caret = div().flex_none().w(px(1.5)).h(px(16.0)).bg(theme::accent());
        let row = div().flex().items_center().min_w_0().min_h(px(20.0)).overflow_hidden();
        match after {
            Some(after) if focused => row
                .child(div().flex_none().when(single, |el| el.max_w_full()).child(before))
                .child(caret)
                .child(div().min_w_0().when(single, |el| el.truncate()).child(after)),
            Some(after) => row.child(div().min_w_0().when(single, |el| el.truncate()).child(before + &after)),
            None => row.child(div().min_w_0().when(single, |el| el.truncate()).child(before)),
        }
    }

    fn body(&self, placeholder: &str, focused: bool) -> Vec<Div> {
        if self.text.is_empty() {
            let caret = div().flex_none().w(px(1.5)).h(px(16.0)).bg(theme::accent());
            return vec![div()
                .flex()
                .items_center()
                .min_w_0()
                .min_h(px(20.0))
                .when(focused, |el| el.child(caret))
                .child(div().truncate().text_color(theme::fg_muted()).child(placeholder.to_string()))];
        }
        let single = !self.multiline;
        self.lines_with_caret().into_iter().map(|(before, after)| Self::line(before, after, focused, single)).collect()
    }

    /// The field; `focused` draws the accent border and the caret.
    /// Multi-line fields grow with their lines, top aligned.
    pub fn render_field(&self, placeholder: &str, focused: bool) -> Div {
        // The field fills its container; a narrow container gives a narrow field.
        let frame = div()
            .flex()
            .w_full()
            .px_2()
            .rounded_md()
            .bg(theme::bar())
            .border_1()
            .border_color(if focused { theme::accent() } else { theme::edge() });
        let lines = self.body(placeholder, focused);
        if self.multiline {
            frame.flex_col().min_h(px(64.0)).py_1p5().children(lines)
        } else {
            frame.items_center().h(px(30.0)).child(div().flex_1().min_w_0().children(lines))
        }
    }

    /// Only the lines and the caret, without border (for custom frames).
    pub fn render_lines(&self, placeholder: &str, focused: bool) -> Div {
        div().flex().flex_col().children(self.body(placeholder, focused))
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
            .child(div().flex_1().min_w_0().children(self.body(placeholder, true)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(s: &str) -> Keystroke {
        let mut k = Keystroke::parse(s).unwrap();
        if k.key.chars().count() == 1 && !k.modifiers.platform && !k.modifiers.control && !k.modifiers.alt {
            k.key_char = Some(k.key.clone());
        }
        if k.key == "space" {
            k.key_char = Some(" ".into());
        }
        k
    }

    fn keys(f: &mut TextField, list: &[&str]) {
        for key in list {
            f.key(&typed(key), || None);
        }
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

    #[test]
    fn edits_at_the_caret() {
        let mut f = TextField { text: "helo world".into(), ..TextField::default() };
        keys(&mut f, &["alt-left", "alt-left", "right", "right", "right", "l"]);
        assert_eq!(f.text, "hello world");
        keys(&mut f, &["cmd-right", "backspace"]);
        assert_eq!(f.text, "hello worl");
        keys(&mut f, &["home", "delete", "j"]);
        assert_eq!((f.text.as_str(), f.caret()), ("jello worl", 1));
        keys(&mut f, &["alt-right", "alt-backspace"]);
        assert_eq!(f.text, " worl");
        keys(&mut f, &["end", "cmd-backspace"]);
        assert_eq!((f.text.as_str(), f.cursor), ("", None));
    }

    #[test]
    fn the_caret_counts_chars_and_follows_new_text() {
        let mut f = TextField { text: "žltý".into(), ..TextField::default() };
        keys(&mut f, &["left", "left", "x"]);
        assert_eq!(f.text, "žlxtý");
        f.text = "ab".into();
        f.cursor = None;
        keys(&mut f, &["c"]);
        assert_eq!(f.text, "abc");
        f.text.clear();
        assert_eq!(f.caret(), 0);
    }

    #[test]
    fn multiline_lines_keep_their_own_start_and_end() {
        let mut f = TextField { text: "one\ntwo".into(), ..TextField::multiline() };
        keys(&mut f, &["cmd-left", "x"]);
        assert_eq!(f.text, "one\nxtwo");
        assert_eq!(
            f.lines_with_caret(),
            vec![("one".into(), None), ("x".into(), Some("two".into()))]
        );
    }
}
