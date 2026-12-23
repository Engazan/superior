//! Export and import of a project's issues as numbers separated by commas,
//! for example `12, 15, 7`. Export copies them; import adds the issues that
//! the forge finds, in the given order.

use super::super::text_field::TextField;
use super::super::widgets::button;
use super::super::Superior;
use crate::forge::dashboard;
use crate::forge::secrets;
use crate::projects::{export_ids, parse_ids, ProjectIssue};
use crate::theme;
use gpui::{div, prelude::*, AnyElement, ClipboardItem, Context, FocusHandle, FontWeight, KeyDownEvent, Window};

pub struct ImportForm {
    pub text: TextField,
    pub focus: FocusHandle,
    pub busy: bool,
    pub error: Option<String>,
    /// The result of the last import.
    pub done: Option<String>,
}

impl Superior {
    pub fn export_project(&mut self, project: &str, cx: &mut Context<Self>) {
        let Some(p) = self.active_projects().iter().find(|p| p.id == project) else { return };
        let ids = export_ids(p);
        let count = p.issues.len();
        cx.write_to_clipboard(ClipboardItem::new_string(ids));
        self.projects.exported = Some(format!("Copied {count} issue numbers."));
        cx.notify();
    }

    pub fn toggle_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.projects.import.take().is_some() {
            window.focus(&self.focus, cx);
        } else {
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            self.projects.import = Some(ImportForm { text: TextField::default(), focus, busy: false, error: None, done: None });
        }
        cx.notify();
    }

    fn import_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.projects.import.as_mut() else { return };
        let k = &event.keystroke;
        if k.key == "escape" {
            self.toggle_import(window, cx);
        } else if k.key == "enter" {
            self.import_issues(cx);
        } else if form.text.key(k, cx) {
            form.error = None;
        } else {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// Read the typed issues from the forge and add them to the open project.
    fn import_issues(&mut self, cx: &mut Context<Self>) {
        let Some(project) = self.open_project().map(|p| p.id.clone()) else { return };
        let Some((integration, repo)) = self.active_forge() else { return };
        let Some(form) = self.projects.import.as_mut().filter(|f| !f.busy) else { return };
        let ids = match parse_ids(&form.text.text) {
            Ok(ids) => ids,
            Err(err) => {
                form.error = Some(err);
                cx.notify();
                return;
            }
        };
        form.busy = true;
        form.error = None;
        form.done = None;
        cx.notify();
        let wanted = ids.clone();
        let task = cx.background_executor().spawn(async move {
            let token = secrets::load(&integration.id)
                .ok_or_else(|| "The token is missing in the keychain. Add the integration again.".to_string())?;
            dashboard::issues_by_id(&integration, &token, &repo, &wanted).map_err(|e| e.to_string())
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let items = match result {
                    Ok(items) => items,
                    Err(err) => {
                        if let Some(form) = this.projects.import.as_mut() {
                            form.busy = false;
                            form.error = Some(err);
                        }
                        cx.notify();
                        return;
                    }
                };
                let (mut added, mut held) = (0, 0);
                let mut missing = Vec::new();
                this.change_project(&project, |p| {
                    for id in &ids {
                        if p.has(*id) {
                            held += 1;
                            continue;
                        }
                        match items.iter().find(|i| i.id == *id) {
                            Some(item) if p.add_issue(ProjectIssue::from_item(item)) => added += 1,
                            Some(_) => {}
                            None => missing.push(format!("#{id}")),
                        }
                    }
                }, cx);
                for id in &ids {
                    if items.iter().any(|i| i.id == *id) {
                        this.projects.missing.remove(id);
                    }
                }
                let skipped = ids.len() - added - held - missing.len();
                let mut done = format!("Added {added} issues.");
                if held > 0 {
                    done.push_str(&format!(" {held} were in the project."));
                }
                if skipped > 0 {
                    done.push_str(&format!(" {skipped} did not fit: the project is full."));
                }
                if !missing.is_empty() {
                    done.push_str(&format!(" Not found: {}.", missing.join(", ")));
                }
                if let Some(form) = this.projects.import.as_mut() {
                    form.busy = false;
                    form.text.text.clear();
                    form.done = Some(done);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The import field under the project header; `None` while it is closed.
    pub(super) fn render_import(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.projects.import.as_ref()?;
        let (status, color) = match (&form.error, &form.done) {
            _ if form.busy => (Some("Reading the issues…".to_string()), theme::fg_muted()),
            (Some(err), _) => (Some(err.clone()), theme::danger()),
            (None, Some(done)) => (Some(done.clone()), theme::fg_muted()),
            (None, None) => (Some("Issue numbers separated by commas, then Enter.".to_string()), theme::fg_muted()),
        };
        Some(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .gap_1p5()
                .px_3()
                .py_2p5()
                .rounded_xl()
                .border_1()
                .border_color(theme::edge())
                .bg(theme::bar())
                .shadow_sm()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child("Import issues"))
                        .child(
                            div()
                                .id("import-ids")
                                .flex_1()
                                .min_w_0()
                                .cursor_text()
                                .track_focus(&form.focus)
                                .on_key_down(cx.listener(Self::import_key))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if let Some(f) = &this.projects.import {
                                        window.focus(&f.focus, cx);
                                    }
                                    cx.notify();
                                }))
                                .child(form.text.render_field("12, 15, 7", form.focus.is_focused(window))),
                        )
                        .child(button("import-run", "Import").on_click(cx.listener(|this, _, _, cx| this.import_issues(cx))))
                        .child(button("import-close", "Done").on_click(cx.listener(|this, _, window, cx| this.toggle_import(window, cx)))),
                )
                .children(status.map(|text| div().text_xs().text_color(color).child(text)))
                .into_any_element(),
        )
    }
}
