//! Projects layout: header, the list of projects with their progress, and
//! the open project's issues in the user's order (drag a row to move it).

use super::super::tabs::TabColor;
use super::super::widgets::{button, outlined, Tooltip};
use super::super::Superior;
use crate::gitdata::relative_time;
use crate::icons::{forge_mark, icon};
use crate::projects::{percent, Project, ProjectIssue};
use crate::theme;
use crate::usage::now_ms;
use gpui::{
    div, prelude::*, px, relative, AnyElement, Context, Div, FontWeight, Hsla, KeyDownEvent, SharedString, Window,
};

/// Drag payload for sorting the issues of a project.
#[derive(Clone)]
pub struct DraggedIssue {
    pub id: u64,
    pub title: SharedString,
}

pub struct IssuePreview(SharedString);

impl Render for IssuePreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(360.0))
            .truncate()
            .px_3()
            .py_1()
            .rounded_md()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::accent())
            .text_xs()
            .text_color(theme::fg())
            .child(self.0.clone())
    }
}

/// The project's colour, or the default progress colour.
fn project_color(project: &Project) -> Hsla {
    project.color.map_or_else(theme::status, TabColor::solid)
}

fn color_dot(project: &Project, size: f32) -> Div {
    let dot = div().flex_none().size(px(size)).rounded_full();
    match project.color {
        Some(color) => dot.bg(color.solid()),
        None => dot.border_1().border_color(theme::fg_muted()),
    }
}

fn progress_bar((closed, total): (usize, usize), height: f32, color: Hsla) -> Div {
    let fraction = if total == 0 { 0.0 } else { closed as f32 / total as f32 };
    div()
        .w_full()
        .h(px(height))
        .rounded_full()
        .bg(theme::hover())
        .child(div().h_full().w(relative(fraction)).rounded_full().bg(color))
}

fn closed_color() -> Hsla {
    theme::c(0x8250df)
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
        } else if self.projects.name.key(k, || cx.read_from_clipboard().and_then(|c| c.text())) {
            self.projects.name_error = None;
        } else {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn render_project_list(&self, open: Option<&str>, window: &Window, cx: &mut Context<Self>) -> Div {
        let rows = self.active_projects().iter().map(|p| {
            let id = p.id.clone();
            let active = open == Some(p.id.as_str());
            let progress = p.progress();
            div()
                .id(SharedString::from(format!("project-{}", p.id)))
                .flex()
                .flex_col()
                .gap_1p5()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(theme::edge())
                .cursor_pointer()
                .when(active, |el| el.bg(theme::hover()))
                .hover(|s| s.bg(theme::hover()))
                .on_click(cx.listener(move |this, _, _, cx| this.select_project(&id, cx)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(color_dot(p, 8.0))
                        .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(p.name.clone()))
                        .child(div().flex_none().text_xs().text_color(theme::fg_muted()).child(format!("{} / {}", progress.0, progress.1))),
                )
                .child(progress_bar(progress, 4.0, project_color(p)))
        });
        let focused = self.projects.name_focus.is_focused(window);
        let placeholder = if self.projects.renaming.is_some() { "New name, then Enter" } else { "New project, then Enter" };
        div()
            .flex()
            .flex_col()
            .w(px(260.0))
            .flex_none()
            .border_r_1()
            .border_color(theme::edge())
            .child(div().id("project-list").flex().flex_col().flex_1().overflow_y_scroll().children(rows))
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
                                window.focus(&this.projects.name_focus);
                                cx.notify();
                            }))
                            .child(self.projects.name.render_field(placeholder, focused)),
                    )
                    .children(self.projects.name_error.map(|e| div().text_xs().text_color(theme::danger()).child(e))),
            )
    }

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

    fn search_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if k.key == "escape" {
            self.projects.search.text.clear();
            window.focus(&self.focus);
        } else if !self.projects.search.key(k, || cx.read_from_clipboard().and_then(|c| c.text())) {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// The search field over the issues, with the count of matches.
    fn render_issue_search(&self, shown: usize, total: usize, window: &Window, cx: &mut Context<Self>) -> Div {
        let query = !self.projects.search.text.trim().is_empty();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px_3()
            .py_1p5()
            .border_b_1()
            .border_color(theme::edge())
            .child(
                div()
                    .id("project-search")
                    .flex_1()
                    .min_w_0()
                    .cursor_text()
                    .track_focus(&self.projects.search_focus)
                    .on_key_down(cx.listener(Self::search_key))
                    .on_click(cx.listener(|this, _, window, cx| {
                        window.focus(&this.projects.search_focus);
                        cx.notify();
                    }))
                    .child(self.projects.search.render_field("Search issues by title or #number", self.projects.search_focus.is_focused(window))),
            )
            .when(query, |el| {
                el.child(div().flex_none().text_xs().text_color(theme::fg_muted()).child(format!("{shown} of {total}")))
                    .child(button("project-search-clear", "×").on_click(cx.listener(|this, _, _, cx| {
                        this.projects.search.text.clear();
                        cx.notify();
                    })))
            })
    }

    fn render_issue_row(&self, issue: &ProjectIssue, cx: &mut Context<Self>) -> AnyElement {
        let (glyph, color) = if issue.closed { ("issue-closed", closed_color()) } else { ("issue", theme::status()) };
        let missing = self.projects.missing.contains(&issue.id);
        let (id, url) = (issue.id, issue.url.clone());
        let drag = DraggedIssue { id, title: format!("#{id} {}", issue.title).into() };
        let project = self.open_project().map(|p| p.id.clone()).unwrap_or_default();
        let drop_project = project.clone();
        div()
            .id(("project-issue", id as usize))
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(theme::edge())
            .cursor_pointer()
            .hover(|s| s.bg(theme::hover()))
            .on_click(move |_, _, cx| cx.open_url(&url))
            .on_drag(drag, |drag, _, _, cx| cx.new(|_| IssuePreview(drag.title.clone())))
            .drag_over::<DraggedIssue>(|s, _, _, _| s.bg(theme::accent_bg()))
            .on_drop(cx.listener(move |this, drag: &DraggedIssue, _, cx| {
                this.change_project(&drop_project, |p| p.move_issue(drag.id, id), cx);
            }))
            .child(div().flex_none().text_xs().text_color(theme::fg_muted()).cursor_grab().child("⋮⋮"))
            .child(icon(glyph, 15.0, color))
            .child(div().w(px(52.0)).flex_none().text_xs().font_family(theme::mono()).text_color(theme::fg_muted()).child(format!("#{id}")))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(issue.closed, |el| el.text_color(theme::fg_muted()).line_through())
                    .child(issue.title.clone()),
            )
            .when(missing, |el| el.child(div().flex_none().text_xs().text_color(theme::danger()).child("Not found")))
            .children(self.render_issue_agent(id, cx))
            .child(
                outlined(("project-issue-implement", id as usize), "Implement")
                    .when(self.projects.menu == Some(id), |el| el.border_color(theme::accent()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_implement_menu(id, cx);
                    })),
            )
            .child(
                button(("project-issue-remove", id as usize), "×").on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.change_project(&project, |p| p.remove_issue(id), cx);
                })),
            )
            .into_any_element()
    }

    fn render_project_detail(&self, project: &Project, window: &Window, cx: &mut Context<Self>) -> Div {
        let progress = project.progress();
        let (rename_id, delete_id) = (project.id.clone(), project.id.clone());
        let armed = self.projects.confirm_delete.as_deref() == Some(project.id.as_str());
        let header = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap_2()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(theme::edge())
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
                    .child(div().flex_1().min_w_0().truncate().text_lg().font_weight(FontWeight::SEMIBOLD).child(project.name.clone()))
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme::fg_muted())
                            .child(format!("{} / {} done · {} %", progress.0, progress.1, percent(progress))),
                    )
                    .when(self.projects.picker.is_none(), |el| {
                        el.child(outlined("project-add-issues", "Add issues").on_click(cx.listener(|this, _, window, cx| this.open_issue_picker(window, cx))))
                    })
                    .children(self.projects.exported.clone().map(|text| div().text_xs().text_color(theme::fg_muted()).child(text)))
                    .child({
                        let id = project.id.clone();
                        button("project-export", "Export").on_click(cx.listener(move |this, _, _, cx| this.export_project(&id, cx)))
                    })
                    .child(
                        button("project-import", "Import")
                            .when(self.projects.import.is_some(), |el| el.text_color(theme::accent()))
                            .on_click(cx.listener(|this, _, window, cx| this.toggle_import(window, cx))),
                    )
                    .child(button("project-rename", "Rename").on_click(cx.listener(move |this, _, window, cx| {
                        this.start_rename(&rename_id, cx);
                        window.focus(&this.projects.name_focus);
                    })))
                    .child(
                        button("project-delete", if armed { "Delete?" } else { "Delete" })
                            .when(armed, |el| el.text_color(theme::danger()))
                            .on_click(cx.listener(move |this, _, _, cx| this.delete_project(&delete_id, cx))),
                    ),
            )
            .children(self.projects.color_menu.then(|| self.render_color_swatches(project, cx)))
            .child(progress_bar(progress, 6.0, project_color(project)));
        let query = self.projects.search.text.trim().to_string();
        let mut rows: Vec<AnyElement> = Vec::new();
        for issue in project.issues.iter().filter(|i| i.matches(&query)) {
            rows.push(self.render_issue_row(issue, cx));
            if self.projects.menu == Some(issue.id) {
                rows.push(self.render_implement_menu(issue, cx));
            }
        }
        let shown = project.issues.iter().filter(|i| i.matches(&query)).count();
        let empty = rows.is_empty().then(|| {
            let text = if project.issues.is_empty() { "Add issues from the repository to plan the work." } else { "No issues match the search." };
            div().p_6().flex().justify_center().text_color(theme::fg_muted()).child(text)
        });
        let search = (!project.issues.is_empty()).then(|| self.render_issue_search(shown, project.issues.len(), window, cx));
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(header)
            .children(self.render_import(window, cx))
            .children(self.render_issue_picker(&project.id, window, cx))
            .children(search)
            .child(div().id("project-issues").flex().flex_col().flex_1().overflow_y_scroll().children(empty).children(rows))
    }

    pub(in crate::ui) fn render_projects(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some((integration, full_name)) = self.active_forge() else {
            return div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme::fg_muted())
                .child("This workspace is not linked to an integration.")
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
            .child(div().text_xs().truncate().text_color(if p.error.is_some() { theme::danger() } else { theme::fg_muted() }).child(status))
            .child(
                div()
                    .id("projects-refresh")
                    .px_2()
                    .py_0p5()
                    .rounded_md()
                    .cursor_pointer()
                    .text_color(if p.loading { theme::accent() } else { theme::fg_muted() })
                    .hover(|s| s.bg(theme::hover()))
                    .on_click(cx.listener(|this, _, _, cx| this.load_projects(true, cx)))
                    .child("↻"),
            );
        let open = self.open_project().cloned();
        let detail = match &open {
            Some(project) => self.render_project_detail(project, window, cx),
            None => div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme::fg_muted())
                .child("Create a project: type its name at the bottom left."),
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
