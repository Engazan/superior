//! Small shared UI pieces.

use crate::theme;
use gpui::{div, prelude::*, px, AnyView, App, Context, Div, ElementId, Hsla, SharedString, Stateful, Window};

/// A compact clickable label. Attach `.on_click(...)` at the call site.
pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_1()
        .px_2()
        .py(px(3.0))
        .rounded_md()
        .text_sm()
        .text_color(theme::fg_dim())
        .cursor_pointer()
        .hover(|s| s.bg(theme::hover()).text_color(theme::fg()))
        .child(label.into())
}

/// A filled button for the main action of a view.
pub fn primary(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap_1()
        .px_3()
        .py_1()
        .rounded_md()
        .text_sm()
        .font_weight(gpui::FontWeight::MEDIUM)
        .bg(theme::accent())
        .text_color(gpui::white())
        .cursor_pointer()
        .hover(|s| s.opacity(0.9))
        .child(label.into())
}

pub fn outlined(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    button(id, label).border_1().border_color(theme::edge())
}

/// A switch: a rounded track with a knob, accent colored when on.
pub fn toggle(id: impl Into<ElementId>, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .when(on, |el| el.justify_end())
        .w(px(34.0))
        .h(px(20.0))
        .p(px(2.0))
        .rounded_full()
        .bg(if on { theme::accent() } else { theme::edge() })
        .cursor_pointer()
        .hover(|s| s.opacity(0.9))
        .child(div().size(px(16.0)).rounded_full().bg(gpui::white()).shadow_sm())
}

/// A small colored pill, e.g. a usage percentage.
pub fn badge(text: String, color: Hsla) -> Div {
    div()
        .px_1()
        .rounded_sm()
        .bg(Hsla { a: 0.16, ..color })
        .text_color(color)
        .child(text)
}

/// Plain text tooltip.
pub struct Tooltip(SharedString);

impl Tooltip {
    pub fn text(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let text = text.into();
        move |_, cx| cx.new(|_| Tooltip(text.clone())).into()
    }
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::edge())
            .text_xs()
            .text_color(theme::fg())
            .children(self.0.split('\n').map(|line| div().child(line.to_string())))
    }
}

pub fn section_title(text: impl Into<SharedString>) -> Div {
    div()
        .text_xs()
        .text_color(theme::fg_muted())
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .child(text.into().to_uppercase())
}
