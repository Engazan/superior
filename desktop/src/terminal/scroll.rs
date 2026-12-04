use alacritty_terminal::term::TermMode;
use gpui::{Modifiers, Pixels, ScrollDelta, TouchPhase};

#[derive(Default)]
pub(super) struct ScrollAccumulator {
    pending_pixels: f32,
}

impl ScrollAccumulator {
    pub(super) fn lines(
        &mut self,
        delta: ScrollDelta,
        phase: TouchPhase,
        line_height: Pixels,
    ) -> i32 {
        if matches!(phase, TouchPhase::Started) {
            self.pending_pixels = 0.0;
        }
        let line_height = f32::from(line_height).max(1.0);
        self.pending_pixels += match delta {
            ScrollDelta::Lines(point) => point.y * line_height,
            ScrollDelta::Pixels(point) => f32::from(point.y),
        };
        let whole_lines = (self.pending_pixels / line_height).trunc();
        self.pending_pixels -= whole_lines * line_height;
        whole_lines as i32
    }
}

pub(super) fn arrow(mode: TermMode, up: bool) -> &'static [u8] {
    match (mode.contains(TermMode::APP_CURSOR), up) {
        (true, true) => b"\x1bOA",
        (true, false) => b"\x1bOB",
        (false, true) => b"\x1b[A",
        (false, false) => b"\x1b[B",
    }
}

pub(super) fn mouse_report(
    mode: TermMode,
    modifiers: Modifiers,
    up: bool,
    col: usize,
    row: usize,
) -> Option<Vec<u8>> {
    let button =
        64 + u8::from(!up) + 8 * u8::from(modifiers.alt) + 16 * u8::from(modifiers.control);
    if mode.contains(TermMode::SGR_MOUSE) {
        return Some(format!("\x1b[<{button};{col};{row}M").into_bytes());
    }

    let utf8 = mode.contains(TermMode::UTF8_MOUSE);
    let max_coord = if utf8 { 2015 } else { 223 };
    if col > max_coord || row > max_coord {
        return None;
    }
    let mut report = vec![b'\x1b', b'[', b'M', button + 32];
    for coord in [col, row] {
        let code = coord + 32;
        if utf8 {
            let mut buffer = [0; 4];
            let encoded = char::from_u32(code as u32)?.encode_utf8(&mut buffer);
            report.extend_from_slice(encoded.as_bytes());
        } else {
            report.push(code as u8);
        }
    }
    Some(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px};

    #[test]
    fn small_trackpad_deltas_accumulate_until_a_full_line() {
        let mut scroll = ScrollAccumulator::default();
        let delta = ScrollDelta::Pixels(point(px(0.), px(2.)));
        assert_eq!(scroll.lines(delta, TouchPhase::Started, px(16.)), 0);
        for _ in 0..6 {
            assert_eq!(scroll.lines(delta, TouchPhase::Moved, px(16.)), 0);
        }
        assert_eq!(scroll.lines(delta, TouchPhase::Moved, px(16.)), 1);
        assert_eq!(scroll.lines(delta, TouchPhase::Moved, px(16.)), 0);
    }

    #[test]
    fn scroll_reports_match_the_requested_mouse_mode() {
        let modifiers = Modifiers {
            control: true,
            ..Modifiers::default()
        };
        assert_eq!(
            mouse_report(TermMode::SGR_MOUSE, modifiers, false, 3, 5).as_deref(),
            Some(&b"\x1b[<81;3;5M"[..])
        );
        assert_eq!(
            mouse_report(TermMode::empty(), Modifiers::default(), true, 3, 5).as_deref(),
            Some(&b"\x1b[M`#%"[..])
        );
        assert_eq!(
            mouse_report(TermMode::UTF8_MOUSE, Modifiers::default(), true, 100, 5).as_deref(),
            Some(&b"\x1b[M`\xc2\x84%"[..])
        );
    }
}
