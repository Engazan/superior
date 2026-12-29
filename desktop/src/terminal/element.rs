//! Paint the terminal grid: backgrounds, one shaped text line per row, cursor.

use super::colors::resolve;
use super::{Layout, Terminal};
use crate::theme;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::{CursorShape, Rgb};
use gpui::{
    canvas, div, fill, font, point, prelude::*, px, size, App, Bounds, Context, FontStyle, FontWeight,
    ExternalPaths, Hsla, MouseButton, Pixels, ShapedLine, SharedString, StrikethroughStyle, TextRun, UnderlineStyle,
    Window,
};

gpui::actions!(terminal, [Copy, Paste, InterruptProcess, Clear]);

#[derive(Clone, Debug)]
pub struct TerminalStyle {
    pub font_family: SharedString,
    pub font_size: f32,
    pub option_as_meta: bool,
    /// Multiple of the font size.
    pub line_height: f32,
    pub cursor: CursorShape,
    pub scrollback: usize,
    pub copy_on_select: bool,
    pub padding: f32,
    /// Box-drawing and block characters as shapes (`sprites`).
    pub seamless_lines: bool,
}

fn hsla(c: Rgb) -> Hsla {
    theme::rgba(c.r, c.g, c.b)
}

struct Frame {
    line_height: Pixels,
    cell_width: Pixels,
    rows: Vec<(usize, ShapedLine)>,
    /// Ascent minus descent of the terminal font alone (see `row_shift`).
    font_extent: Pixels,
    backgrounds: Vec<Bounds<Pixels>>,
    background_colors: Vec<Hsla>,
    /// Box and block characters drawn as shapes (`sprites`).
    sprites: Vec<gpui::PaintQuad>,
    cursor: Option<(Bounds<Pixels>, CursorShape)>,
}

#[derive(Clone, PartialEq)]
struct RunStyle {
    color: Hsla,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
}

fn prepaint(this: &gpui::Entity<Terminal>, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) -> Frame {
    let (term, style) = {
        let t = this.read(cx);
        (t.term.clone(), t.style.clone())
    };
    let font_size = px(style.font_size);
    let base = font(style.font_family.clone());
    let font_id = window.text_system().resolve_font(&base);
    let cell_width = window
        .text_system()
        .advance(font_id, font_size, 'm')
        .map(|s| s.width)
        .unwrap_or(px(style.font_size * 0.6));
    let line_height = px((style.font_size * style.line_height.clamp(1.0, 2.0)).round());
    let cols = ((f32::from(bounds.size.width) / f32::from(cell_width)).floor() as usize).max(2);
    let rows = ((f32::from(bounds.size.height) / f32::from(line_height)).floor() as usize).max(1);
    this.update(cx, |t, _| t.resize(Layout { origin: bounds.origin, cell_width, line_height, cols, rows }));

    let term = term.lock();
    let content = term.renderable_content();
    let offset = content.display_offset as i32;
    let screen = term.grid().screen_lines();
    let default_bg = hsla(super::colors::resolve_index(
        alacritty_terminal::vte::ansi::NamedColor::Background as usize,
        content.colors,
    ));
    let selection = content.selection;
    let selection_bg = theme::c(theme::term_selection());

    let mut texts: Vec<(String, Vec<(usize, RunStyle)>)> = (0..screen).map(|_| (String::new(), Vec::new())).collect();
    let mut backgrounds = Vec::new();
    let mut background_colors = Vec::new();
    let mut sprites = Vec::new();
    for indexed in content.display_iter {
        let row = indexed.point.line.0 + offset;
        if row < 0 || row as usize >= screen {
            continue;
        }
        let row = row as usize;
        let cell = indexed.cell;
        let flags = cell.flags;
        let mut fg = hsla(resolve(cell.fg, content.colors, flags.contains(Flags::BOLD)));
        let mut bg = hsla(resolve(cell.bg, content.colors, false));
        if flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        if flags.contains(Flags::DIM) {
            fg.a *= 0.66;
        }
        if selection.is_some_and(|s| s.contains(indexed.point)) {
            bg = selection_bg;
        }
        if bg != default_bg {
            let x = bounds.origin.x + cell_width * indexed.point.column.0 as f32;
            let y = bounds.origin.y + line_height * row as f32;
            let width = if flags.contains(Flags::WIDE_CHAR) { cell_width * 2.0 } else { cell_width };
            backgrounds.push(Bounds::new(point(x, y), size(width, line_height)));
            background_colors.push(bg);
        }
        // A wide glyph overflows into its spacer cell, which stays blank.
        let ch = if flags.intersects(Flags::HIDDEN | Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            || cell.c == '\0'
        {
            ' '
        } else {
            cell.c
        };
        let ch = if style.seamless_lines && super::sprites::handles(ch) {
            let x = bounds.origin.x + cell_width * indexed.point.column.0 as f32;
            let y = bounds.origin.y + line_height * row as f32;
            sprites.extend(super::sprites::paint(ch, Bounds::new(point(x, y), size(cell_width, line_height)), fg));
            ' '
        } else {
            ch
        };
        let run = RunStyle {
            color: fg,
            bold: flags.contains(Flags::BOLD),
            italic: flags.contains(Flags::ITALIC),
            underline: flags.intersects(Flags::ALL_UNDERLINES),
            strike: flags.contains(Flags::STRIKEOUT),
        };
        let (text, runs) = &mut texts[row];
        text.push(ch);
        match runs.last_mut() {
            Some((len, last)) if *last == run => *len += ch.len_utf8(),
            _ => runs.push((ch.len_utf8(), run)),
        }
    }

    // A plain line in the terminal font: the reference for every row's baseline.
    let reference = TextRun {
        len: 1,
        font: base.clone(),
        color: theme::fg(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let reference = window.text_system().shape_line("M".into(), font_size, &[reference], Some(cell_width));
    let font_extent = reference.ascent - reference.descent;

    let mut shaped = Vec::new();
    for (row, (text, runs)) in texts.into_iter().enumerate() {
        if text.trim_end().is_empty() {
            continue;
        }
        let runs: Vec<TextRun> = runs
            .into_iter()
            .map(|(len, s)| TextRun {
                len,
                font: gpui::Font {
                    weight: if s.bold { FontWeight::BOLD } else { FontWeight::NORMAL },
                    style: if s.italic { FontStyle::Italic } else { FontStyle::Normal },
                    ..base.clone()
                },
                color: s.color,
                background_color: None,
                underline: s.underline.then_some(UnderlineStyle { thickness: px(1.0), color: Some(s.color), wavy: false }),
                strikethrough: s.strike.then_some(StrikethroughStyle { thickness: px(1.0), color: Some(s.color) }),
            })
            .collect();
        let line = window.text_system().shape_line(text.into(), font_size, &runs, Some(cell_width));
        shaped.push((row, line));
    }

    let cursor_row = content.cursor.point.line.0 + offset;
    let cursor = (content.cursor.shape != CursorShape::Hidden && cursor_row >= 0 && (cursor_row as usize) < screen)
        .then(|| {
            let origin = point(
                bounds.origin.x + cell_width * content.cursor.point.column.0 as f32,
                bounds.origin.y + line_height * cursor_row as f32,
            );
            (Bounds::new(origin, size(cell_width, line_height)), content.cursor.shape)
        });

    Frame { line_height, cell_width, rows: shaped, font_extent, backgrounds, background_colors, sprites, cursor }
}

/// The vertical offset that puts a row's baseline where a plain row has it.
///
/// A shaped line centers its text by the tallest font in it. On Windows
/// DirectWrite measures fallback fonts too, so a spinner glyph (✻, ✽) or a
/// bold run moved its row by a pixel each time it appeared or went away.
fn row_shift(font_extent: Pixels, line: &ShapedLine) -> Pixels {
    (font_extent - (line.ascent - line.descent)) / 2.0
}

fn paint(bounds: Bounds<Pixels>, frame: Frame, focused: bool, window: &mut Window, cx: &mut App) {
    for (rect, color) in frame.backgrounds.iter().zip(frame.background_colors.iter()) {
        window.paint_quad(fill(*rect, *color));
    }
    for sprite in frame.sprites {
        window.paint_quad(sprite);
    }
    for (row, line) in &frame.rows {
        let y = bounds.origin.y + frame.line_height * *row as f32 + row_shift(frame.font_extent, line);
        let origin = point(bounds.origin.x, y);
        let _ = line.paint(origin, frame.line_height, gpui::TextAlign::Left, None, window, cx);
    }
    if let Some((rect, shape)) = frame.cursor {
        let mut color = theme::c(theme::term_cursor());
        let thin = px(2.0);
        let outline = |window: &mut Window, color: Hsla| {
            window.paint_quad(gpui::outline(rect, color, gpui::BorderStyle::Solid));
        };
        match shape {
            _ if !focused => outline(window, color),
            CursorShape::Beam => window.paint_quad(fill(Bounds::new(rect.origin, size(thin, rect.size.height)), color)),
            CursorShape::Underline => window.paint_quad(fill(
                Bounds::new(point(rect.origin.x, rect.bottom() - thin), size(frame.cell_width, thin)),
                color,
            )),
            CursorShape::HollowBlock => outline(window, color),
            _ => {
                color.a = 0.55;
                window.paint_quad(fill(rect, color));
            }
        }
    }
}

impl Render for Terminal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let focused = self.focus.is_focused(window);
        div()
            .id("terminal")
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::c(theme::term_bg()))
            .track_focus(&self.focus)
            .key_context("Terminal")
            .on_key_down(cx.listener(Self::on_key_down))
            .on_scroll(cx.listener(Self::on_scroll))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_action(cx.listener(|this, _: &Paste, _, cx| this.paste(cx)))
            .on_action(cx.listener(|this, _: &Copy, window, cx| this.copy(window, cx)))
            .on_action(cx.listener(|this, _: &InterruptProcess, _, cx| {
                // Send Ctrl+C through the PTY, even when the terminal has a selection.
                this.send_key(vec![0x03], cx);
            }))
            .on_action(cx.listener(|this, _: &Clear, _, cx| this.clear(cx)))
            // Files dropped from Finder: their paths, like other terminals do.
            .drag_over::<ExternalPaths>(|s, _, _, _| s.border_2().border_color(theme::accent()))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.paste_paths(paths.paths());
                window.focus(&this.focus, cx);
                cx.notify();
            }))
            .child(
                div().flex_1().min_h_0().pl(px(self.style.padding)).pt(px((self.style.padding / 2.0).max(2.0))).child(
                    canvas(
                        move |bounds, window, cx| prepaint(&entity, bounds, window, cx),
                        move |bounds, frame, window, cx| paint(bounds, frame, focused, window, cx),
                    )
                    .size_full(),
                ),
            )
            .when_some(self.exited, |el, code| {
                el.child(
                    div()
                        .px_3()
                        .py_1()
                        .text_xs()
                        .text_color(theme::fg_muted())
                        .border_t_1()
                        .border_color(theme::edge())
                        .child(format!("Process exited with code {code}. Close this tab or open a new one.")),
                )
            })
    }
}
