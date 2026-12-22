//! A small text field: typing, a caret that moves (arrows, Option for words,
//! Cmd for the line, Up and Down between lines), a selection (Shift with the
//! moves, Cmd+A, mouse drag, double click for a word), Backspace and Delete,
//! Cmd+C, Cmd+X and Cmd+V. Click places the caret. No IME.

use crate::theme;
use gpui::{
    canvas, div, fill, point, prelude::*, px, size, App, Bounds, ClipboardItem, Div, HighlightStyle, Keystroke, MouseButton,
    MouseDownEvent, MouseMoveEvent, StyledText,
};
use std::cell::Cell;
use std::rc::Rc;

/// The caret and the selection. The rendered field shares them, so a click
/// or a drag moves the caret without the owner of the field.
#[derive(Default)]
pub struct Caret {
    /// Char index; `None` is the end of the text, so code that sets `text`
    /// puts the caret at the end.
    at: Cell<Option<usize>>,
    /// The other end of the selection (char index), if there is one.
    anchor: Cell<Option<usize>>,
    dragging: Cell<bool>,
}

#[derive(Default)]
pub struct TextField {
    pub text: String,
    /// Replacement for a typed space (branch names use "-").
    pub space: Option<char>,
    /// Enter inserts a new line.
    pub multiline: bool,
    /// Show dots instead of the text (tokens).
    pub secret: bool,
    /// Shared with the rendered field; public only for `..TextField::default()`.
    pub caret: Rc<Caret>,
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

/// Start and end (char indexes) of the line that holds `at`.
fn line_bounds(chars: &[char], at: usize) -> (usize, usize) {
    let start = chars[..at].iter().rposition(|c| *c == '\n').map_or(0, |i| i + 1);
    let end = chars[at..].iter().position(|c| *c == '\n').map_or(chars.len(), |i| at + i);
    (start, end)
}

/// The byte index of a char index in `s`.
fn byte_of(s: &str, at: usize) -> usize {
    s.char_indices().nth(at).map_or(s.len(), |(b, _)| b)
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

    fn len(&self) -> usize {
        self.text.chars().count()
    }

    /// The caret as a char index within the text.
    pub fn caret(&self) -> usize {
        let len = self.len();
        self.caret.at.get().map_or(len, |c| c.min(len))
    }

    fn set_caret(&self, at: usize) {
        self.caret.at.set((at < self.len()).then_some(at));
    }

    /// The selected chars (start, end), if any.
    pub fn selection(&self) -> Option<(usize, usize)> {
        let anchor = self.caret.anchor.get()?.min(self.len());
        let at = self.caret();
        (anchor != at).then(|| (anchor.min(at), anchor.max(at)))
    }

    fn selected_text(&self) -> Option<String> {
        let (from, to) = self.selection()?;
        Some(self.text.chars().skip(from).take(to - from).collect())
    }

    /// Remove the chars between two char indexes; the caret goes to the start.
    fn remove(&mut self, from: usize, to: usize) {
        if from < to {
            let (a, b) = (byte_of(&self.text, from), byte_of(&self.text, to));
            self.text.replace_range(a..b, "");
        }
        self.caret.anchor.set(None);
        self.set_caret(from);
    }

    /// Remove the selection. Returns `true` when there was one.
    fn remove_selection(&mut self) -> bool {
        match self.selection() {
            Some((from, to)) => {
                self.remove(from, to);
                true
            }
            None => {
                self.caret.anchor.set(None);
                false
            }
        }
    }

    fn insert(&mut self, s: &str) {
        self.remove_selection();
        let at = self.caret();
        self.text.insert_str(byte_of(&self.text, at), s);
        self.set_caret(at + s.chars().count());
    }

    /// The char index one line up or down from `at`, at the same column.
    fn vertical(chars: &[char], at: usize, down: bool) -> usize {
        let (start, end) = line_bounds(chars, at);
        let column = at - start;
        if down {
            if end == chars.len() {
                return end;
            }
            let (next_start, next_end) = line_bounds(chars, end + 1);
            next_start + column.min(next_end - next_start)
        } else {
            if start == 0 {
                return 0;
            }
            let (prev_start, prev_end) = line_bounds(chars, start - 1);
            prev_start + column.min(prev_end - prev_start)
        }
    }

    /// Move the caret to `to`; Shift extends the selection.
    fn move_to(&self, to: usize, extend: bool) {
        if extend {
            if self.caret.anchor.get().is_none() {
                self.caret.anchor.set(Some(self.caret()));
            }
        } else {
            self.caret.anchor.set(None);
        }
        self.set_caret(to);
    }

    /// Apply a keystroke. Returns `true` when the text, the caret or the
    /// selection changed, or the key was a copy.
    pub fn key(&mut self, k: &Keystroke, cx: &mut App) -> bool {
        self.edit(k, &mut |write: Option<String>| match write {
            Some(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                None
            }
            None => cx.read_from_clipboard().and_then(|c| c.text()),
        })
    }

    /// `clipboard(Some(text))` writes the clipboard; `clipboard(None)` reads it.
    fn edit(&mut self, k: &Keystroke, clipboard: &mut dyn FnMut(Option<String>) -> Option<String>) -> bool {
        let m = &k.modifiers;
        let chars: Vec<char> = self.text.chars().collect();
        let at = self.caret();
        let (line_start, line_end) = line_bounds(&chars, at);
        let plain = !m.platform && !m.alt;
        let to = match k.key.as_str() {
            "left" if plain && !m.shift && self.selection().is_some() => self.selection().map(|s| s.0),
            "right" if plain && !m.shift && self.selection().is_some() => self.selection().map(|s| s.1),
            "left" if m.platform => Some(line_start),
            "left" if m.alt => Some(word_before(&chars, at)),
            "left" => Some(at.saturating_sub(1)),
            "right" if m.platform => Some(line_end),
            "right" if m.alt => Some(word_after(&chars, at)),
            "right" => Some((at + 1).min(chars.len())),
            "up" | "down" if !self.multiline => return false,
            "up" if m.platform => Some(0),
            "down" if m.platform => Some(chars.len()),
            "up" | "down" => Some(Self::vertical(&chars, at, k.key == "down")),
            "home" => Some(line_start),
            "end" => Some(line_end),
            _ => None,
        };
        if let Some(to) = to {
            self.move_to(to, m.shift);
            return true;
        }
        match k.key.as_str() {
            "backspace" | "delete" if self.remove_selection() => return true,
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
        let command = m.platform || (m.control && !cfg!(target_os = "macos"));
        match k.key.as_str() {
            "a" if command => {
                self.caret.anchor.set(Some(0));
                self.set_caret(chars.len());
                return true;
            }
            "c" | "x" if command => {
                let Some(selected) = self.selected_text().filter(|_| !self.secret) else { return false };
                clipboard(Some(selected));
                if k.key == "x" {
                    self.remove_selection();
                }
                return true;
            }
            "v" if m.platform || m.control => {
                let pasted = clipboard(None).unwrap_or_default();
                if self.multiline {
                    self.insert(&pasted.replace("\r\n", "\n"));
                } else {
                    self.insert(pasted.lines().next().unwrap_or("").trim());
                }
                return true;
            }
            "a" | "e" if m.control && !m.platform => {
                self.move_to(if k.key == "a" { line_start } else { line_end }, m.shift);
                return true;
            }
            _ => {}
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

    fn shown(&self) -> String {
        if self.secret { "•".repeat(self.text.chars().count().min(40)) } else { self.text.clone() }
    }

    /// The text (or the placeholder) with the selection, the caret when
    /// `focused`, and mouse handling: click, drag, double click.
    fn body(&self, placeholder: &str, focused: bool) -> Div {
        let empty = self.text.is_empty();
        let shown = if empty { placeholder.to_string() } else { self.shown() };
        let shown_len = if empty { 0 } else { shown.chars().count() };
        let caret_byte = if empty { 0 } else { byte_of(&shown, self.caret().min(shown_len)) };
        let mut highlights = Vec::new();
        if empty {
            highlights.push((0..shown.len(), HighlightStyle { color: Some(theme::fg_muted()), ..HighlightStyle::default() }));
        } else if let Some((from, to)) = self.selection() {
            let range = byte_of(&shown, from.min(shown_len))..byte_of(&shown, to.min(shown_len));
            let tint = if focused { theme::accent().opacity(0.3) } else { theme::fg_muted().opacity(0.25) };
            highlights.push((range, HighlightStyle { background_color: Some(tint), ..HighlightStyle::default() }));
        }
        let text = StyledText::new(shown.clone()).with_highlights(highlights);
        let layout = text.layout().clone();
        let caret = focused.then(|| {
            let layout = layout.clone();
            canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    if let Some(at) = layout.position_for_index(caret_byte) {
                        let height = layout.line_height();
                        let bounds = Bounds::new(point(at.x, at.y + height * 0.1), size(px(1.5), height * 0.8));
                        window.paint_quad(fill(bounds, theme::accent()));
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full()
        });
        // The char index under the mouse.
        let index_at = {
            let (layout, shown) = (layout.clone(), shown.clone());
            move |position| {
                let byte = layout.index_for_position(position).unwrap_or_else(|closest| closest);
                shown.get(..byte.min(shown.len())).map_or(shown_len, |s| s.chars().count()).min(shown_len)
            }
        };
        let (down_caret, move_caret) = (self.caret.clone(), self.caret.clone());
        let (down_index, move_index) = (index_at.clone(), index_at);
        let full: Vec<char> = self.text.chars().collect();
        div()
            .relative()
            .w_full()
            .min_w_0()
            .min_h(px(20.0))
            .when(!self.multiline, |el| el.whitespace_nowrap().overflow_hidden())
            .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, window, _| {
                let at = down_index(e.position);
                let set = |c: Option<usize>| down_caret.at.set(c.filter(|c| *c < full.len()));
                match e.click_count {
                    2 if !full.is_empty() => {
                        let start = word_before(&full, (at + 1).min(full.len()));
                        down_caret.anchor.set(Some(start));
                        set(Some(word_after(&full, start)));
                    }
                    n if n >= 3 => {
                        down_caret.anchor.set(Some(0));
                        set(None);
                    }
                    _ => {
                        if !e.modifiers.shift {
                            down_caret.anchor.set(Some(at));
                        } else if down_caret.anchor.get().is_none() {
                            down_caret.anchor.set(Some(down_caret.at.get().unwrap_or(full.len())));
                        }
                        set(Some(at));
                        down_caret.dragging.set(true);
                    }
                }
                window.refresh();
            })
            .on_mouse_move(move |e: &MouseMoveEvent, window, _| {
                if !move_caret.dragging.get() {
                    return;
                }
                if e.pressed_button != Some(MouseButton::Left) {
                    move_caret.dragging.set(false);
                    return;
                }
                let at = move_index(e.position);
                move_caret.at.set(Some(at).filter(|a| *a < shown_len));
                window.refresh();
            })
            .child(text)
            .children(caret)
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
        let body = self.body(placeholder, focused);
        if self.multiline {
            frame.flex_col().min_h(px(64.0)).py_1p5().child(body)
        } else {
            frame.items_center().h(px(30.0)).child(div().flex().items_center().flex_1().min_w_0().child(body))
        }
    }

    /// Only the lines and the caret, without border (for custom frames).
    pub fn render_lines(&self, placeholder: &str, focused: bool) -> Div {
        div().flex().flex_col().w_full().child(self.body(placeholder, focused))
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
            .child(div().flex().items_center().flex_1().min_w_0().child(self.body(placeholder, true)))
    }
}

#[cfg(test)]
#[path = "text_field_tests.rs"]
mod tests;
