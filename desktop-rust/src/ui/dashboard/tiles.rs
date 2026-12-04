//! "Needs your attention" tiles above the dashboard tabs: review requests,
//! assigned changes that are blocked, and open issues assigned to the user.

use super::{Dashboard, Superior};
use crate::forge::attention::{self, ReviewState};
use crate::forge::dashboard::{Item, Kind};
use crate::forge::secrets;
use crate::theme;
use gpui::{div, prelude::*, AnyElement, Context, FontWeight, Hsla};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DashView {
    /// The list of the tabs and filters.
    Items,
    /// Open changes that wait for the user's review.
    Reviews,
    /// The user's open changes with conflicts or a failed pipeline.
    Blocked,
}

impl Dashboard {
    /// Items of the current view, before the search filter.
    pub(super) fn source(&self) -> Vec<&Item> {
        match (self.view, &self.summary) {
            (DashView::Reviews, Some(s)) => s.reviews.iter().map(|(i, _)| i).collect(),
            (DashView::Blocked, Some(s)) => s.blocked(),
            (DashView::Items, _) => self.items.iter().collect(),
            _ => Vec::new(),
        }
    }

    pub fn review_state(&self, id: u64) -> Option<ReviewState> {
        self.summary.as_ref().and_then(|s| s.review_state(id))
    }
}

impl Superior {
    /// Read the three tile lists for the active workspace.
    pub(super) fn load_summary(&mut self, cx: &mut Context<Self>) {
        let Some((integration, full_name)) = self.active_forge() else { return };
        let Some(ws) = self.state.active_workspace.clone() else { return };
        let d = &mut self.dashboard;
        if d.summary_for.as_deref() != Some(ws.as_str()) {
            d.summary = None;
        }
        d.summary_for = Some(ws);
        d.summary_request += 1;
        let request = d.summary_request;
        d.summary_loading = true;
        d.summary_error = None;
        let task = cx.background_executor().spawn(async move {
            let token = secrets::load(&integration.id).ok_or_else(|| "The token is missing in the keychain.".to_string())?;
            attention::summary(&integration, &token, &full_name).map_err(|e| e.to_string())
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let d = &mut this.dashboard;
                if d.summary_request != request {
                    return;
                }
                d.summary_loading = false;
                match result {
                    Ok(summary) => d.summary = Some(summary),
                    Err(err) => d.summary_error = Some(err),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn show_tile(&mut self, view: DashView, cx: &mut Context<Self>) {
        let d = &mut self.dashboard;
        d.query.text.clear();
        d.selected = None;
        if view == DashView::Items {
            // Open issues assigned to the user: the normal list with filters.
            return self.set_dashboard_filter(
                |d| {
                    d.kind = Kind::Issue;
                    d.mine = true;
                    d.open_only = true;
                },
                cx,
            );
        }
        d.view = if d.view == view { DashView::Items } else { view };
        d.kind = Kind::Merge;
        self.load_dashboard(false, cx);
        cx.notify();
    }

    pub(super) fn render_tiles(&self, cx: &mut Context<Self>) -> AnyElement {
        let d = &self.dashboard;
        let s = d.summary.as_ref();
        let reviews = s.map(|s| {
            let n = s.pending_reviews();
            if s.reviews_incomplete { format!("{n}+") } else { n.to_string() }
        });
        let blocked = s.and_then(|s| {
            let n = s.blocked().len();
            match (s.blockers_unknown(), n) {
                (true, 0) => None,
                (true, n) => Some(format!("{n}+")),
                (false, n) => Some(n.to_string()),
            }
        });
        let issues = s.map(|s| format!("{}{}", s.issues.items.len(), if s.issues.truncated { "+" } else { "" }));
        let pending = s.is_some_and(|s| s.pending_reviews() > 0);
        let any_blocked = s.is_some_and(|s| !s.blocked().is_empty());
        let issues_active = d.view == DashView::Items && d.kind == Kind::Issue && d.mine && d.open_only;
        let tile = |id: &'static str, count: Option<String>, label: &'static str, tone: Option<Hsla>, active: bool| {
            let zero = count.as_deref().is_none_or(|c| c == "0");
            let fg = tone.unwrap_or_else(theme::fg);
            div()
                .id(id)
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .px_3()
                .py_2()
                .rounded_lg()
                .border_1()
                .cursor_pointer()
                .border_color(match (active, tone) {
                    (true, Some(c)) => c,
                    (true, None) => theme::accent(),
                    (false, Some(c)) => Hsla { a: 0.4, ..c },
                    (false, None) => theme::edge(),
                })
                .bg(tone.map(|c| Hsla { a: 0.08, ..c }).unwrap_or_else(theme::panel))
                .hover(|st| st.bg(theme::hover()))
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if zero && tone.is_none() { theme::fg_muted() } else { fg })
                        .child(count.unwrap_or_else(|| if d.summary_loading { "…".into() } else { "–".into() })),
                )
                .child(div().truncate().text_xs().text_color(tone.unwrap_or_else(theme::fg_dim)).child(label))
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap_1()
            .px_3()
            .pt_3()
            .pb_2()
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        tile("tile-reviews", reviews, "Waiting for your review", pending.then(theme::warn), d.view == DashView::Reviews)
                            .on_click(cx.listener(|this, _, _, cx| this.show_tile(DashView::Reviews, cx))),
                    )
                    .child(
                        tile("tile-blocked", blocked, "Assigned changes blocked", any_blocked.then(theme::danger), d.view == DashView::Blocked)
                            .on_click(cx.listener(|this, _, _, cx| this.show_tile(DashView::Blocked, cx))),
                    )
                    .child(
                        tile("tile-issues", issues, "Open issues assigned to you", None, issues_active)
                            .on_click(cx.listener(|this, _, _, cx| this.show_tile(DashView::Items, cx))),
                    ),
            )
            .children(d.summary_error.clone().map(|e| div().text_xs().text_color(theme::danger()).child(e)))
            .children(match (d.view, s) {
                (DashView::Reviews, Some(s)) if s.reviews_incomplete => {
                    Some(div().text_xs().text_color(theme::fg_muted()).child("The integration could not confirm every review request."))
                }
                (DashView::Blocked, Some(s)) if s.blockers_unknown() => {
                    Some(div().text_xs().text_color(theme::fg_muted()).child("The integration reports only some merge blockers."))
                }
                _ => None,
            })
            .into_any_element()
    }
}
