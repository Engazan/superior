//! The open project: its header with progress and actions, the "⋯" menu,
//! the colour swatches, the search bar and the ordered issue list.

use super::super::tabs::TabColor;
use super::super::widgets::{button, Tooltip};
use super::super::Superior;
use super::view::{closed_color, color_dot, empty_state, primary, progress_bar, project_color};
use crate::projects::{percent, Project};
use crate::theme;
use gpui::{deferred, div, prelude::*, px, AnyElement, Context, Div, FontWeight, Hsla, KeyDownEvent, Window};

/// The widest the project page content gets, so wide windows stay readable.
pub(super) const CONTENT: f32 = 1040.0;

/// A panel over the issues, as wide as the issue list.
fn centered(panel: AnyElement) -> Div {
    div().flex().flex_none().justify_center().px_6().pt_4().child(div().w_full().max_w(px(CONTENT)).child(panel))
}

/// A small count with a coloured dot, such as "12 open".
fn stat(color: Hsla, text: String) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .text_sm()
        .text_color(theme::fg_dim())
        .child(div().size(px(7.0)).rounded_full().bg(color))
        .child(text)
}

impl Superior {
    fn render_color_swatches(&self, project: &Project, cx: &mut Context<Self>) -> Div {
        let swatches = std::iter::once(None).chain(TabColor::ALL.into_iter().map(Some)).enumerate().map(|(n, color)| {
            let id = project.id.clone();
            let selected = project.color == color;
            div()
                .id(("project-swatch", n))
                .flex()
                .items_center()
                .justify_center()
                .size(px(22.0))
                .rounded_full()
                .cursor_pointer()
                .border_2()
                .border_color(if selected { theme::fg() } else { gpui::transparent_black() })
                .hover(|s| s.border_color(theme::fg_dim()))
                .tooltip(Tooltip::text(color.map_or("No colour", TabColor::label)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.projects.color_menu = false;
                    this.change_project(&id, |p| p.color = color, cx);
                }))
                .child(match color {
                    Some(c) => div().size(px(14.0)).rounded_full().bg(c.solid()),
                    None => div()
                        .size(px(14.0))
                        .rounded_full()
                        .border_1()
                        .border_color(theme::fg_muted())
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(theme::fg_muted())
                        .text_xs()
                        .child("∅"),
                })
        });
        div().flex().items_center().gap_1().children(swatches)
    }

    /// The "⋯" menu: rename, colour, export, import and delete.
    fn render_more_menu(&self, project: &Project, cx: &mut Context<Self>) -> AnyElement {
        let armed = self.projects.confirm_delete.as_deref() == Some(project.id.as_str());
        let item = |id: &'static str, label: &'static str, hint: &'static str| {
            div()
                .id(id)
                .flex()
                .flex_col()
                .px_2p5()
                .py_1p5()
                .rounded_md()
                .cursor_pointer()
                .hover(|s| s.bg(theme::hover()))
                .child(div().text_sm().child(label))
                .when(!hint.is_empty(), |el| el.child(div().text_xs().text_color(theme::fg_muted()).child(hint)))
        };
        let close = |this: &mut Self| this.projects.more_menu = false;
        let (rename, export, delete) = (project.id.clone(), project.id.clone(), project.id.clone());
        let panel = div()
            .id("project-more-menu")
            .absolute()
            .top(px(34.0))
            .right_0()
            .w(px(250.0))
            .flex()
            .flex_col()
            .p_1()
            .rounded_lg()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::edge())
            .shadow_lg()
            .occlude()
            .on_mouse_down_out(cx.listener(move |this, _, _, cx| {
                close(this);
                this.projects.confirm_delete = None;
                cx.notify();
            }))
            .child(item("project-rename", "Rename", "").on_click(cx.listener(move |this, _, window, cx| {
                close(this);
                this.start_rename(&rename, cx);
                window.focus(&this.projects.name_focus, cx);
            })))
            .child(item("project-colour", "Colour", "").on_click(cx.listener(move |this, _, _, cx| {
                close(this);
                this.projects.color_menu = true;
                cx.notify();
            })))
            .child(div().my_1().h(px(1.0)).bg(theme::edge()))
            .child(item("project-export", "Export issue numbers", "Copies them, for example 12, 15, 7").on_click(cx.listener(
                move |this, _, _, cx| {
                    close(this);
                    this.export_project(&export, cx);
                },
            )))
            .child(item("project-import", "Import issue numbers", "Adds issues by their numbers").on_click(cx.listener(
                move |this, _, window, cx| {
                    close(this);
                    if this.projects.import.is_none() {
                        this.toggle_import(window, cx);
                    }
                },
            )))
            .child(div().my_1().h(px(1.0)).bg(theme::edge()))
            .child(
                item("project-delete", if armed { "Click again to delete" } else { "Delete project" }, "")
                    .text_color(theme::danger())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.delete_project(&delete, cx);
                        if !this.active_projects().iter().any(|p| p.id == delete) {
                            this.projects.more_menu = false;
                        }
                    })),
            );
        deferred(panel).with_priority(1).into_any_element()
    }

    fn render_project_header(&self, project: &Project, cx: &mut Context<Self>) -> Div {
        let progress = project.progress();
        let open = progress.1 - progress.0;
        let more = div()
            .relative()
            .child(
                button("project-more", "⋯")
                    .text_base()
                    .when(self.projects.more_menu, |el| el.bg(theme::hover()))
                    .tooltip(Tooltip::text("More actions"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.projects.more_menu ^= true;
                        this.projects.confirm_delete = None;
                        cx.notify();
                    })),
            )
            .children(self.projects.more_menu.then(|| self.render_more_menu(project, cx)));
        let pct = percent(progress);
        let inner = div()
            .flex()
            .flex_col()
            .gap_3()
            .w_full()
            .max_w(px(CONTENT))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id("project-color")
                            .p_1()
                            .rounded_full()
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::hover()))
                            .tooltip(Tooltip::text("Colour"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.projects.color_menu ^= true;
                                cx.notify();
                            }))
                            .child(color_dot(project, 12.0)),
                    )
                    .child(div().flex_1().min_w_0().truncate().text_xl().font_weight(FontWeight::SEMIBOLD).child(project.name.clone()))
                    .children(self.projects.exported.clone().map(|text| div().text_xs().text_color(theme::fg_muted()).child(text)))
                    .when(self.projects.picker.is_none(), |el| {
                        el.child(primary("project-add-issues", "+ Add issues").on_click(cx.listener(|this, _, window, cx| this.open_issue_picker(window, cx))))
                    })
                    .child(more),
            )
            .children(self.projects.color_menu.then(|| self.render_color_swatches(project, cx)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x_5()
                    .gap_y_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .flex_grow_1()
                            .flex_basis(px(220.0))
                            .child(div().flex_none().text_lg().font_weight(FontWeight::SEMIBOLD).child(format!("{pct} %")))
                            .child(div().flex_1().child(progress_bar(progress, 8.0, project_color(project)))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap_4()
                            .child(stat(theme::status(), format!("{open} open")))
                            .child(stat(closed_color(), format!("{} done", progress.0)))
                            .child(div().text_sm().text_color(theme::fg_muted()).child(format!("{} issues", progress.1))),
                    ),
            );
        div()
            .flex()
            .flex_col()
            .flex_none()
            .items_center()
            .px_6()
            .pt_5()
            .pb_4()
            .border_b_1()
            .border_color(theme::edge())
            .child(inner)
    }

    fn search_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if k.key == "escape" {
            self.projects.search.text.clear();
            window.focus(&self.focus, cx);
        } else if !self.projects.search.key(k, cx) {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// The search field and the "Hide done" switch over the issues.
    fn render_issue_toolbar(&self, shown: usize, total: usize, window: &Window, cx: &mut Context<Self>) -> Div {
        let filtered = shown != total;
        let hide = self.projects.hide_done;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .child(
                div()
                    .id("project-search")
                    .flex_1()
                    .min_w_0()
                    .max_w(px(420.0))
                    .cursor_text()
                    .track_focus(&self.projects.search_focus)
                    .on_key_down(cx.listener(Self::search_key))
                    .on_click(cx.listener(|this, _, window, cx| {
                        window.focus(&this.projects.search_focus, cx);
                        cx.notify();
                    }))
                    .child(self.projects.search.render_field("Search by title or #number", self.projects.search_focus.is_focused(window))),
            )
            .when(!self.projects.search.text.is_empty(), |el| {
                el.child(button("project-search-clear", "×").tooltip(Tooltip::text("Clear the search")).on_click(cx.listener(|this, _, _, cx| {
                    this.projects.search.text.clear();
                    cx.notify();
                })))
            })
            .child(div().flex_1())
            .when(filtered, |el| el.child(div().text_xs().text_color(theme::fg_muted()).child(format!("{shown} of {total}"))))
            .child(
                button("project-hide-done", if hide { "✓ Hide done" } else { "Hide done" })
                    .text_xs()
                    .border_1()
                    .border_color(if hide { theme::accent() } else { theme::edge() })
                    .when(hide, |el| el.bg(theme::accent_bg()).text_color(theme::fg()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.projects.hide_done ^= true;
                        cx.notify();
                    })),
            )
    }

    pub(super) fn render_project_detail(&self, project: &Project, window: &Window, cx: &mut Context<Self>) -> Div {
        let query = self.projects.search.text.trim().to_string();
        let hide = self.projects.hide_done;
        let visible: Vec<(usize, &crate::projects::ProjectIssue)> = project
            .issues
            .iter()
            .enumerate()
            .filter(|(_, i)| i.matches(&query) && !(hide && i.closed))
            .collect();
        let mut rows: Vec<AnyElement> = Vec::new();
        for (position, issue) in &visible {
            rows.push(self.render_issue_row(*position + 1, issue, cx));
            if self.projects.menu == Some(issue.id) {
                rows.push(self.render_implement_menu(issue, window, cx));
            }
        }
        let toolbar = (!project.issues.is_empty()).then(|| self.render_issue_toolbar(visible.len(), project.issues.len(), window, cx));
        let list = if project.issues.is_empty() {
            empty_state("issue", "No issues in this project", "Click + Add issues to pick open issues of the repository.").into_any_element()
        } else if rows.is_empty() {
            empty_state("issue", "No issues match", "Change the search or turn off Hide done.").into_any_element()
        } else {
            // The last row's line would double the card's own border.
            div()
                .flex()
                .flex_col()
                .rounded_xl()
                .border_1()
                .border_color(theme::edge())
                .bg(theme::panel())
                .shadow_xs()
                .overflow_hidden()
                .children(rows)
                .child(div().h(px(1.0)).mt(px(-1.0)).bg(theme::panel()))
                .into_any_element()
        };
        let body = div()
            .id("project-issues")
            .flex()
            .flex_col()
            .items_center()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_6()
            .py_4()
            .child(div().flex().flex_col().gap_3().w_full().max_w(px(CONTENT)).children(toolbar).child(list));
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(self.render_project_header(project, cx))
            .children(self.render_import(window, cx).map(centered))
            .children(self.render_issue_picker(&project.id, window, cx).map(centered))
            .child(body)
    }
}
