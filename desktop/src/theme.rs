//! Light, dark and gradient themes, taken from the Electron app's `--c-*` CSS
//! variables and `terminalAppearance.ts`. The active mode is a process-wide
//! flag that the root view sets from the Appearance setting (or the system).
//! The gradient theme is a light theme with soft lavender-to-sky gradients on
//! the bars, in the style of macOS.

use gpui::{linear_color_stop, linear_gradient, rgb, Background, Hsla, Rgba};
use std::sync::atomic::{AtomicU8, Ordering};

const LIGHT: u8 = 0;
const DARK: u8 = 1;
const GRADIENT: u8 = 2;

static MODE: AtomicU8 = AtomicU8::new(DARK);

pub fn set_dark(dark: bool) {
    MODE.store(if dark { DARK } else { LIGHT }, Ordering::Relaxed);
}

pub fn set_gradient() {
    MODE.store(GRADIENT, Ordering::Relaxed);
}

/// True for the dark theme only: the gradient theme is light.
pub fn is_dark() -> bool {
    MODE.load(Ordering::Relaxed) == DARK
}

pub fn is_gradient() -> bool {
    MODE.load(Ordering::Relaxed) == GRADIENT
}

pub fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// One color for the dark theme and one for the light theme.
pub fn pick(dark: u32, light: u32) -> Hsla {
    c(if is_dark() { dark } else { light })
}

/// Like `pick`, with a third color for the gradient theme.
fn pick3(dark: u32, light: u32, gradient: u32) -> Hsla {
    c(if is_gradient() { gradient } else if is_dark() { dark } else { light })
}

fn hex3(dark: u32, light: u32, gradient: u32) -> u32 {
    if is_gradient() { gradient } else if is_dark() { dark } else { light }
}

pub fn bar() -> Hsla { pick3(0x0f131a, 0xf1f3f7, 0xf3f2fa) }
pub fn panel() -> Hsla { pick3(0x171c25, 0xffffff, 0xfbfbfe) }
pub fn edge() -> Hsla { pick3(0x2d3542, 0xe1e5ec, 0xdcdcec) }
pub fn hover() -> Hsla { pick3(0x232b37, 0xe8ecf3, 0xe6e6f4) }
pub fn fg() -> Hsla { pick3(0xf3f6fb, 0x171b22, 0x1d1d1f) }
pub fn fg_dim() -> Hsla { pick3(0xaab4c2, 0x3f4756, 0x424250) }
pub fn fg_muted() -> Hsla { pick3(0x758195, 0x5f6878, 0x6e6e80) }
pub fn accent() -> Hsla { pick3(0xf08a72, 0x3550c8, 0x007aff) }
pub fn accent_bg() -> Hsla { pick3(0x3a2524, 0xe6ecff, 0xe2eeff) }

/// A bar color, or a gradient in the gradient theme. `angle` is in degrees,
/// 0 is to the top and 90 is to the right.
fn fill(solid: Hsla, angle: f32, from: u32, to: u32) -> Background {
    if is_gradient() {
        linear_gradient(angle, linear_color_stop(c(from), 0.0), linear_color_stop(c(to), 1.0))
    } else {
        solid.into()
    }
}

/// The window background.
pub fn app_fill() -> Background { fill(bar(), 135.0, 0xf1eefc, 0xe8f2fd) }
/// A horizontal bar: top bar, tab bar, footer.
pub fn bar_fill() -> Background { fill(bar(), 90.0, 0xf3eefd, 0xe7f1fd) }
/// A vertical panel: the sidebars.
pub fn panel_fill() -> Background { fill(panel(), 180.0, 0xf6f2fe, 0xebf3fd) }
/// A soft accent tint, for a button that must stand out without shouting.
pub fn accent_fill() -> Background { fill(accent_bg(), 135.0, 0xdde9ff, 0xe9e1fd) }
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
/// Lane colors of the commit graph.
const GRAPH: [u32; 10] = [
    0x3ba7c9, 0x3b7bf6, 0x9b3fd9, 0xc63cb4, 0xe0457b, 0xe5534b, 0xf07a3a, 0xe2b22c, 0x4fae63, 0x2f9f8f,
];

pub fn graph_color(index: usize) -> Hsla {
    c(GRAPH[index % GRAPH.len()])
}

pub fn mono() -> &'static str {
    if cfg!(target_os = "macos") { "Menlo" } else if cfg!(windows) { "Consolas" } else { "DejaVu Sans Mono" }
}

/// Terminal colors as 0xRRGGBB.
pub fn term_bg() -> u32 { hex3(0x12171f, 0xffffff, 0xfdfdff) }
pub fn term_fg() -> u32 { hex3(0xe6ebf2, 0x171b22, 0x1d1d1f) }
pub fn term_cursor() -> u32 { hex3(0xf08a72, 0x3550c8, 0x007aff) }
pub fn term_selection() -> u32 { hex3(0x344052, 0xd7e0ff, 0xd6e6ff) }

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
