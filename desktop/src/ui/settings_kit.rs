//! Building blocks of the settings page: groups of rows in a card, and
//! segmented choices.

use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Div, ElementId, FontWeight, SharedString, Stateful, Svg};

/// A titled group: the title and an optional note above a card of rows.
pub fn group(title: &str, note: Option<&str>, rows: Vec<AnyElement>) -> AnyElement {
    let count = rows.len();
    let card = div()
        .flex()
        .flex_col()
        .flex_none()
        .rounded_lg()
        .border_1()
        .border_color(theme::edge())
        .bg(theme::panel())
        .overflow_hidden()
        .children(rows.into_iter().enumerate().map(move |(ix, row)| {
            div().flex().flex_col().flex_none().w_full().when(ix > 0 && ix < count, |el| el.border_t_1().border_color(theme::edge())).child(row)
        }));
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .px_1()
                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(title.to_string()))
                .children(note.map(|n| div().text_xs().text_color(theme::fg_muted()).child(n.to_string()))),
        )
        .child(card)
        .into_any_element()
}

/// One setting: label and hint on the left, the control on the right.
pub fn setting(label: &str, hint: &str, control: impl IntoElement) -> AnyElement {
    setting_row(label, hint, None, control)
}

pub fn setting_with_icon(label: &str, hint: &str, glyph: Svg, control: impl IntoElement) -> AnyElement {
    setting_row(label, hint, Some(glyph), control)
}

fn setting_row(label: &str, hint: &str, glyph: Option<Svg>, control: impl IntoElement) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .px_4()
        .py_3()
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .min_w_0()
                .children(glyph)
                .child(div().flex().flex_col().gap_0p5().min_w_0()
                    .child(div().font_weight(FontWeight::MEDIUM).child(label.to_string()))
                    .when(!hint.is_empty(), |el| el.child(div().text_xs().text_color(theme::fg_muted()).child(hint.to_string())))),
        )
        .child(div().flex().flex_none().items_center().gap_1().child(control))
        .into_any_element()
}

/// A full width block inside a group (lists, previews).
pub fn block(content: impl IntoElement) -> AnyElement {
    div().px_4().py_3().child(content).into_any_element()
}

/// One option of a segmented control.
pub fn seg(id: impl Into<ElementId>, label: impl Into<SharedString>, active: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_1()
        .px_2p5()
        .py(px(3.0))
        .rounded_md()
        .text_xs()
        .cursor_pointer()
        .when(active, |el| el.bg(theme::panel()).text_color(theme::fg()).font_weight(FontWeight::SEMIBOLD).shadow_sm())
        .when(!active, |el| el.text_color(theme::fg_muted()).hover(|s| s.text_color(theme::fg())))
        .child(label.into())
}

/// The track that holds `seg` options.
pub fn segs(items: impl IntoIterator<Item = Stateful<Div>>) -> Div {
    div().flex().gap_0p5().p_0p5().rounded_lg().bg(theme::hover()).children(items)
}
