//! "Add issues": the open issues of the repository that the open project
//! does not hold yet. Type to filter, click issues to select them, then add
//! them at the end of the project in the order of the clicks.

use super::super::dashboard::view::label_chip;
use super::super::text_field::TextField;
use super::super::widgets::button;
use super::super::Superior;
use super::view::primary;
use crate::forge::dashboard::{self, Filter, Item, Kind};
use crate::forge::secrets;
use crate::gitdata::relative_time;
use crate::icons::icon;
use crate::projects::{ProjectIssue, MAX_ISSUES};
use crate::theme;
use crate::usage::now_ms;
use gpui::{div, prelude::*, px, AnyElement, Context, FocusHandle, FontWeight, KeyDownEvent, Window};

pub struct Picker {
    pub query: TextField,
    pub focus: FocusHandle,
    pub items: Vec<Item>,
    pub loading: bool,
    pub error: Option<String>,
    pub truncated: bool,
    /// Picked issues, in the order of the clicks.
    pub selected: Vec<u64>,
    request: u64,
}

impl Picker {
    /// Open issues that match the search text and are not in `taken`.
    fn visible(&self, taken: impl Fn(u64) -> bool) -> Vec<&Item> {
        let q = self.query.text.trim().to_lowercase();
        self.items
            .iter()
            .filter(|i| !taken(i.id))
            .filter(|i| {
                let labels: Vec<&str> = i.labels.iter().map(|l| l.name.as_str()).collect();
                q.is_empty() || format!("{} {} {} {}", i.title, i.reference(), i.author, labels.join(" ")).to_lowercase().contains(&q)
            })
            .collect()
    }
}

impl Superior {
    pub fn open_issue_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((integration, full_name)) = self.active_forge() else { return };
        let request = self.projects.picker.as_ref().map_or(0, |p| p.request) + 1;
        let focus = cx.focus_handle();
        window.focus(&focus);
        self.projects.picker = Some(Picker {
            query: TextField::default(),
            focus,
            items: Vec::new(),
            loading: true,
            error: None,
            truncated: false,
            selected: Vec::new(),
            request,
        });
        cx.notify();
        let filter = Filter { kind: Kind::Issue, open_only: true, mine: false };
        let task = cx.background_executor().spawn(async move {
            let token = secrets::load(&integration.id)
                .ok_or_else(|| "The token is missing in the keychain. Add the integration again.".to_string())?;
            dashboard::list(&integration, &token, &full_name, filter).map_err(|e| e.to_string())
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let Some(picker) = this.projects.picker.as_mut().filter(|p| p.request == request) else { return };
                picker.loading = false;
                match result {
                    Ok(list) => {
                        picker.items = list.items;
                        picker.truncated = list.truncated;
                    }
                    Err(err) => picker.error = Some(err),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn close_issue_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.projects.picker = None;
        window.focus(&self.focus);
        cx.notify();
    }

    fn picker_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picker) = self.projects.picker.as_mut() else { return };
        let k = &event.keystroke;
        if k.key == "escape" {
            self.close_issue_picker(window, cx);
        } else if k.key == "enter" {
            self.add_picked(window, cx);
        } else if !picker.query.key(k, || cx.read_from_clipboard().and_then(|c| c.text())) {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn toggle_pick(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(picker) = self.projects.picker.as_mut() {
            match picker.selected.iter().position(|s| *s == id) {
                Some(ix) => {
                    picker.selected.remove(ix);
                }
                None => picker.selected.push(id),
            }
        }
        cx.notify();
    }

    /// Add the picked issues to the open project and close the picker.
    fn add_picked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.open_project().map(|p| p.id.clone()) else { return };
        let Some(picker) = self.projects.picker.as_ref() else { return };
        let issues: Vec<ProjectIssue> = picker
            .selected
            .iter()
            .filter_map(|id| picker.items.iter().find(|i| i.id == *id))
            .map(ProjectIssue::from_item)
            .collect();
        if issues.is_empty() {
            return;
        }
        for issue in &issues {
            self.projects.missing.remove(&issue.id);
        }
        self.change_project(&project, |p| {
            for issue in issues {
                p.add_issue(issue);
            }
        }, cx);
        self.close_issue_picker(window, cx);
    }

    fn render_pick_row(&self, item: &Item, picked: Option<usize>, now: i64, cx: &mut Context<Self>) -> AnyElement {
        let id = item.id;
        let on = picked.is_some();
        let updated = item.updated_at.or(item.created_at).map(|t| relative_time(t, now));
        let meta = [Some(item.author.clone()).filter(|a| !a.is_empty()), updated.map(|u| format!("updated {u}"))]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
        div()
            .id(("pick-issue", id as usize))
            .flex()
            .items_center()
            .gap_3()
            .mx_2()
            .px_2()
            .py_1p5()
            .rounded_md()
            .cursor_pointer()
            .when(on, |el| el.bg(theme::accent_bg()))
            .when(!on, |el| el.hover(|s| s.bg(theme::hover())))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_pick(id, cx)))
            .child(
                div()
                    .flex_none()
                    .size(px(16.0))
                    .rounded_sm()
                    .border_1()
                    .border_color(if on { theme::accent() } else { theme::fg_muted() })
                    .when(on, |el| el.bg(theme::accent()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(gpui::white())
                    .children(picked.map(|n| (n + 1).to_string())),
            )
            .child(icon("issue", 15.0, theme::status()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap_2()
                            .min_w_0()
                            .child(div().flex_none().text_xs().font_family(theme::mono()).text_color(theme::fg_muted()).child(item.reference()))
                            .child(div().min_w_0().truncate().child(item.title.clone())),
                    )
                    .when(!meta.is_empty() || !item.labels.is_empty(), |el| {
                        el.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .min_w_0()
                                .overflow_hidden()
                                .children(item.labels.iter().take(3).map(label_chip))
                                .child(div().flex_none().text_xs().text_color(theme::fg_muted()).child(meta)),
                        )
                    }),
            )
            .children(item.comments.filter(|c| *c > 0).map(|c| div().flex_none().text_xs().text_color(theme::fg_muted()).child(format!("💬 {c}"))))
            .into_any_element()
    }

    /// The picker under the project header; `None` while it is closed.
    pub(super) fn render_issue_picker(&self, project: &str, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let picker = self.projects.picker.as_ref()?;
        let held = self.active_projects().iter().find(|p| p.id == project);
        let room = MAX_ISSUES.saturating_sub(held.map_or(0, |p| p.issues.len()));
        let visible = picker.visible(|id| held.is_some_and(|p| p.has(id)));
        let count = picker.selected.len();
        let status = if picker.loading {
            Some("Loading open issues…".to_string())
        } else if let Some(err) = &picker.error {
            Some(err.clone())
        } else if room == 0 {
            Some(format!("A project holds at most {MAX_ISSUES} issues."))
        } else if visible.is_empty() {
            Some(if picker.query.text.trim().is_empty() { "No open issues to add." } else { "No open issues match." }.to_string())
        } else {
            None
        };
        let now = now_ms() / 1000;
        let rows: Vec<AnyElement> = visible
            .iter()
            .filter(|_| room > 0)
            .map(|item| self.render_pick_row(item, picker.selected.iter().position(|s| *s == item.id), now, cx))
            .collect();
        let shown = if picker.truncated { format!("{} of 300+ open", visible.len()) } else { format!("{} open", visible.len()) };
        let too_many = count > room;
        Some(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .mx_5()
                .my_3()
                .max_h(px(460.0))
                .rounded_lg()
                .border_1()
                .border_color(theme::edge())
                .bg(theme::bar())
                .shadow_sm()
                .overflow_hidden()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .px_3()
                        .py_2p5()
                        .border_b_1()
                        .border_color(theme::edge())
                        .child(div().flex_none().font_weight(FontWeight::SEMIBOLD).child("Add issues"))
                        .child(
                            div()
                                .id("pick-search")
                                .flex_1()
                                .min_w_0()
                                .cursor_text()
                                .track_focus(&picker.focus)
                                .on_key_down(cx.listener(Self::picker_key))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if let Some(p) = &this.projects.picker {
                                        window.focus(&p.focus);
                                    }
                                    cx.notify();
                                }))
                                .child(picker.query.render_field("Search by title, #number, author or label", picker.focus.is_focused(window))),
                        )
                        .child(div().flex_none().text_xs().text_color(theme::fg_muted()).child(shown)),
                )
                .children(status.map(|text| {
                    let color = if picker.error.is_some() { theme::danger() } else { theme::fg_muted() };
                    div().px_4().py_4().text_sm().text_color(color).child(text)
                }))
                .child(div().id("pick-list").flex().flex_col().py_1().flex_1().min_h_0().overflow_y_scroll().children(rows))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .py_2()
                        .border_t_1()
                        .border_color(theme::edge())
                        .child(
                            div()
                                .flex_1()
                                .text_xs()
                                .text_color(if too_many { theme::danger() } else { theme::fg_muted() })
                                .child(if too_many {
                                    format!("{count} selected, but only {room} fit in the project.")
                                } else if count == 0 {
                                    "Click issues to select them. Enter adds them, Esc closes.".to_string()
                                } else {
                                    format!("{count} selected. They go to the end of the project in this order.")
                                }),
                        )
                        .child(button("pick-close", "Cancel").on_click(cx.listener(|this, _, window, cx| this.close_issue_picker(window, cx))))
                        .child(
                            primary("pick-add", if count == 0 { "Add".to_string() } else { format!("Add {count} issues") })
                                .when(count == 0, |el| el.opacity(0.5).cursor_default())
                                .on_click(cx.listener(|this, _, window, cx| this.add_picked(window, cx))),
                        ),
                )
                .into_any_element(),
        )
    }
}
