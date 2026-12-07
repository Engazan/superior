//! History tab: commit list with the branch graph; commit detail with files
//! and the diff.

use super::changes::{path_label, status_badge};
use super::graph::{avatar_cell, graph_cell};
use crate::git_graph::initials;
use super::resize::GitDivider;
use super::Superior;
use crate::gitdata::relative_time;
use crate::theme;
use crate::usage::now_ms;
use gpui::{div, prelude::*, px, uniform_list, AnyElement, ClipboardItem, Context};

/// Lines of the commit description before "More".
const BODY_LINES: usize = 2;

/// A tag name on a commit row.
fn tag_chip(name: &str) -> gpui::Div {
    div()
        .flex_none()
        .max_w(px(140.0))
        .truncate()
        .px_1p5()
        .rounded_sm()
        .bg(theme::accent_bg())
        .text_color(theme::accent())
        .text_size(px(10.0))
        .child(name.to_string())
}

impl Superior {
    fn select_commit_file(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.git_view.selected_file = ix;
        self.load_commit_file_diff(cx);
        cx.notify();
    }

    pub(super) fn render_history_list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let count = self.git_view.commits.len();
        if count == 0 {
            return div().p_4().text_color(theme::fg_muted()).child("No commits yet.").into_any_element();
        }
        let now = now_ms() / 1000;
        uniform_list(
            "commit-list",
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                let selected = this.git_view.selected_commit;
                let (graph, lanes) = &this.git_view.graph;
                let show_graph = this.state.settings.git_show_graph;
                range
                    .filter_map(|ix| {
                        let c = this.git_view.commits.get(ix)?;
                        let text = div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .justify_center()
                            .pr_3()
                            // The border stays off the graph, so its lines do not break.
                            .border_b_1()
                            .border_color(theme::edge())
                            .child(div().truncate().font_weight(gpui::FontWeight::SEMIBOLD).child(c.title.clone()))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .text_xs()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_color(theme::fg_muted())
                                            .child(format!("{} • {}", c.author, relative_time(c.time, now))),
                                    )
                                    .children(c.tags.iter().map(|t| tag_chip(t))),
                            );
                        Some(
                            div()
                                .id(("commit", ix))
                                .flex()
                                .w_full()
                                .h(px(52.0))
                                .cursor_pointer()
                                .when(selected == Some(ix), |el| el.bg(theme::hover()))
                                .hover(|s| s.bg(theme::hover()))
                                .on_click(cx.listener(move |this, _, _, cx| this.select_commit(ix, cx)))
                                .child(match graph.get(ix) {
                                    Some(row) if show_graph => graph_cell(row, *lanes, initials(&c.author)),
                                    _ => avatar_cell(&c.author, initials(&c.author)),
                                })
                                .child(text),
                        )
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(self.git_view.commits_scroll.clone())
        .flex_1()
        .into_any_element()
    }

    pub(super) fn render_commit_detail(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(detail) = self.git_view.detail.clone() else {
            return div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme::fg_muted())
                .child(if self.git_view.selected_commit.is_some() { "Loading…" } else { "Select a commit." })
                .into_any_element();
        };
        let (adds, dels) = detail.totals();
        let short: String = detail.commit.sha.chars().take(10).collect();
        let sha = detail.commit.sha.clone();
        let selected = self.git_view.selected_file;
        let files_width = self.state.settings.git_files_width;
        let body = self.git_resizable(div().id("commit-body-row").flex().flex_1().min_h_0(), GitDivider::Files, cx);
        let files = detail.files.iter().enumerate().map(|(ix, f)| {
            div()
                .id(("commit-file", ix))
                .flex()
                .w_full()
                .items_center()
                .gap_2()
                .px_3()
                .py_1()
                .border_b_1()
                .border_color(theme::edge())
                .cursor_pointer()
                .when(selected == ix, |el| el.bg(theme::hover()))
                .hover(|s| s.bg(theme::hover()))
                .on_click(cx.listener(move |this, _, _, cx| this.select_commit_file(ix, cx)))
                .child(div().flex_1().min_w_0().child(path_label(&f.path)))
                .child(status_badge(f.status))
        });
        let file_path = detail.files.get(selected).map(|f| f.path.clone()).unwrap_or_default();
        let count = detail.files.len();

        let header = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap_2()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(theme::edge())
            .child(div().text_base().font_weight(gpui::FontWeight::SEMIBOLD).child(detail.commit.title.clone()))
            .when(!detail.body.is_empty(), |el| {
                let expanded = self.git_view.body_expanded;
                let lines: Vec<&str> = detail.body.lines().collect();
                // Long lines are cut in the short view, so they can also hide text.
                let long = lines.len() > BODY_LINES || lines.iter().any(|l| l.chars().count() > 80);
                let shown = if expanded { lines.len() } else { BODY_LINES };
                let toggle = div()
                    .id("commit-body-toggle")
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_xs()
                    .text_color(theme::accent())
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.git_view.body_expanded = !this.git_view.body_expanded;
                        cx.notify();
                    }))
                    .child(if expanded { "Less" } else { "More" })
                    .child(if expanded { "▴" } else { "▾" });
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .id("commit-body")
                                .when(expanded, |el| el.max_h(px(160.0)).overflow_y_scroll())
                                .px_3()
                                .py_2()
                                .rounded_md()
                                .bg(theme::bar())
                                .font_family(theme::mono())
                                .text_xs()
                                .children(lines.iter().take(shown).map(|l| {
                                    div().when(!expanded, |el| el.truncate()).child(l.to_string())
                                })),
                        )
                        .when(long, |el| el.child(div().flex().justify_end().child(toggle))),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .text_xs()
                    .text_color(theme::fg_dim())
                    .child(detail.commit.author.clone())
                    .child(
                        div()
                            .id("copy-sha")
                            .font_family(theme::mono())
                            .cursor_pointer()
                            .hover(|s| s.text_color(theme::accent()))
                            .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(sha.clone())))
                            .child(format!("{short} ⧉")),
                    )
                    .child(div().flex_1())
                    .child(div().text_color(theme::status()).child(format!("+{adds}")))
                    .child(div().text_color(theme::danger()).child(format!("−{dels}"))),
            );

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(header)
            .child(
                body
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .w(px(files_width))
                            .flex_none()
                            .border_r_1()
                            .border_color(theme::edge())
                            .child(
                                div()
                                    .flex()
                                    .justify_center()
                                    .py_1p5()
                                    .text_xs()
                                    .text_color(theme::fg_muted())
                                    .border_b_1()
                                    .border_color(theme::edge())
                                    .child(format!("{count} changed file{}", if count == 1 { "" } else { "s" })),
                            )
                            .child(div().id("commit-files").flex().flex_col().flex_1().overflow_y_scroll().children(files)),
                    )
                    .child(self.git_divider(GitDivider::Files))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(self.render_diff_toolbar(&file_path, cx))
                            .child(self.render_diff(cx)),
                    ),
            )
            .into_any_element()
    }
}
