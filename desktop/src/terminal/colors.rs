//! Map terminal colors (named, indexed, true color) to RGB.

use crate::theme::{ansi, term_bg, term_cursor, term_fg};
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};

fn hex(value: u32) -> Rgb {
    Rgb { r: (value >> 16) as u8, g: (value >> 8) as u8, b: value as u8 }
}

fn dim(c: Rgb) -> Rgb {
    Rgb { r: (c.r as f32 * 0.66) as u8, g: (c.g as f32 * 0.66) as u8, b: (c.b as f32 * 0.66) as u8 }
}

/// The xterm 256-color palette with our ANSI theme for 0–15.
pub fn palette(index: usize) -> Rgb {
    match index {
        0..=15 => hex(ansi(index)),
        16..=231 => {
            let i = index - 16;
            let level = |v: usize| if v == 0 { 0 } else { (v * 40 + 55) as u8 };
            Rgb { r: level(i / 36), g: level((i / 6) % 6), b: level(i % 6) }
        }
        232..=255 => {
            let v = (8 + (index - 232) * 10) as u8;
            Rgb { r: v, g: v, b: v }
        }
        _ => hex(term_fg()),
    }
}

/// Resolve a color slot (0–255, or a `NamedColor` index) honoring OSC overrides.
pub fn resolve_index(index: usize, colors: &Colors) -> Rgb {
    if let Some(rgb) = colors[index] {
        return rgb;
    }
    if index < 256 {
        return palette(index);
    }
    let foreground = NamedColor::Foreground as usize;
    let dim_black = NamedColor::DimBlack as usize;
    match index {
        i if i == foreground => hex(term_fg()),
        i if i == NamedColor::Background as usize => hex(term_bg()),
        i if i == NamedColor::Cursor as usize => hex(term_cursor()),
        i if i == NamedColor::BrightForeground as usize => hex(term_fg()),
        i if i == NamedColor::DimForeground as usize => dim(hex(term_fg())),
        i if (dim_black..dim_black + 8).contains(&i) => dim(palette(i - dim_black)),
        _ => hex(term_fg()),
    }
}

pub fn resolve(color: Color, colors: &Colors, bold: bool) -> Rgb {
    match color {
        Color::Spec(rgb) => rgb,
        Color::Indexed(i) => resolve_index(i as usize, colors),
        // Bold text in a base color uses the bright variant, like xterm.
        Color::Named(named) if bold && (named as usize) < 8 => resolve_index(named as usize + 8, colors),
        Color::Named(named) => resolve_index(named as usize, colors),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cube_and_grays() {
        assert_eq!(palette(16), Rgb { r: 0, g: 0, b: 0 });
        assert_eq!(palette(231), Rgb { r: 255, g: 255, b: 255 });
        assert_eq!(palette(232), Rgb { r: 8, g: 8, b: 8 });
    }

    #[test]
    fn overrides_win() {
        let mut colors = Colors::default();
        colors[NamedColor::Foreground] = Some(Rgb { r: 1, g: 2, b: 3 });
        assert_eq!(resolve(Color::Named(NamedColor::Foreground), &colors, false), Rgb { r: 1, g: 2, b: 3 });
    }
}
