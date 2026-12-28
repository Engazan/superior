//! Diff toolbar (path + settings: hide whitespace, wrap lines, unified / split) and the
//! virtualized diff rows.

use super::changes::path_label;
use super::{DiffState, Superior};
use crate::gitdata::{DiffLine, LineKind, SplitRow};
use crate::theme;
use gpui::{
    deferred, div, font, list, prelude::*, px, rems, uniform_list, AnyElement, Context, Div, Hsla,
    ListHorizontalSizingBehavior, MouseButton, Pixels, Window,
};

const ROW: f32 = 20.0;
const GUTTER: f32 = 52.0;
const SIGN: f32 = 18.0;

fn line_colors(kind: LineKind) -> (Option<Hsla>, Option<Hsla>, &'static str) {
    match kind {
        LineKind::Added => (Some(theme::diff_added()), Some(theme::diff_added_gutter()), "+"),
        LineKind::Removed => (Some(theme::diff_removed()), Some(theme::diff_removed_gutter()), "−"),
        LineKind::Hunk => (Some(theme::diff_hunk()), Some(theme::diff_hunk()), ""),
        LineKind::Context => (None, None, " "),
    }
}

/// Characters of the longest line: unified, left half, right half.
pub(super) fn widths(lines: &[DiffLine], rows: &[SplitRow]) -> [usize; 3] {
    let len = |l: Option<&DiffLine>| l.map_or(0, |l| l.text.chars().count());
    [
        lines.iter().map(|l| len(Some(l))).max().unwrap_or(0),
        rows.iter().map(|r| len(r.left.as_ref())).max().unwrap_or(0),
        rows.iter().map(|r| len(r.right.as_ref())).max().unwrap_or(0),
    ]
}

/// How rows lay out: wrapped lines, or one line each with a minimum width.
#[derive(Clone, Copy)]
struct Layout {
    wrap: bool,
    /// Width of one character of the diff font.
    ch: Pixels,
}

impl Layout {
    /// Width that shows a whole line of `chars` characters plus the gutter.
    fn cell(self, chars: usize) -> Pixels {
        px(GUTTER + SIGN) + self.ch * (chars + 2) as f32
    }
}

fn number(n: Option<u32>, bg: Option<Hsla>, wrap: bool) -> Div {
    div()
        .flex_none()
        .w(px(GUTTER))
        .pr_2()
        .flex()
        .justify_end()
        .map(|el| if wrap { el.min_h(px(ROW)).items_start() } else { el.h_full().items_center() })
        .text_color(theme::fg_muted())
        .when_some(bg, |el, bg| el.bg(bg))
        .child(n.map(|n| n.to_string()).unwrap_or_default())
}

fn text_cell(line: &DiffLine, bg: Option<Hsla>, sign: &'static str, wrap: bool) -> Div {
    let hunk = line.kind == LineKind::Hunk;
    let text = div().text_color(if hunk { theme::fg_muted() } else { theme::fg() }).child(line.text.clone());
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .map(|el| if wrap { el.items_start() } else { el.h_full().items_center().overflow_hidden().whitespace_nowrap() })
        .when_some(bg, |el, bg| el.bg(bg))
        .child(div().flex_none().w(px(SIGN)).flex().justify_center().text_color(theme::fg_muted()).child(sign))
        .child(if wrap { text.flex_1().min_w_0().whitespace_normal() } else { text })
}

fn half(line: Option<&DiffLine>, left: bool, layout: Layout, chars: usize) -> Div {
    let el = div().flex().flex_1().map(|el| if layout.wrap { el.min_w_0() } else { el.h_full().min_w(layout.cell(chars)) });
    let Some(line) = line else {
        return el.bg(theme::bar());
    };
    let (bg, gutter, sign) = line_colors(line.kind);
    let n = if left { line.old } else { line.new };
    el.child(number(n, gutter, layout.wrap)).child(text_cell(line, bg, sign, layout.wrap))
}

/// One diff row; `widths` from [`widths`] keep long lines whole.
fn diff_row(lines: &[DiffLine], rows: &[SplitRow], ix: usize, split: bool, widths: [usize; 3], layout: Layout) -> Div {
    let row = div().flex().w_full().map(|el| if layout.wrap { el.min_h(px(ROW)) } else { el.h(px(ROW)) });
    if split {
        let r = &rows[ix];
        row.when(!layout.wrap, |el| el.min_w(layout.cell(widths[1]) + layout.cell(widths[2]) + px(1.0)))
            .child(half(r.left.as_ref(), true, layout, widths[1]))
            .child(div().flex_none().w(px(1.0)).bg(theme::edge()))
            .child(half(r.right.as_ref(), false, layout, widths[2]))
    } else {
        let line = &lines[ix];
        let (bg, gutter, sign) = line_colors(line.kind);
        row.when(!layout.wrap, |el| el.min_w(layout.cell(widths[0]) + px(GUTTER)))
            .child(number(line.old, gutter, layout.wrap))
            .child(number(line.new, gutter, layout.wrap))
            .child(text_cell(line, bg, sign, layout.wrap))
    }
}

/// Character width of the diff font (monospace, extra small text).
fn char_width(window: &mut Window) -> Pixels {
    let size = rems(0.75).to_pixels(window.rem_size());
    let id = window.text_system().resolve_font(&font(theme::mono()));
    window.text_system().ch_width(id, size).unwrap_or(size * 0.6)
}

impl Superior {
    pub(super) fn render_diff_toolbar(&mut self, path: &str, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.state.settings;
        let (hide_ws, split, wrap) = (s.diff_hide_whitespace, s.diff_split, s.diff_wrap);
        // Deferred so it paints above the diff rows that follow the toolbar.
        let menu = self.git_view.diff_settings_open.then(|| {
            let option = |id: &'static str, label: &'static str, on: bool| {
                div()
                    .id(id)
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|st| st.bg(theme::hover()))
                    .child(
                        div()
                            .size(px(14.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_sm()
                            .border_1()
                            .border_color(if on { theme::accent() } else { theme::edge() })
                            .when(on, |el| el.bg(theme::accent()).text_color(theme::panel()).text_size(px(10.0)).child("✓")),
                    )
                    .child(label)
            };
            div()
                .id("diff-settings")
                .absolute()
                .top(px(30.0))
                .right(px(8.0))
                .w(px(240.0))
                .p_1()
                .flex()
                .flex_col()
                .bg(theme::panel())
                .text_color(theme::fg())
                .text_sm()
                .border_1()
                .border_color(theme::edge())
                .rounded_lg()
                .shadow_lg()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(option("opt-ws", "Hide whitespace changes", hide_ws).on_click(cx.listener(|this, _, _, cx| {
                    this.state.settings.diff_hide_whitespace ^= true;
                    this.save();
                    this.reload_diff(cx);
                })))
                .child(option("opt-wrap", "Wrap lines", wrap).on_click(cx.listener(|this, _, _, cx| {
                    this.state.settings.diff_wrap ^= true;
                    this.git_view.diff_list.reset(0);
                    this.save();
                    cx.notify();
                })))
                .child(div().my_1().h(px(1.0)).bg(theme::edge()))
                .child(option("opt-split", "Split", split).on_click(cx.listener(|this, _, _, cx| {
                    this.state.settings.diff_split = true;
                    this.git_view.diff_list.reset(0);
                    this.save();
                    cx.notify();
                })))
                .child(option("opt-unified", "Unified", !split).on_click(cx.listener(|this, _, _, cx| {
                    this.state.settings.diff_split = false;
                    this.git_view.diff_list.reset(0);
                    this.save();
                    cx.notify();
                })))
        });
        let menu = menu.map(|m| deferred(m.occlude()).with_priority(1));
        div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(px(32.0))
            .px_3()
            .border_b_1()
            .border_color(theme::edge())
            .bg(theme::bar())
            .child(div().flex_1().min_w_0().child(path_label(path)))
            .child(
                div()
                    .id("diff-gear")
                    .px_2()
                    .py_0p5()
                    .rounded_md()
                    .cursor_pointer()
                    .text_color(theme::fg_dim())
                    .hover(|st| st.bg(theme::hover()))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.git_view.diff_settings_open ^= true;
                        cx.notify();
                    }))
                    .child("⚙ ▾"),
            )
            .children(menu)
            .into_any_element()
    }

    pub(super) fn render_diff(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let message = match &self.git_view.diff {
            DiffState::Empty => Some("Select a file.".to_string()),
            DiffState::Loading => Some("Loading diff…".to_string()),
            DiffState::Error(e) => Some(e.clone()),
            DiffState::Ready { .. } => None,
        };
        if let Some(message) = message {
            return div().flex_1().p_4().text_color(theme::fg_muted()).child(message).into_any_element();
        }
        let (split, wrap) = (self.state.settings.diff_split, self.state.settings.diff_wrap);
        let count = match &self.git_view.diff {
            DiffState::Ready { lines, rows, .. } => if split { rows.len() } else { lines.len() },
            _ => 0,
        };
        let close_menu = cx.listener(|this: &mut Self, _: &gpui::MouseDownEvent, _, cx| {
            if this.git_view.diff_settings_open {
                this.git_view.diff_settings_open = false;
                cx.notify();
            }
        });
        if wrap {
            if self.git_view.diff_list.item_count() != count {
                self.git_view.diff_list.reset(count);
            }
            let render = cx.processor(move |this, ix: usize, window, _| {
                let DiffState::Ready { lines, rows, widths } = &this.git_view.diff else { return div().into_any_element() };
                let layout = Layout { wrap: true, ch: char_width(window) };
                diff_row(lines, rows, ix, split, *widths, layout).into_any_element()
            });
            return div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .font_family(theme::mono())
                .text_xs()
                .on_mouse_down(MouseButton::Left, close_menu)
                .child(list(self.git_view.diff_list.clone(), render).flex_1())
                .into_any_element();
        }
        uniform_list(
            "diff-rows",
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, window, _| {
                let DiffState::Ready { lines, rows, widths } = &this.git_view.diff else { return Vec::new() };
                let layout = Layout { wrap: false, ch: char_width(window) };
                range.map(|ix| diff_row(lines, rows, ix, split, *widths, layout)).collect::<Vec<_>>()
            }),
        )
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        .track_scroll(&self.git_view.diff_scroll)
        .flex_1()
        .font_family(theme::mono())
        .text_xs()
        .on_mouse_down(MouseButton::Left, close_menu)
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gitdata::{parse_diff, split_rows};

    #[test]
    fn widths_count_the_longest_line_per_side() {
        let lines = parse_diff("@@ -1,2 +1,2 @@\n-short\n+a much longer line\n same\n");
        let rows = split_rows(&lines);
        assert_eq!(widths(&lines, &rows), [18, 15, 18]);
        assert_eq!(widths(&[], &[]), [0, 0, 0]);
    }
}
