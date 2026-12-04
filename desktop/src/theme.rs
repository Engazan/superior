//! Light and dark themes, taken from the Electron app's `--c-*` CSS variables
//! and `terminalAppearance.ts`. The active mode is a process-wide flag that
//! the root view sets from the Appearance setting (or the system).

use gpui::{rgb, Hsla, Rgba};
use std::sync::atomic::{AtomicBool, Ordering};

static DARK: AtomicBool = AtomicBool::new(true);

pub fn set_dark(dark: bool) {
    DARK.store(dark, Ordering::Relaxed);
}

pub fn is_dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

pub fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// One color for the dark theme and one for the light theme.
pub fn pick(dark: u32, light: u32) -> Hsla {
    c(if is_dark() { dark } else { light })
}

pub fn bar() -> Hsla { pick(0x0f131a, 0xf1f3f7) }
pub fn panel() -> Hsla { pick(0x171c25, 0xffffff) }
pub fn edge() -> Hsla { pick(0x2d3542, 0xe1e5ec) }
pub fn hover() -> Hsla { pick(0x232b37, 0xe8ecf3) }
pub fn fg() -> Hsla { pick(0xf3f6fb, 0x171b22) }
pub fn fg_dim() -> Hsla { pick(0xaab4c2, 0x3f4756) }
pub fn fg_muted() -> Hsla { pick(0x758195, 0x5f6878) }
pub fn accent() -> Hsla { pick(0xf08a72, 0x3550c8) }
pub fn accent_bg() -> Hsla { pick(0x3a2524, 0xe6ecff) }
pub fn status() -> Hsla { pick(0x69c39a, 0x1e7f52) }
pub fn warn() -> Hsla { pick(0xe7bd69, 0x8a5a0b) }
pub fn danger() -> Hsla { pick(0xff8b87, 0xb93a3a) }
pub fn danger_bg() -> Hsla { pick(0x3d2025, 0xfbe4e4) }
pub fn backdrop() -> Hsla { gpui::hsla(0.0, 0.0, 0.0, if is_dark() { 0.45 } else { 0.25 }) }

pub fn diff_added() -> Hsla { pick(0x16301f, 0xe6ffec) }
pub fn diff_added_gutter() -> Hsla { pick(0x1d4029, 0xccffd8) }
pub fn diff_removed() -> Hsla { pick(0x3a1d22, 0xffebe9) }
pub fn diff_removed_gutter() -> Hsla { pick(0x4d232a, 0xffd7d5) }
pub fn diff_hunk() -> Hsla { pick(0x1a2333, 0xeef4ff) }
pub fn mono() -> &'static str {
    if cfg!(target_os = "macos") { "Menlo" } else if cfg!(windows) { "Consolas" } else { "DejaVu Sans Mono" }
}

/// Terminal colors as 0xRRGGBB.
pub fn term_bg() -> u32 { if is_dark() { 0x12171f } else { 0xffffff } }
pub fn term_fg() -> u32 { if is_dark() { 0xe6ebf2 } else { 0x171b22 } }
pub fn term_cursor() -> u32 { if is_dark() { 0xf08a72 } else { 0x3550c8 } }
pub fn term_selection() -> u32 { if is_dark() { 0x344052 } else { 0xd7e0ff } }

const ANSI_DARK: [u32; 16] = [
    0x6b7687, 0xff7f88, 0x7bd39b, 0xe8bf73, 0x83adff, 0xd1a2f4, 0x6bcbd3, 0xcbd3df,
    0x8c97a8, 0xff9aa1, 0x98e0b0, 0xf2d18f, 0xa2c1ff, 0xdfb9f8, 0x8bdce1, 0xf4f7fb,
];
const ANSI_LIGHT: [u32; 16] = [
    0x5c5f77, 0xd20f39, 0x40a02b, 0xdf8e1d, 0x1e66f5, 0xea76cb, 0x179299, 0xacb0be,
    0x6c6f85, 0xd20f39, 0x40a02b, 0xdf8e1d, 0x1e66f5, 0xea76cb, 0x179299, 0xbcc0cc,
];

/// ANSI color 0–15.
pub fn ansi(index: usize) -> u32 {
    if is_dark() { ANSI_DARK[index] } else { ANSI_LIGHT[index] }
}

pub fn usage_color(used: f64) -> Hsla {
    if used >= 95.0 {
        danger()
    } else if used >= 80.0 {
        warn()
    } else {
        status()
    }
}

pub fn rgba(r: u8, g: u8, b: u8) -> Hsla {
    Rgba { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }.into()
}
