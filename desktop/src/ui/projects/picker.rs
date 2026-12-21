//! "Add issues": the open issues of the repository that the open project
//! does not hold yet. Type to filter; a click adds the issue at the end.

use super::super::text_field::TextField;
use super::super::Superior;
use crate::forge::dashboard::{self, Filter, Item, Kind};
use crate::forge::secrets;
use crate::projects::{ProjectIssue, MAX_ISSUES};
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, FocusHandle, FontWeight, KeyDownEvent, Window};

pub struct Picker {
    pub query: TextField,
    pub focus: FocusHandle,
    pub items: Vec<Item>,
    pub loading: bool,
    pub error: Option<String>,
    pub truncated: bool,
    request: u64,
}

impl Picker {
    /// Open issues that match the search text and are not in `taken`.
    fn visible(&self, taken: impl Fn(u64) -> bool) -> Vec<&Item> {
        let q = self.query.text.trim().to_lowercase();
        self.items
            .iter()
            .filter(|i| !taken(i.id))
            .filter(|i| q.is_empty() || format!("{} {} {}", i.title, i.reference(), i.author).to_lowercase().contains(&q))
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
        } else if !picker.query.key(k, || cx.read_from_clipboard().and_then(|c| c.text())) {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn add_issue(&mut self, project: &str, item: &Item, cx: &mut Context<Self>) {
        let issue = ProjectIssue::from_item(item);
        self.projects.missing.remove(&issue.id);
        self.change_project(project, |p| {
            p.add_issue(issue);
        }, cx);
    }

    /// The picker under the project header; `None` while it is closed.
    pub(super) fn render_issue_picker(&self, project: &str, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let picker = self.projects.picker.as_ref()?;
        let held = self.active_projects().iter().find(|p| p.id == project);
        let full = held.is_some_and(|p| p.issues.len() >= MAX_ISSUES);
        let visible = picker.visible(|id| held.is_some_and(|p| p.has(id)));
        let status = if picker.loading {
            Some("Loading open issues…".to_string())
        } else if let Some(err) = &picker.error {
            Some(err.clone())
        } else if full {
            Some(format!("A project holds at most {MAX_ISSUES} issues."))
        } else if visible.is_empty() {
            Some("No open issues to add.".to_string())
        } else {
            picker.truncated.then(|| "Showing the first 300 open issues.".to_string())
        };
        let rows = visible.into_iter().filter(|_| !full).map(|item| {
            let item = item.clone();
            let (reference, title) = (item.reference(), item.title.clone());
            let project = project.to_string();
            div()
                .id(("pick-issue", item.id as usize))
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py_1p5()
                .cursor_pointer()
                .hover(|s| s.bg(theme::hover()))
                .on_click(cx.listener(move |this, _, _, cx| this.add_issue(&project, &item, cx)))
                .child(div().w(px(52.0)).flex_none().text_xs().font_family(theme::mono()).text_color(theme::fg_muted()).child(reference))
                .child(div().flex_1().min_w_0().truncate().child(title))
                .child(div().flex_none().text_xs().text_color(theme::accent()).child("Add"))
        });
        Some(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .max_h(px(320.0))
                .border_b_1()
                .border_color(theme::edge())
                .bg(theme::bar())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .py_2()
                        .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child("Add issues"))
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
                                .child(picker.query.render_field("Search open issues…", picker.focus.is_focused(window))),
                        )
                        .child(
                            super::super::widgets::button("pick-close", "Done")
                                .on_click(cx.listener(|this, _, window, cx| this.close_issue_picker(window, cx))),
                        ),
                )
                .children(status.map(|text| {
                    let color = if picker.error.is_some() { theme::danger() } else { theme::fg_muted() };
                    div().px_3().pb_2().text_xs().text_color(color).child(text)
                }))
                .child(div().id("pick-list").flex().flex_col().overflow_y_scroll().children(rows))
                .into_any_element(),
        )
    }
}
