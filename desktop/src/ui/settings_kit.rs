//! Building blocks of the settings page: groups of rows in a card, and
//! segmented choices.
//!
//! Rows wrap: when the page is too narrow for the label and the control
//! side by side, the control moves below the label. The page never
//! scrolls sideways.

use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Div, ElementId, FontWeight, Pixels, SharedString, Stateful};

/// The narrowest a label column gets before its control wraps below it.
pub const LABEL_BASIS: Pixels = px(240.0);

/// A titled group: the title and an optional note above a card of rows.
pub fn group(title: &str, note: Option<&str>, rows: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap_2()
        .min_w_0()
        .child(group_title(title, note))
        .child(card(rows))
        .into_any_element()
}

/// A group with an action (such as "Add") right of its title. The action
/// goes below the title when the page is narrow.
pub fn group_with_action(title: &str, note: Option<&str>, action: impl IntoElement, rows: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap_2()
        .min_w_0()
        .child(wrap_row(group_title(title, note), action).items_end())
        .child(card(rows))
        .into_any_element()
}

/// The title and the note above a group's card.
pub fn group_title(title: &str, note: Option<&str>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_0p5()
        .px_1()
        .min_w_0()
        .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(title.to_string()))
        .children(note.map(|n| div().text_xs().text_color(theme::fg_muted()).child(n.to_string())))
}

/// A card of rows, with a thin line between the rows.
pub fn card(rows: Vec<AnyElement>) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .min_w_0()
        .rounded_xl()
        .border_1()
        .border_color(theme::edge())
        .bg(theme::panel())
        .shadow_xs()
        .overflow_hidden()
        .children(rows.into_iter().enumerate().map(|(ix, row)| {
            div().flex().flex_col().flex_none().w_full().min_w_0().when(ix > 0, |el| el.border_t_1().border_color(theme::edge())).child(row)
        }))
}

/// One setting: label and hint on the left, the control on the right.
pub fn setting(label: &str, hint: &str, control: impl IntoElement) -> AnyElement {
    wrap_row(
        div()
            .flex()
            .flex_col()
            .gap_0p5()
            .min_w_0()
            .child(div().font_weight(FontWeight::MEDIUM).child(label.to_string()))
            .when(!hint.is_empty(), |el| el.child(div().text_xs().text_color(theme::fg_muted()).child(hint.to_string()))),
        control,
    )
    .px_4()
    .py_3()
    .into_any_element()
}

/// A row of a main part and trailing controls. The controls go below the
/// main part when the row is narrower than `LABEL_BASIS` plus the controls.
pub fn wrap_row(main: impl IntoElement, trailing: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_x_6()
        .gap_y_2()
        .w_full()
        .min_w_0()
        .child(div().flex_grow_1().flex_basis(LABEL_BASIS).min_w_0().child(main))
        .child(div().flex().flex_none().flex_wrap().max_w_full().items_center().gap_1p5().child(trailing))
}

/// A full width block inside a group (lists, previews).
pub fn block(content: impl IntoElement) -> AnyElement {
    div().px_4().py_3().min_w_0().child(content).into_any_element()
}

/// The content of a card whose list has no items yet: an icon, a short
/// text and an optional action.
pub fn empty_state(glyph: &'static str, title: &str, text: &str, action: Option<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .px_6()
        .py_8()
        .child(icon_tile(crate::icons::icon(glyph, 18.0, theme::fg_muted()), false).mb_1())
        .child(div().font_weight(FontWeight::MEDIUM).child(title.to_string()))
        .child(div().max_w(px(420.0)).text_center().text_xs().text_color(theme::fg_muted()).child(text.to_string()))
        .children(action.map(|a| div().pt_2().child(a)))
        .into_any_element()
}

/// A colored dot and a short status text.
pub fn status(text: impl Into<SharedString>, color: gpui::Hsla) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(gpui::Hsla { a: 0.12, ..color })
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(color)
        .child(div().flex_none().size(px(6.0)).rounded_full().bg(color))
        .child(text.into())
}

/// One option of a segmented control.
pub fn seg(id: impl Into<ElementId>, label: impl Into<SharedString>, active: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap_1()
        .px_2p5()
        .py(px(4.0))
        .rounded_md()
        .text_xs()
        .cursor_pointer()
        .when(active, |el| el.bg(theme::panel()).text_color(theme::fg()).font_weight(FontWeight::SEMIBOLD).shadow_xs())
        .when(!active, |el| el.text_color(theme::fg_muted()).hover(|s| s.text_color(theme::fg())))
        .child(label.into())
}

/// The track that holds `seg` options. Options wrap to a second line when
/// the page is narrow.
pub fn segs(items: impl IntoIterator<Item = Stateful<Div>>) -> Div {
    div().flex().flex_wrap().max_w_full().gap_0p5().p_0p5().rounded_lg().bg(theme::hover()).children(items)
}

/// A small rounded square with an icon, as list rows start with.
pub fn icon_tile(glyph: impl IntoElement, on: bool) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(32.0))
        .rounded_lg()
        .bg(if on { theme::accent_bg() } else { theme::hover() })
        .child(glyph)
}

/// The look of a settings dialog panel: give it an id, focus and content.
pub fn dialog_panel(width: f32) -> Div {
    div()
        .w(px(width))
        .max_w_full()
        .max_h_full()
        .flex()
        .flex_col()
        .gap_4()
        .p_5()
        .rounded_xl()
        .shadow_xl()
        .border_1()
        .border_color(theme::edge())
        .bg(theme::panel())
}

/// The title of a dialog and a short line about it.
pub fn dialog_header(title: &str, note: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_0p5()
        .child(div().text_base().font_weight(FontWeight::SEMIBOLD).child(title.to_string()))
        .child(div().text_sm().text_color(theme::fg_muted()).child(note.to_string()))
}

/// The bottom of a dialog: a hint about the keys left, the buttons right.
pub fn dialog_footer(hint: &str, buttons: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .pt_4()
        .border_t_1()
        .border_color(theme::edge())
        .child(div().flex_grow_1().flex_basis(px(180.0)).text_xs().text_color(theme::fg_muted()).child(hint.to_string()))
        .child(div().flex().gap_2().child(buttons))
}

/// An error line in a dialog.
pub fn dialog_error(text: impl Into<SharedString>) -> Div {
    div().px_3().py_2().rounded_md().bg(theme::danger_bg()).text_sm().text_color(theme::danger()).child(text.into())
}
