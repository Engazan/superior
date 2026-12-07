//! The visible screen as ANSI text (colors and attributes), so a phone
//! can redraw it. Used by the relay, which has no raw PTY stream.

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::Term;
use alacritty_terminal::vte::ansi::{Color, NamedColor};
use std::fmt::Write;

fn color(c: Color, fg: bool) -> String {
    let base = if fg { 30 } else { 40 };
    match c {
        Color::Spec(rgb) => format!("{};2;{};{};{}", base + 8, rgb.r, rgb.g, rgb.b),
        Color::Indexed(i) => format!("{};5;{}", base + 8, i),
        Color::Named(n) => {
            let i = n as usize;
            match i {
                0..=7 => format!("{}", base + i),
                8..=15 => format!("{}", base + 60 + i - 8),
                _ if matches!(n, NamedColor::Foreground | NamedColor::Background | NamedColor::BrightForeground | NamedColor::DimForeground) => {
                    format!("{}", base + 9)
                }
                // Dim colors: their normal counterparts.
                _ => {
                    let dim = i.saturating_sub(NamedColor::DimBlack as usize);
                    if dim < 8 { format!("{}", base + dim) } else { format!("{}", base + 9) }
                }
            }
        }
    }
}

#[derive(PartialEq, Clone)]
struct Style {
    fg: String,
    bg: String,
    flags: Flags,
}

fn sgr(style: &Style) -> String {
    let mut codes = vec!["0".to_string()];
    for (flag, code) in [
        (Flags::BOLD, "1"),
        (Flags::DIM, "2"),
        (Flags::ITALIC, "3"),
        (Flags::UNDERLINE, "4"),
        (Flags::INVERSE, "7"),
        (Flags::STRIKEOUT, "9"),
    ] {
        if style.flags.contains(flag) {
            codes.push(code.into());
        }
    }
    codes.push(style.fg.clone());
    codes.push(style.bg.clone());
    format!("\x1b[{}m", codes.join(";"))
}

pub fn render<T>(term: &Term<T>) -> String {
    let grid = term.grid();
    let (rows, cols) = (grid.screen_lines(), grid.columns());
    let mut out = String::from("\x1b[0m\x1b[H\x1b[2J");
    for row in 0..rows {
        let line = &grid[Line(row as i32)];
        // Trailing blank default cells are left out.
        let mut end = cols;
        while end > 0 {
            let cell = &line[Column(end - 1)];
            let blank = (cell.c == ' ' || cell.c == '\0') && cell.bg == Color::Named(NamedColor::Background) && !cell.flags.contains(Flags::INVERSE);
            if !blank {
                break;
            }
            end -= 1;
        }
        let mut current: Option<Style> = None;
        for col in 0..end {
            let cell = &line[Column(col)];
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                continue;
            }
            let style = Style {
                fg: color(cell.fg, true),
                bg: color(cell.bg, false),
                flags: cell.flags & (Flags::BOLD | Flags::DIM | Flags::ITALIC | Flags::UNDERLINE | Flags::INVERSE | Flags::STRIKEOUT),
            };
            if current.as_ref() != Some(&style) {
                out.push_str(&sgr(&style));
                current = Some(style);
            }
            let ch = if cell.flags.contains(Flags::HIDDEN) || cell.c == '\0' { ' ' } else { cell.c };
            out.push(ch);
            if let Some(extra) = cell.zerowidth() {
                out.extend(extra.iter());
            }
        }
        out.push_str("\x1b[0m");
        if row + 1 < rows {
            out.push_str("\r\n");
        }
    }
    let cursor = term.grid().cursor.point;
    let _ = write!(out, "\x1b[{};{}H", cursor.line.0 + 1, cursor.column.0 + 1);
    out
}

/// The last `lines` lines as plain text. Soft wraps are joined, so one
/// logical line stays one line. `history` adds the scrollback.
pub fn plain_text<T>(term: &Term<T>, lines: usize, history: bool) -> String {
    use alacritty_terminal::term::cell::Flags as F;
    let grid = term.grid();
    let cols = grid.columns();
    let top = if history { -(grid.history_size() as i32) } else { 0 };
    let bottom = grid.screen_lines() as i32;
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    for row in top..bottom {
        let line = &grid[Line(row)];
        for col in 0..cols {
            let cell = &line[Column(col)];
            if cell.flags.intersects(F::WIDE_CHAR_SPACER | F::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            current.push(if cell.c == '\0' || cell.flags.contains(F::HIDDEN) { ' ' } else { cell.c });
            if let Some(extra) = cell.zerowidth() {
                current.extend(extra.iter());
            }
        }
        if !line[Column(cols - 1)].flags.contains(F::WRAPLINE) {
            out.push(std::mem::take(&mut current).trim_end().to_string());
        }
    }
    if !current.is_empty() {
        out.push(current.trim_end().to_string());
    }
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    let start = out.len().saturating_sub(lines);
    out[start..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::plain_text;
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::term::{test::TermSize, Config, Term};
    use alacritty_terminal::vte::ansi::Processor;

    fn term(output: &str) -> Term<VoidListener> {
        let config = Config { scrolling_history: 100, ..Config::default() };
        let mut term = Term::new(config, &TermSize::new(10, 3), VoidListener);
        Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new().advance(&mut term, output.as_bytes());
        term
    }

    #[test]
    fn plain_text_joins_soft_wraps_and_keeps_history() {
        let t = term("one\r\ntwo\r\nabcdefghijklm\r\nlast");
        assert_eq!(plain_text(&t, 10, true), "one\ntwo\nabcdefghijklm\nlast");
        assert_eq!(plain_text(&t, 2, true), "abcdefghijklm\nlast");
        // The screen has 3 rows: the wrapped line (2 rows) and "last".
        assert_eq!(plain_text(&t, 10, false), "abcdefghijklm\nlast");
    }
}
