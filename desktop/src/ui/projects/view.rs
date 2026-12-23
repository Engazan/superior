//! Projects layout: the page header, the list of projects with their
//! progress, and the open project (see `detail` and `rows`).

use super::super::tabs::TabColor;
use super::super::widgets::{section_title, Tooltip};
use super::super::Superior;
use crate::gitdata::relative_time;
use crate::icons::{forge_mark, icon};
use crate::projects::{percent, Project};
use crate::theme;
use crate::usage::now_ms;
use gpui::{div, prelude::*, px, relative, AnyElement, Context, Div, FontWeight, Hsla, KeyDownEvent, SharedString, Window};

/// The project's colour, or the default progress colour.
pub(super) fn project_color(project: &Project) -> Hsla {
    project.color.map_or_else(theme::status, TabColor::solid)
}

pub(super) fn color_dot(project: &Project, size: f32) -> Div {
    let dot = div().flex_none().size(px(size)).rounded_full();
    match project.color {
        Some(color) => dot.bg(color.solid()),
        None => dot.border_1().border_color(theme::fg_muted()),
    }
}

pub(super) fn progress_bar((closed, total): (usize, usize), height: f32, color: Hsla) -> Div {
    let fraction = if total == 0 { 0.0 } else { closed as f32 / total as f32 };
    div()
        .w_full()
        .h(px(height))
        .rounded_full()
        .bg(theme::hover())
        .child(div().h_full().w(relative(fraction)).rounded_full().bg(color))
}

pub(super) fn closed_color() -> Hsla {
    theme::c(0x8250df)
}

pub(super) use super::super::widgets::primary;

/// A centered icon and message with a hint under it.
pub(super) fn empty_state(glyph: &'static str, title: &str, hint: &str) -> Div {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1()
        .p_8()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(44.0))
                .mb_2()
                .rounded_xl()
                .bg(theme::hover())
                .child(icon(glyph, 20.0, theme::fg_muted())),
        )
        .child(div().text_base().font_weight(FontWeight::MEDIUM).text_color(theme::fg_dim()).child(title.to_string()))
        .child(div().text_sm().text_color(theme::fg_muted()).child(hint.to_string()))
}

impl Superior {
    fn project_name_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if k.key == "enter" {
            self.submit_project_name(cx);
        } else if k.key == "escape" {
            self.projects.name.text.clear();
            self.projects.renaming = None;
            self.projects.name_error = None;
        } else if self.projects.name.key(k, cx) {
            self.projects.name_error = None;
        } else {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn render_project_row(&self, p: &Project, active: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let id = p.id.clone();
        let progress = p.progress();
        div()
            .id(SharedString::from(format!("project-{}", p.id)))
            .flex()
            .flex_col()
            .gap_1p5()
            .mx_2()
            .px_2p5()
            .py_2()
            .rounded_md()
            .cursor_pointer()
            .when(active, |el| el.bg(theme::accent_bg()))
            .when(!active, |el| el.hover(|s| s.bg(theme::hover())))
            .on_click(cx.listener(move |this, _, _, cx| this.select_project(&id, cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(color_dot(p, 8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                            .child(p.name.clone()),
                    )
                    .child(div().flex_none().text_xs().text_color(theme::fg_muted()).child(format!("{} %", percent(progress)))),
            )
            .child(progress_bar(progress, 4.0, project_color(p)))
            .child(div().text_xs().text_color(theme::fg_muted()).child(format!("{} of {} done", progress.0, progress.1)))
    }

    fn render_project_list(&self, open: Option<&str>, window: &Window, cx: &mut Context<Self>) -> Div {
        let projects = self.active_projects();
        let rows: Vec<_> = projects.iter().map(|p| self.render_project_row(p, open == Some(p.id.as_str()), cx)).collect();
        let focused = self.projects.name_focus.is_focused(window);
        let placeholder = if self.projects.renaming.is_some() { "New name, then Enter" } else { "New project, then Enter" };
        div()
            .flex()
            .flex_col()
            .w(px(260.0))
            .flex_none()
            .border_r_1()
            .border_color(theme::edge())
            .bg(theme::bar())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .pt_3()
                    .pb_2()
                    .child(section_title("Projects"))
                    .child(div().text_xs().text_color(theme::fg_muted()).child(projects.len().to_string()))
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("project-new")
                            .px_1p5()
                            .rounded_md()
                            .cursor_pointer()
                            .text_color(theme::fg_muted())
                            .hover(|s| s.bg(theme::hover()).text_color(theme::fg()))
                            .tooltip(Tooltip::text("New project"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.projects.renaming = None;
                                this.projects.name.text.clear();
                                window.focus(&this.projects.name_focus, cx);
                                cx.notify();
                            }))
                            .child("+"),
                    ),
            )
            .child(div().id("project-list").flex().flex_col().gap_0p5().flex_1().overflow_y_scroll().children(rows))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_3()
                    .border_t_1()
                    .border_color(theme::edge())
                    .child(
                        div()
                            .id("project-name")
                            .cursor_text()
                            .track_focus(&self.projects.name_focus)
                            .on_key_down(cx.listener(Self::project_name_key))
                            .on_click(cx.listener(|this, _, window, cx| {
                                window.focus(&this.projects.name_focus, cx);
                                cx.notify();
                            }))
                            .child(self.projects.name.render_field(placeholder, focused)),
                    )
                    .children(self.projects.name_error.map(|e| div().text_xs().text_color(theme::danger()).child(e))),
            )
    }

    pub(in crate::ui) fn render_projects(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some((integration, full_name)) = self.active_forge() else {
            return empty_state("plug", "This workspace is not linked to a repository.", "Link it in Settings → Integrations.")
                .bg(theme::panel())
                .into_any_element();
        };
        let now = now_ms() / 1000;
        let p = &self.projects;
        let status = if p.loading {
            "Loading…".to_string()
        } else if let Some(err) = &p.error {
            err.clone()
        } else {
            p.loaded_at.map(|t| format!("Updated {}", relative_time(t, now))).unwrap_or_default()
        };
        let header = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .h(px(52.0))
            .px_4()
            .bg(theme::bar())
            .border_b_1()
            .border_color(theme::edge())
            .child(icon("project", 18.0, theme::fg()))
            .child(div().text_base().font_weight(FontWeight::SEMIBOLD).child("Projects"))
            .child(forge_mark(integration.forge, 14.0, theme::fg_muted()))
            .child(div().text_sm().text_color(theme::fg_muted()).child(full_name))
            .child(div().flex_1())
            .child(match p.error.is_some() {
                true => div()
                    .min_w_0()
                    .truncate()
                    .px_2()
                    .py_0p5()
                    .rounded_full()
                    .bg(theme::danger_bg())
                    .text_xs()
                    .text_color(theme::danger())
                    .child(status),
                false => div().min_w_0().truncate().text_xs().text_color(theme::fg_muted()).child(status),
            })
            .child(
                div()
                    .id("projects-refresh")
                    .px_2()
                    .py_0p5()
                    .rounded_md()
                    .cursor_pointer()
                    .text_color(if p.loading { theme::accent() } else { theme::fg_muted() })
                    .hover(|s| s.bg(theme::hover()))
                    .tooltip(Tooltip::text("Read the issue states again"))
                    .on_click(cx.listener(|this, _, _, cx| this.load_projects(true, cx)))
                    .child("↻"),
            );
        let open = self.open_project().cloned();
        let detail = match &open {
            Some(project) => self.render_project_detail(project, window, cx),
            None => empty_state("project", "No project yet", "Type a name at the bottom left, for example BlackArea, then press Enter."),
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .bg(theme::panel())
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_project_list(open.as_ref().map(|p| p.id.as_str()), window, cx))
                    .child(detail),
            )
            .into_any_element()
    }
}
