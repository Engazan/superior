//! Box-drawing and block characters drawn as shapes, so lines meet across
//! cells without the gaps that font glyphs leave. Used when the "Seamless
//! lines" setting is on. Idea from herdr-app's sprites (Apache-2.0).

use gpui::{fill, point, px, quad, size, BorderStyle, Bounds, Corners, Edges, Hsla, PaintQuad, Pixels};

/// Arms of a box-drawing character: left, right, up, down. 0 none, 1 light, 2 heavy.
type Arms = [u8; 4];

/// U+2500–U+257F; `None` for dashed, double and diagonal lines (the font draws them).
fn arms(c: char) -> Option<Arms> {
    const L: u8 = 1;
    const H: u8 = 2;
    let a = match c {
        '─' => [L, L, 0, 0],
        '━' => [H, H, 0, 0],
        '│' => [0, 0, L, L],
        '┃' => [0, 0, H, H],
        '┌' | '╭' => [0, L, 0, L],
        '┍' => [0, H, 0, L],
        '┎' => [0, L, 0, H],
        '┏' => [0, H, 0, H],
        '┐' | '╮' => [L, 0, 0, L],
        '┑' => [H, 0, 0, L],
        '┒' => [L, 0, 0, H],
        '┓' => [H, 0, 0, H],
        '└' | '╰' => [0, L, L, 0],
        '┕' => [0, H, L, 0],
        '┖' => [0, L, H, 0],
        '┗' => [0, H, H, 0],
        '┘' | '╯' => [L, 0, L, 0],
        '┙' => [H, 0, L, 0],
        '┚' => [L, 0, H, 0],
        '┛' => [H, 0, H, 0],
        '├' => [0, L, L, L],
        '┝' => [0, H, L, L],
        '┞' => [0, L, H, L],
        '┟' => [0, L, L, H],
        '┠' => [0, L, H, H],
        '┡' => [0, H, H, L],
        '┢' => [0, H, L, H],
        '┣' => [0, H, H, H],
        '┤' => [L, 0, L, L],
        '┥' => [H, 0, L, L],
        '┦' => [L, 0, H, L],
        '┧' => [L, 0, L, H],
        '┨' => [L, 0, H, H],
        '┩' => [H, 0, H, L],
        '┪' => [H, 0, L, H],
        '┫' => [H, 0, H, H],
        '┬' => [L, L, 0, L],
        '┭' => [H, L, 0, L],
        '┮' => [L, H, 0, L],
        '┯' => [H, H, 0, L],
        '┰' => [L, L, 0, H],
        '┱' => [H, L, 0, H],
        '┲' => [L, H, 0, H],
        '┳' => [H, H, 0, H],
        '┴' => [L, L, L, 0],
        '┵' => [H, L, L, 0],
        '┶' => [L, H, L, 0],
        '┷' => [H, H, L, 0],
        '┸' => [L, L, H, 0],
        '┹' => [H, L, H, 0],
        '┺' => [L, H, H, 0],
        '┻' => [H, H, H, 0],
        '┼' => [L, L, L, L],
        '┽' => [H, L, L, L],
        '┾' => [L, H, L, L],
        '┿' => [H, H, L, L],
        '╀' => [L, L, H, L],
        '╁' => [L, L, L, H],
        '╂' => [L, L, H, H],
        '╃' => [H, L, H, L],
        '╄' => [L, H, H, L],
        '╅' => [H, L, L, H],
        '╆' => [L, H, L, H],
        '╇' => [H, H, H, L],
        '╈' => [H, H, L, H],
        '╉' => [H, L, H, H],
        '╊' => [L, H, H, H],
        '╋' => [H, H, H, H],
        '╴' => [L, 0, 0, 0],
        '╵' => [0, 0, L, 0],
        '╶' => [0, L, 0, 0],
        '╷' => [0, 0, 0, L],
        '╸' => [H, 0, 0, 0],
        '╹' => [0, 0, H, 0],
        '╺' => [0, H, 0, 0],
        '╻' => [0, 0, 0, H],
        '╼' => [L, H, 0, 0],
        '╽' => [0, 0, L, H],
        '╾' => [H, L, 0, 0],
        '╿' => [0, 0, H, L],
        _ => return None,
    };
    Some(a)
}

/// Parts of a block character U+2580–U+259F in eighths of the cell:
/// (x0, y0, x1, y1), and the opacity for shades.
fn block(c: char) -> Option<(Vec<[u8; 4]>, f32)> {
    let quadrant = |ul: bool, ur: bool, ll: bool, lr: bool| {
        let mut parts = Vec::new();
        if ul {
            parts.push([0, 0, 4, 4]);
        }
        if ur {
            parts.push([4, 0, 8, 4]);
        }
        if ll {
            parts.push([0, 4, 4, 8]);
        }
        if lr {
            parts.push([4, 4, 8, 8]);
        }
        parts
    };
    let code = c as u32;
    let parts = match code {
        0x2580 => vec![[0, 0, 8, 4]],
        0x2581..=0x2588 => vec![[0, (8 - (code - 0x2580)) as u8, 8, 8]],
        0x2589..=0x258F => vec![[0, 0, (8 - (code - 0x2588)) as u8, 8]],
        0x2590 => vec![[4, 0, 8, 8]],
        0x2591 => return Some((vec![[0, 0, 8, 8]], 0.25)),
        0x2592 => return Some((vec![[0, 0, 8, 8]], 0.5)),
        0x2593 => return Some((vec![[0, 0, 8, 8]], 0.75)),
        0x2594 => vec![[0, 0, 8, 1]],
        0x2595 => vec![[7, 0, 8, 8]],
        0x2596 => quadrant(false, false, true, false),
        0x2597 => quadrant(false, false, false, true),
        0x2598 => quadrant(true, false, false, false),
        0x2599 => quadrant(true, false, true, true),
        0x259A => quadrant(true, false, false, true),
        0x259B => quadrant(true, true, true, false),
        0x259C => quadrant(true, true, false, true),
        0x259D => quadrant(false, true, false, false),
        0x259E => quadrant(false, true, true, false),
        0x259F => quadrant(false, true, true, true),
        _ => return None,
    };
    Some((parts, 1.0))
}

/// `true` when `c` is drawn as shapes.
pub fn handles(c: char) -> bool {
    arms(c).is_some() || block(c).is_some()
}

/// The quads that draw `c` in the cell `cell` with `color`.
pub fn paint(c: char, cell: Bounds<Pixels>, color: Hsla) -> Vec<PaintQuad> {
    let (x, y) = (f32::from(cell.origin.x), f32::from(cell.origin.y));
    let (w, h) = (f32::from(cell.size.width), f32::from(cell.size.height));
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32, color: Hsla| {
        fill(Bounds::new(point(px(x0), px(y0)), size(px((x1 - x0).max(0.0)), px((y1 - y0).max(0.0)))), color)
    };
    if let Some((parts, alpha)) = block(c) {
        let color = Hsla { a: color.a * alpha, ..color };
        return parts
            .into_iter()
            .map(|[x0, y0, x1, y1]| {
                let e = |v: u8, size: f32| v as f32 * size / 8.0;
                rect(x + e(x0, w), y + e(y0, h), x + e(x1, w), y + e(y1, h), color)
            })
            .collect();
    }
    let Some([left, right, up, down]) = arms(c) else { return Vec::new() };
    let light = (w / 8.0).round().max(1.0);
    let thick = |weight: u8| if weight == 2 { light * 2.0 } else { light };
    // The center line of the cell, on whole pixels.
    let (cx, cy) = ((x + w / 2.0).floor(), (y + h / 2.0).floor());
    // Rounded corners: one quarter circle with a border on two sides.
    let round = match c {
        '╭' => Some((false, true, false, true)),
        '╮' => Some((true, false, false, true)),
        '╰' => Some((false, true, true, false)),
        '╯' => Some((true, false, true, false)),
        _ => None,
    };
    if let Some((l, r, u, d)) = round {
        // A quad from the center to the two open cell edges, with a border on
        // the sides that face the center and the corner between them rounded.
        let t = light;
        let (x0, x1) = if r { (cx - t / 2.0, x + w) } else { (x, cx + t / 2.0) };
        let (y0, y1) = if d { (cy - t / 2.0, y + h) } else { (y, cy + t / 2.0) };
        let radius = px(((x1 - x0).min(y1 - y0)).max(t));
        let zero = px(0.0);
        let corners = Corners {
            top_left: if r && d { radius } else { zero },
            top_right: if l && d { radius } else { zero },
            bottom_left: if r && u { radius } else { zero },
            bottom_right: if l && u { radius } else { zero },
        };
        let border = Edges {
            top: if d { px(t) } else { zero },
            bottom: if u { px(t) } else { zero },
            left: if r { px(t) } else { zero },
            right: if l { px(t) } else { zero },
        };
        let bounds = Bounds::new(point(px(x0), px(y0)), size(px(x1 - x0), px(y1 - y0)));
        return vec![quad(bounds, corners, gpui::transparent_black(), border, color, BorderStyle::Solid)];
    }
    let mut quads = Vec::new();
    let half = |weight: u8| thick(weight) / 2.0;
    let across = left.max(right).max(1);
    let along = up.max(down).max(1);
    if left > 0 {
        let t = half(left);
        quads.push(rect(x, cy - t, cx + half(along), cy + t, color));
    }
    if right > 0 {
        let t = half(right);
        quads.push(rect(cx - half(along), cy - t, x + w, cy + t, color));
    }
    if up > 0 {
        let t = half(up);
        quads.push(rect(cx - t, y, cx + t, cy + half(across), color));
    }
    if down > 0 {
        let t = half(down);
        quads.push(rect(cx - t, cy - half(across), cx + t, y + h, color));
    }
    quads
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_characters_are_drawn() {
        for c in ['─', '│', '┼', '╭', '╯', '━', '┣', '█', '▀', '▌', '░', '▟'] {
            assert!(handles(c), "{c}");
        }
        for c in ['═', '╬', '┄', '╱', 'a', '❯'] {
            assert!(!handles(c), "{c}");
        }
    }

    #[test]
    fn a_line_fills_the_cell_edge_to_edge() {
        let cell = Bounds::new(point(px(10.0), px(20.0)), size(px(8.0), px(16.0)));
        let color = gpui::black();
        let horizontal = paint('─', cell, color);
        let left = horizontal.iter().map(|q| q.bounds.origin.x).fold(px(f32::MAX), |a, b| a.min(b));
        let right = horizontal.iter().map(|q| q.bounds.origin.x + q.bounds.size.width).fold(px(0.0), |a, b| a.max(b));
        assert_eq!((left, right), (px(10.0), px(18.0)));
        let full = paint('█', cell, color);
        assert_eq!(full[0].bounds, cell);
        let lower = paint('▄', cell, color);
        assert_eq!(lower[0].bounds.origin.y, px(28.0));
    }
}
