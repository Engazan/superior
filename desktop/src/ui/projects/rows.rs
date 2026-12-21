//! One issue row of a project: its place in the plan, state, number,
//! title, agent and actions. Drag a row onto another to move it there.

use super::super::widgets::{button, Tooltip};
use super::super::Superior;
use super::view::closed_color;
use crate::icons::icon;
use crate::projects::ProjectIssue;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString, Window};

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
            .shadow_lg()
            .text_xs()
            .text_color(theme::fg())
            .child(self.0.clone())
    }
}

const ROW: &str = "project-issue-row";

impl Superior {
    /// `position` counts from 1 in the user's order.
    pub(super) fn render_issue_row(&self, position: usize, issue: &ProjectIssue, cx: &mut Context<Self>) -> AnyElement {
        let (glyph, color) = if issue.closed { ("issue-closed", closed_color()) } else { ("issue", theme::status()) };
        let missing = self.projects.missing.contains(&issue.id);
        let (id, url) = (issue.id, issue.url.clone());
        let drag = DraggedIssue { id, title: format!("#{id} {}", issue.title).into() };
        let project = self.open_project().map(|p| p.id.clone()).unwrap_or_default();
        let drop_project = project.clone();
        let menu_open = self.projects.menu == Some(id);
        let agent = self.render_issue_agent(id, cx);
        // Actions show on hover, and stay while the menu or an agent is there.
        let pinned = menu_open || agent.is_some();
        div()
            .id(("project-issue", id as usize))
            .group(ROW)
            .flex()
            .items_center()
            .gap_2()
            .mx_3()
            .px_2()
            .py_1p5()
            .rounded_md()
            .when(menu_open, |el| el.bg(theme::accent_bg()))
            .when(!menu_open, |el| el.hover(|s| s.bg(theme::hover())))
            .on_drag(drag, |drag, _, _, cx| cx.new(|_| IssuePreview(drag.title.clone())))
            .drag_over::<DraggedIssue>(|s, _, _, _| s.bg(theme::accent_bg()).border_t_2().border_color(theme::accent()))
            .on_drop(cx.listener(move |this, drag: &DraggedIssue, _, cx| {
                this.change_project(&drop_project, |p| p.move_issue(drag.id, id), cx);
            }))
            .child(
                div()
                    .w(px(14.0))
                    .flex_none()
                    .text_xs()
                    .text_color(theme::fg_muted())
                    .cursor_grab()
                    .invisible()
                    .group_hover(ROW, |s| s.visible())
                    .child("⋮⋮"),
            )
            .child(
                div()
                    .w(px(22.0))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .text_xs()
                    .text_color(theme::fg_muted())
                    .child(format!("{position}.")),
            )
            .child(icon(glyph, 15.0, color))
            .child(
                div()
                    .id(("project-issue-open", id as usize))
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_baseline()
                    .gap_2()
                    .cursor_pointer()
                    .tooltip(Tooltip::text("Open the issue in the browser"))
                    .on_click(move |_, _, cx| cx.open_url(&url))
                    .child(div().flex_none().text_xs().font_family(theme::mono()).text_color(theme::fg_muted()).child(format!("#{id}")))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .hover(|s| s.underline())
                            .when(issue.closed, |el| el.text_color(theme::fg_muted()).line_through())
                            .child(issue.title.clone()),
                    ),
            )
            .when(missing, |el| el.child(div().flex_none().text_xs().text_color(theme::danger()).child("Not found")))
            .children(agent)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .when(!pinned, |el| el.invisible().group_hover(ROW, |s| s.visible()))
                    .child(
                        button(("project-issue-implement", id as usize), if menu_open { "▾ Implement" } else { "▶ Implement" })
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .border_1()
                            .border_color(if menu_open { theme::accent() } else { theme::edge() })
                            .bg(theme::panel())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle_implement_menu(id, cx);
                            })),
                    )
                    .child(
                        button(("project-issue-remove", id as usize), "×")
                            .tooltip(Tooltip::text("Remove from the project"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.change_project(&project, |p| p.remove_issue(id), cx);
                            })),
                    ),
            )
            .into_any_element()
    }
}
