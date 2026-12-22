//! Text selection in the chat. Each text line registers its layout while the
//! chat renders. A drag selects across lines and messages, a double click
//! selects a word, a triple click the line, and Cmd+C copies the selection.

use super::chat_markdown::Inline;
use crate::theme;
use gpui::{
    canvas, prelude::*, px, App, ClipboardItem, Font, FontWeight, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Point, StyledText, TextLayout, TextRun, UnderlineStyle,
};
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

/// A place in the chat text: line number and byte in that line.
type Spot = (usize, usize);

#[derive(Default)]
pub struct Selection {
    lines: Vec<(String, TextLayout)>,
    /// All lines of this frame are laid out, so hit tests are safe.
    ready: bool,
    anchor: Option<Spot>,
    head: Option<Spot>,
    dragging: bool,
}

pub type SharedSelection = Rc<RefCell<Selection>>;

fn floor(s: &str, at: usize) -> usize {
    let mut at = at.min(s.len());
    while !s.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// The word (letters, digits, `_`) around byte `at`.
fn word_at(t: &str, at: usize) -> (usize, usize) {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let at = floor(t, at);
    let start = t[..at].char_indices().rev().take_while(|(_, c)| is_word(*c)).last().map_or(at, |(i, _)| i);
    let end = t[at..].char_indices().find(|(_, c)| !is_word(*c)).map_or(t.len(), |(i, _)| at + i);
    (start, end)
}

/// Split the runs at the selection and give the selected part a background.
fn select_runs(runs: Vec<TextRun>, sel: Range<usize>, color: Hsla) -> Vec<TextRun> {
    let mut out = Vec::new();
    let mut at = 0;
    for run in runs {
        let end = at + run.len;
        let cuts = [at, sel.start.clamp(at, end), sel.end.clamp(at, end), end];
        for w in cuts.windows(2).filter(|w| w[1] > w[0]) {
            let mut part = run.clone();
            part.len = w[1] - w[0];
            if w[0] >= sel.start && w[1] <= sel.end {
                part.background_color = Some(color);
            }
            out.push(part);
        }
        at = end;
    }
    out
}

impl Selection {
    /// Start a frame: the lines register again in their order.
    pub fn begin(&mut self) {
        self.lines.clear();
        self.ready = false;
    }

    /// The number the next registered line gets.
    pub fn next_line(&self) -> usize {
        self.lines.len()
    }

    fn span(&self) -> Option<(Spot, Spot)> {
        let (a, h) = (self.anchor?, self.head?);
        (a != h).then(|| (a.min(h), a.max(h)))
    }

    /// The selected bytes of line `line`.
    fn range_of(&self, line: usize, text: &str) -> Option<Range<usize>> {
        let (s, e) = self.span()?;
        if line < s.0 || line > e.0 {
            return None;
        }
        let from = if line == s.0 { floor(text, s.1) } else { 0 };
        let to = if line == e.0 { floor(text, e.1) } else { text.len() };
        (from < to).then_some(from..to)
    }

    /// The selected text, lines joined with new lines.
    pub fn text(&self) -> Option<String> {
        let (s, e) = self.span()?;
        let parts: Vec<&str> = (s.0..=e.0.min(self.lines.len().saturating_sub(1)))
            .filter_map(|i| self.lines.get(i).map(|(t, _)| self.range_of(i, t).map_or("", |r| &t[r])))
            .collect();
        let text = parts.join("\n");
        (!text.trim().is_empty()).then_some(text)
    }

    /// Register a line; returns its text element with the selection on it.
    pub fn line(&mut self, text: String, runs: Vec<TextRun>) -> (usize, StyledText) {
        let index = self.lines.len();
        let runs = match self.range_of(index, &text) {
            Some(range) => select_runs(runs, range, theme::accent().opacity(0.3)),
            None => runs,
        };
        let styled = StyledText::new(text.clone()).with_runs(runs);
        self.lines.push((text, styled.layout().clone()));
        (index, styled)
    }

    /// The line and byte under `p`: the nearest line when `p` is between lines.
    fn hit(&self, p: Point<Pixels>) -> Option<Spot> {
        if !self.ready || self.lines.is_empty() {
            return None;
        }
        let bounds: Vec<_> = self.lines.iter().map(|(_, layout)| layout.bounds()).collect();
        let distance = |b: &gpui::Bounds<Pixels>| {
            if p.x < b.left() {
                b.left() - p.x
            } else if p.x > b.right() {
                p.x - b.right()
            } else {
                px(0.0)
            }
        };
        let row = bounds
            .iter()
            .enumerate()
            .filter(|(_, b)| p.y >= b.top() && p.y < b.bottom())
            .min_by(|(_, a), (_, b)| distance(a).partial_cmp(&distance(b)).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(i, _)| i);
        let Some(line) = row else {
            return Some(match bounds.iter().rposition(|b| b.bottom() <= p.y) {
                Some(i) => (i, self.lines[i].0.len()),
                None => (0, 0),
            });
        };
        let b = bounds[line];
        let inside = gpui::point(p.x.clamp(b.left(), b.right()), p.y);
        let byte = self.lines[line].1.index_for_position(inside).unwrap_or_else(|closest| closest);
        Some((line, floor(&self.lines[line].0, byte)))
    }

    /// Mouse down: start a selection, or select a word or a line.
    pub fn mouse_down(&mut self, e: &MouseDownEvent) -> bool {
        let Some(spot) = self.hit(e.position) else { return false };
        let text = &self.lines[spot.0].0;
        match e.click_count {
            2 => {
                let (start, end) = word_at(text, spot.1);
                self.anchor = Some((spot.0, start));
                self.head = Some((spot.0, end));
            }
            n if n >= 3 => {
                self.anchor = Some((spot.0, 0));
                self.head = Some((spot.0, text.len()));
            }
            _ => {
                if !(e.modifiers.shift && self.anchor.is_some()) {
                    self.anchor = Some(spot);
                }
                self.head = Some(spot);
                self.dragging = true;
            }
        }
        true
    }

    fn drag(&mut self, p: Point<Pixels>) -> bool {
        match self.hit(p).filter(|_| self.dragging) {
            Some(spot) => {
                self.head = Some(spot);
                true
            }
            None => false,
        }
    }

    /// Copy the selection. Returns `false` when nothing is selected.
    pub fn copy(&self, cx: &mut App) -> bool {
        match self.text() {
            Some(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                true
            }
            None => false,
        }
    }
}

/// Put last in the chat: marks the lines as laid out and follows a drag
/// outside the chat until the mouse button goes up.
pub fn tracker(sel: SharedSelection) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |_, _, window, _| {
            sel.borrow_mut().ready = true;
            if !sel.borrow().dragging {
                return;
            }
            let moving = sel.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, _| {
                if !phase.bubble() {
                    return;
                }
                if e.pressed_button != Some(MouseButton::Left) {
                    moving.borrow_mut().dragging = false;
                } else if moving.borrow_mut().drag(e.position) {
                    window.refresh();
                }
            });
            let up = sel.clone();
            window.on_mouse_event(move |_: &MouseUpEvent, phase, window, _| {
                if phase.bubble() {
                    up.borrow_mut().dragging = false;
                    window.refresh();
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

pub struct Fonts {
    pub base: Font,
    pub mono: Font,
}

/// The look of a whole line before inline marks.
#[derive(Clone, Copy)]
pub struct Tone {
    pub color: Hsla,
    pub bold: bool,
    pub mono: bool,
}

impl Tone {
    pub fn plain() -> Self {
        Self { color: theme::fg(), bold: false, mono: false }
    }
}

/// Text runs for a line with bold, code and link ranges.
pub fn marked_runs(text: &str, marks: &[(Range<usize>, Inline)], links: &[Range<usize>], tone: Tone, fonts: &Fonts) -> Vec<TextRun> {
    let mut cuts: Vec<usize> = [0, text.len()]
        .into_iter()
        .chain(marks.iter().flat_map(|(r, _)| [r.start, r.end]))
        .chain(links.iter().flat_map(|r| [r.start, r.end]))
        .filter(|c| *c <= text.len() && text.is_char_boundary(*c))
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    cuts.windows(2)
        .map(|w| {
            let start = w[0];
            let bold = tone.bold || marks.iter().any(|(r, k)| *k == Inline::Bold && r.contains(&start));
            let code = marks.iter().any(|(r, k)| *k == Inline::Code && r.contains(&start));
            let link = links.iter().any(|r| r.contains(&start));
            let mut font = if code || tone.mono { fonts.mono.clone() } else { fonts.base.clone() };
            if bold {
                font.weight = FontWeight::SEMIBOLD;
            }
            TextRun {
                len: w[1] - w[0],
                font,
                color: if link { theme::accent() } else { tone.color },
                background_color: (code && !tone.mono).then(theme::hover),
                underline: link.then(|| UnderlineStyle { thickness: px(1.0), color: Some(theme::accent().opacity(0.45)), wavy: false }),
                strikethrough: None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(len: usize) -> TextRun {
        TextRun { len, font: gpui::font("x"), color: Hsla::default(), background_color: None, underline: None, strikethrough: None }
    }

    #[test]
    fn the_selection_splits_runs() {
        let runs = select_runs(vec![run(4), run(6)], 2..7, gpui::red());
        let parts: Vec<(usize, bool)> = runs.iter().map(|r| (r.len, r.background_color.is_some())).collect();
        assert_eq!(parts, vec![(2, false), (2, true), (3, true), (3, false)]);
    }

    #[test]
    fn selected_text_spans_lines() {
        let mut sel = Selection::default();
        for t in ["first line", "", "third line"] {
            sel.lines.push((t.to_string(), TextLayout::default()));
        }
        sel.anchor = Some((2, 5));
        sel.head = Some((0, 6));
        assert_eq!(sel.text().as_deref(), Some("line\n\nthird"));
        sel.head = sel.anchor;
        assert_eq!(sel.text(), None);
    }

    #[test]
    fn a_double_click_takes_the_word() {
        assert_eq!(word_at("run cargo_test now", 6), (4, 14));
        assert_eq!(word_at("žltý kôň", 2), (0, 6));
    }

    #[test]
    fn runs_cover_the_whole_line() {
        let fonts = Fonts { base: gpui::font("a"), mono: gpui::font("m") };
        let runs = marked_runs("ab `cd` ef", &[(3..7, Inline::Code)], std::slice::from_ref(&(8..10)), Tone::plain(), &fonts);
        assert_eq!(runs.iter().map(|r| r.len).sum::<usize>(), 10);
        assert_eq!(runs.len(), 4);
    }
}
