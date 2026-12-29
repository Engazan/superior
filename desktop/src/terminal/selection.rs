//! A mouse selection that survives output.
//!
//! Agents such as Claude Code redraw their live lines many times a second,
//! and ConPTY on Windows repaints whole screens. The terminal drops a
//! selection when a redraw erases one of its lines. `Kept` remembers the
//! selection in coordinates that do not change when output scrolls, so a
//! drag goes on and Copy still gets the selected text.

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::Term;

/// A grid point as a line count from the top of the scrollback.
#[derive(Clone, Copy, Debug, PartialEq)]
struct End {
    line: i32,
    column: usize,
    side: Side,
}

impl End {
    fn new<T>(term: &Term<T>, point: Point, side: Side) -> Self {
        End { line: point.line.0 + term.grid().history_size() as i32, column: point.column.0, side }
    }

    /// The grid point now, or `None` when the line left the scrollback.
    fn point<T>(self, term: &Term<T>) -> Option<Point> {
        let grid = term.grid();
        let line = self.line - grid.history_size() as i32;
        let top = -(grid.history_size() as i32);
        let bottom = grid.screen_lines() as i32 - 1;
        (top..=bottom)
            .contains(&line)
            .then(|| Point::new(Line(line), Column(self.column.min(grid.columns().saturating_sub(1)))))
    }
}

pub(super) struct Kept {
    kind: SelectionType,
    anchor: End,
    head: End,
    /// The selected text when the mouse button went up.
    pub text: Option<String>,
}

impl Kept {
    pub fn new<T>(term: &Term<T>, kind: SelectionType, point: Point, side: Side) -> Self {
        let anchor = End::new(term, point, side);
        Kept { kind, anchor, head: anchor, text: None }
    }

    /// Move the free end of the selection.
    pub fn extend<T>(&mut self, term: &Term<T>, point: Point, side: Side) {
        self.head = End::new(term, point, side);
    }

    /// The selection on the grid now.
    pub fn selection<T>(&self, term: &Term<T>) -> Option<Selection> {
        let anchor = self.anchor.point(term)?;
        let mut selection = Selection::new(self.kind, anchor, self.anchor.side);
        if let Some(head) = self.head.point(term) {
            selection.update(head, self.head.side);
        }
        Some(selection)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::term::test::TermSize;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::vte::ansi::Processor;

    fn term() -> Term<VoidListener> {
        Term::new(Config::default(), &TermSize::new(20, 4), VoidListener)
    }

    fn feed(term: &mut Term<VoidListener>, bytes: &[u8]) {
        Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new().advance(term, bytes);
    }

    #[test]
    fn a_redraw_that_drops_the_selection_keeps_its_text() {
        let mut t = term();
        feed(&mut t, b"hello world\r\nworking");
        let mut kept = Kept::new(&t, SelectionType::Simple, Point::new(Line(0), Column(0)), Side::Left);
        kept.extend(&t, Point::new(Line(0), Column(4)), Side::Right);
        t.selection = kept.selection(&t);
        assert_eq!(t.selection_to_string().as_deref(), Some("hello"));
        // The agent erases the screen and draws it again.
        feed(&mut t, b"\x1b[2J\x1b[Hhello world\r\nworking.");
        assert!(t.selection.is_none());
        t.selection = kept.selection(&t);
        assert_eq!(t.selection_to_string().as_deref(), Some("hello"));
    }

    #[test]
    fn the_selection_follows_scrolled_output() {
        let mut t = term();
        feed(&mut t, b"one\r\ntwo\r\nthree\r\nfour");
        let mut kept = Kept::new(&t, SelectionType::Simple, Point::new(Line(1), Column(0)), Side::Left);
        kept.extend(&t, Point::new(Line(1), Column(2)), Side::Right);
        feed(&mut t, b"\r\nfive\r\nsix");
        t.selection = kept.selection(&t);
        assert_eq!(t.selection_to_string().as_deref(), Some("two"));
    }
}
