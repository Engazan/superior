//! The Agents side module: every agent of the visible workspaces, grouped by
//! state (needs you, done, working, idle). A click opens the agent in peek.

use super::{widgets::Tooltip, Superior};
use crate::{agents::Provider, icons::provider_icon, terminal::Activity, theme};
use gpui::{div, prelude::*, AnyElement, Context, FontWeight, SharedString};

struct Row {
    uuid: String,
    provider: Provider,
    title: SharedString,
    detail: Option<SharedString>,
    location: String,
    activity: Activity,
}

const SECTIONS: [(Activity, &str); 4] = [
    (Activity::Waiting, "Needs you"),
    (Activity::Done, "Done"),
    (Activity::Working, "Working"),
    (Activity::Idle, "Idle"),
];

impl Superior {
    /// Agents that wait for the user, for the module's count.
    pub(super) fn waiting_count(&self, cx: &gpui::App) -> usize {
        self.agent_rows(cx).iter().filter(|r| r.activity == Activity::Waiting).count()
    }

    fn agent_rows(&self, cx: &gpui::App) -> Vec<Row> {
        let mut rows = Vec::new();
        for ws in self.state.visible_ids().iter().filter_map(|id| self.state.workspace(id)) {
            let targets = std::iter::once((None, ws.name.clone()))
                .chain(ws.worktrees.iter().map(|wt| (Some(wt.id.clone()), format!("{} · {}", ws.name, wt.branch))));
            for (worktree, location) in targets {
                let target = crate::state::Target { workspace: ws.id.clone(), worktree };
                let Some(panes) = self.panes.get(&target) else { continue };
                for s in &panes.sessions {
                    let Some(provider) = s.provider.filter(|_| !s.offline) else { continue };
                    let activity = s.activity(cx);
                    if activity == Activity::Exited {
                        continue;
                    }
                    let (title, detail) = s.titles(&s.term.read(cx).title);
                    let location = match self.agent_team.get(&s.uuid).and_then(|(_, role)| role.clone()) {
                        Some(role) => format!("{location} · {role}"),
                        None => location.clone(),
                    };
                    rows.push(Row { uuid: s.uuid.clone(), provider, title, detail, location, activity });
                }
            }
        }
        rows
    }

    /// The module body: a section per state, with the agents in it.
    pub(super) fn render_waiting_list(&self, cx: &Context<Self>) -> AnyElement {
        let rows = self.agent_rows(cx);
        let empty = rows.is_empty();
        let mut list = div().id("agents-module-list").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().px_1().pb_1();
        for (state, label) in SECTIONS {
            let section: Vec<&Row> = rows.iter().filter(|r| r.activity == state).collect();
            if section.is_empty() {
                continue;
            }
            let (color, _) = super::sidebar::activity_style(state);
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .px_2()
                    .pt_2()
                    .pb_1()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::fg_muted())
                    .child(div().size_1p5().rounded_full().bg(color))
                    .child(label)
                    .child(div().text_color(theme::fg_muted()).child(section.len().to_string())),
            );
            for row in section {
                let uuid = row.uuid.clone();
                list = list.child(
                    div()
                        .id(SharedString::from(format!("agent-row-{}", row.uuid)))
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_2()
                        .rounded_md()
                        .px_2()
                        .py_1p5()
                        .cursor_pointer()
                        .hover(|style| style.bg(theme::hover()))
                        .when(state == Activity::Waiting, |el| el.bg(theme::accent_bg()))
                        .tooltip(Tooltip::text(format!(
                            "{}\n{}",
                            row.detail.clone().unwrap_or_else(|| row.title.clone()),
                            row.location
                        )))
                        .on_click(cx.listener(move |this, _, window, cx| this.open_peek(&uuid, window, cx)))
                        .child(provider_icon(row.provider, 14.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().truncate().child(row.title.clone()))
                                .child(div().truncate().text_xs().text_color(theme::fg_muted()).child(row.location.clone())),
                        ),
                );
            }
        }
        if empty {
            list = list.child(div().px_2().py_2().text_xs().text_color(theme::fg_muted()).child("No agents run."));
        }
        list.into_any_element()
    }
}
