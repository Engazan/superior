//! Dashboard layout: header, Issues / Pull requests tabs, filters, the
//! item list and the selected item's detail.

use super::super::Superior;
use crate::forge::dashboard::{Item, ItemState, Kind, Label, Pipeline};
use crate::gitdata::relative_time;
use crate::icons::{forge_mark, icon};
use crate::theme;
use crate::usage::now_ms;
use gpui::{div, prelude::*, px, AnyElement, ClipboardItem, Context, Div, FontWeight, Hsla, KeyDownEvent, Window};

fn merged_color() -> Hsla {
    theme::c(0x8250df)
}

fn state_style(item: &Item) -> (&'static str, Hsla, &'static str) {
    match (item.kind, item.state) {
        (Kind::Issue, ItemState::Open) => ("issue", theme::status(), "Open"),
        (Kind::Issue, _) => ("issue-closed", merged_color(), "Closed"),
        (Kind::Merge, ItemState::Open) if item.draft => ("merge-open", theme::fg_muted(), "Draft"),
        (Kind::Merge, ItemState::Open) => ("merge-open", theme::status(), "Open"),
        (Kind::Merge, ItemState::Merged) => ("merge-merged", merged_color(), "Merged"),
        (Kind::Merge, ItemState::Closed) => ("merge-closed", theme::danger(), "Closed"),
    }
}

pub(in crate::ui) fn label_chip(label: &Label) -> Div {
    let color = label.color.map(theme::c).unwrap_or_else(theme::fg_muted);
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_1()
        .px_1p5()
        .rounded_full()
        .border_1()
        .border_color(Hsla { a: 0.5, ..color })
        .text_xs()
        .child(div().size(px(6.0)).rounded_full().bg(color))
        .child(label.name.clone())
}

fn flag(text: &'static str, color: Hsla) -> Div {
    div().flex_none().px_1p5().rounded_sm().text_xs().text_color(color).bg(Hsla { a: 0.12, ..color }).child(text)
}

fn flags(item: &Item) -> Vec<Div> {
    let mut out = Vec::new();
    if item.state != ItemState::Open {
        return out;
    }
    if item.draft {
        out.push(flag("Draft", theme::fg_muted()));
    }
    match item.pipeline {
        Some(Pipeline::Failed) => out.push(flag("Pipeline failed", theme::danger())),
        Some(Pipeline::Running) => out.push(flag("Pipeline running", theme::warn())),
        Some(Pipeline::Passed) => out.push(flag("Pipeline passed", theme::status())),
        None => {}
    }
    if item.conflicts == Some(true) {
        out.push(flag("Conflicts", theme::danger()));
    }
    out
}

fn segmented<const N: usize>(cx: &mut Context<Superior>, id: &'static str, options: [(&'static str, bool); N], on: fn(&mut super::Dashboard, usize)) -> Div {
    let buttons = options.into_iter().enumerate().map(|(ix, (label, active))| {
        div()
            .id((id, ix))
            .px_2p5()
            .py(px(3.0))
            .rounded_md()
            .text_xs()
            .cursor_pointer()
            .when(active, |el| el.bg(theme::panel()).text_color(theme::fg()).shadow_sm())
            .when(!active, |el| el.text_color(theme::fg_muted()).hover(|s| s.text_color(theme::fg())))
            .on_click(cx.listener(move |this, _, _, cx| this.set_dashboard_filter(|d| on(d, ix), cx)))
            .child(label)
    });
    div().flex().gap_0p5().p_0p5().rounded_md().bg(theme::hover()).children(buttons)
}

impl Superior {
    fn dashboard_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if k.key == "escape" {
            self.dashboard.query.text.clear();
        } else if !self.dashboard.query.key(k, || cx.read_from_clipboard().and_then(|c| c.text())) {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn render_item_row(&self, item: &Item, selected: bool, now: i64, cx: &mut Context<Self>) -> AnyElement {
        let waiting = item.state == ItemState::Open
            && self.dashboard.review_state(item.id) == Some(crate::forge::attention::ReviewState::Pending);
        let (glyph, color, _) = state_style(item);
        let id = item.id;
        let updated = item.updated_at.map(|t| relative_time(t, now)).unwrap_or_default();
        div()
            .id(("dash-item", id as usize))
            .flex()
            .items_start()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(theme::edge())
            .cursor_pointer()
            .when(selected, |el| el.bg(theme::hover()))
            .hover(|s| s.bg(theme::hover()))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.dashboard.selected = Some(id);
                cx.notify();
            }))
            .child(div().pt(px(2.0)).child(icon(glyph, 15.0, color)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(div().truncate().font_weight(FontWeight::MEDIUM).child(item.title.clone()))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_1p5()
                            .text_xs()
                            .text_color(theme::fg_muted())
                            .when(waiting, |el| el.child(flag("Waiting for your review", theme::warn())))
                            .children(flags(item))
                            .child(div().font_family(theme::mono()).child(item.reference()))
                            .child(updated)
                            .when(!item.author.is_empty(), |el| el.child(format!("by {}", item.author)))
                            .children(item.labels.iter().take(4).map(label_chip)),
                    ),
            )
            .children(item.comments.filter(|c| *c > 0).map(|c| div().flex_none().text_xs().text_color(theme::fg_muted()).child(format!("💬 {c}"))))
            .into_any_element()
    }

    fn render_item_detail(&self, item: Option<&Item>, now: i64) -> AnyElement {
        let Some(item) = item else {
            return div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme::fg_muted())
                .child("Select an item.")
                .into_any_element();
        };
        let (glyph, color, state) = state_style(item);
        let url = item.url.clone();
        let copy = item.url.clone();
        let meta = |label: &'static str, value: String| {
            div()
                .flex()
                .gap_2()
                .text_xs()
                .child(div().w(px(84.0)).flex_none().text_color(theme::fg_muted()).child(label))
                .child(div().flex_1().min_w_0().child(value))
        };
        let opened = match (item.author.is_empty(), item.created_at) {
            (false, Some(t)) => format!("{} · {}", item.author, relative_time(t, now)),
            (false, None) => item.author.clone(),
            (true, Some(t)) => relative_time(t, now),
            (true, None) => "—".into(),
        };
        let body = if item.body.trim().is_empty() { "No description.".to_string() } else { item.body.clone() };
        div()
            .id("dash-detail")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_4()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .px_2()
                            .py_0p5()
                            .rounded_full()
                            .text_xs()
                            .text_color(color)
                            .bg(Hsla { a: 0.14, ..color })
                            .child(icon(glyph, 12.0, color))
                            .child(state),
                    )
                    .child(div().text_xs().font_family(theme::mono()).text_color(theme::fg_muted()).child(item.reference()))
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("dash-copy")
                            .px_2()
                            .py_0p5()
                            .rounded_md()
                            .text_xs()
                            .cursor_pointer()
                            .text_color(theme::fg_dim())
                            .hover(|s| s.bg(theme::hover()))
                            .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy.clone())))
                            .child("Copy link"),
                    )
                    .child(
                        div()
                            .id("dash-open")
                            .flex()
                            .items_center()
                            .gap_1()
                            .px_2()
                            .py_0p5()
                            .rounded_md()
                            .text_xs()
                            .cursor_pointer()
                            .border_1()
                            .border_color(theme::edge())
                            .hover(|s| s.bg(theme::hover()))
                            .on_click(move |_, _, cx| cx.open_url(&url))
                            .child(icon("external", 12.0, theme::fg_dim()))
                            .child("Open in browser"),
                    ),
            )
            .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(item.title.clone()))
            .when(!flags(item).is_empty(), |el| el.child(div().flex().flex_wrap().gap_1().children(flags(item))))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .py_2()
                    .border_t_1()
                    .border_b_1()
                    .border_color(theme::edge())
                    .child(meta("Opened by", opened))
                    .when_some(item.updated_at, |el, t| el.child(meta("Updated", relative_time(t, now))))
                    .when(item.kind == Kind::Merge, |el| {
                        let source = item.source_branch.clone().unwrap_or_else(|| "?".into());
                        let target = item.target_branch.clone().unwrap_or_else(|| "?".into());
                        el.child(meta("Branches", format!("{source} → {target}")))
                    })
                    .child(meta("Assignees", if item.assignees.is_empty() { "—".into() } else { item.assignees.join(", ") }))
                    .when(!item.labels.is_empty(), |el| {
                        el.child(
                            div()
                                .flex()
                                .gap_2()
                                .text_xs()
                                .child(div().w(px(84.0)).flex_none().text_color(theme::fg_muted()).child("Labels"))
                                .child(div().flex().flex_wrap().gap_1().children(item.labels.iter().map(label_chip))),
                        )
                    }),
            )
            .child(div().flex().flex_col().gap_0p5().text_sm().children(body.lines().map(|l| div().child(l.to_string()))))
            .into_any_element()
    }

    pub(in crate::ui) fn render_dashboard(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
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
        let d = &self.dashboard;
        let (namespace, name) = full_name.rsplit_once('/').unwrap_or(("", full_name.as_str()));
        let status = if d.loading {
            "Loading…".to_string()
        } else if let Some(err) = &d.error {
            err.clone()
        } else {
            d.loaded_at.map(|t| format!("Updated {}", relative_time(t, now))).unwrap_or_default()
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
            .child(forge_mark(integration.forge, 18.0, theme::fg()))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap_1()
                    .min_w_0()
                    .child(div().text_color(theme::fg_muted()).child(if namespace.is_empty() { String::new() } else { format!("{namespace} /") }))
                    .child(div().text_base().font_weight(FontWeight::SEMIBOLD).child(name.to_string())),
            )
            .child(div().flex_1())
            .child(div().text_xs().truncate().text_color(if d.error.is_some() { theme::danger() } else { theme::fg_muted() }).child(status))
            .child(
                div()
                    .id("dash-refresh")
                    .px_2()
                    .py_0p5()
                    .rounded_md()
                    .cursor_pointer()
                    .text_color(if d.loading { theme::accent() } else { theme::fg_muted() })
                    .hover(|s| s.bg(theme::hover()))
                    .on_click(cx.listener(|this, _, _, cx| this.load_dashboard(true, cx)))
                    .child("↻"),
            );

        let tab = |id: &'static str, glyph: &'static str, label: &'static str, kind: Kind, count: Option<usize>| {
            let active = d.kind == kind;
            div()
                .id(id)
                .flex()
                .items_center()
                .gap_1p5()
                .px_3()
                .py_2()
                .cursor_pointer()
                .border_b_2()
                .border_color(if active { theme::accent() } else { gpui::transparent_black() })
                .text_color(if active { theme::fg() } else { theme::fg_dim() })
                .hover(|s| s.text_color(theme::fg()))
                .child(icon(glyph, 14.0, if active { theme::fg() } else { theme::fg_muted() }))
                .child(label)
                .children(count.map(|c| div().px_1p5().rounded_full().text_xs().bg(theme::hover()).child(c.to_string())))
        };
        let count = (!d.loading || !d.items.is_empty()).then(|| d.open_count());
        let tabs = div()
            .flex()
            .flex_none()
            .px_2()
            .border_b_1()
            .border_color(theme::edge())
            .child(
                tab("dash-tab-issues", "issue", "Issues", Kind::Issue, count.filter(|_| d.kind == Kind::Issue))
                    .on_click(cx.listener(|this, _, _, cx| this.set_dashboard_filter(|d| d.kind = Kind::Issue, cx))),
            )
            .child(
                tab("dash-tab-merges", "merge-open", integration.forge.merge_label(), Kind::Merge, count.filter(|_| d.kind == Kind::Merge))
                    .on_click(cx.listener(|this, _, _, cx| this.set_dashboard_filter(|d| d.kind = Kind::Merge, cx))),
            );

        let search_focused = d.query_focus.is_focused(window);
        let toolbar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(theme::edge())
            .child(
                div()
                    .id("dash-search")
                    .flex_1()
                    .min_w_0()
                    .cursor_text()
                    .track_focus(&d.query_focus)
                    .on_key_down(cx.listener(Self::dashboard_key))
                    .on_click(cx.listener(|this, _, window, cx| {
                        window.focus(&this.dashboard.query_focus);
                        cx.notify();
                    }))
                    .child(d.query.render_field("Search title, author, label, branch…", search_focused)),
            )
            .child(segmented(cx, "dash-who", [("Mine", d.mine), ("Everyone", !d.mine)], |d, ix| d.mine = ix == 0))
            .child(segmented(cx, "dash-state", [("Open", d.open_only), ("All", !d.open_only)], |d, ix| d.open_only = ix == 0));

        let d = &self.dashboard;
        let visible: Vec<Item> = d.visible().into_iter().cloned().collect();
        let selected = d.selected_item().cloned();
        let truncated = d.truncated && d.view == super::DashView::Items;
        let loading = if d.view == super::DashView::Items { d.loading } else { d.summary_loading };
        let empty = visible.is_empty() && !loading;
        // Groups: waiting for review first, then open, then closed.
        let waiting = |i: &Item| d.review_state(i.id) == Some(crate::forge::attention::ReviewState::Pending);
        let (pending, rest): (Vec<Item>, Vec<Item>) =
            visible.into_iter().partition(|i| d.kind == Kind::Merge && d.view != super::DashView::Blocked && waiting(i));
        let (open, closed): (Vec<Item>, Vec<Item>) = rest.into_iter().partition(|i| i.state == ItemState::Open);
        let open_label = match d.view {
            super::DashView::Blocked => "Blocked",
            _ if !pending.is_empty() => "Other",
            _ => "Open",
        };
        let group = |label: &'static str, n: usize| {
            div()
                .flex()
                .gap_2()
                .px_3()
                .py_1()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::fg_muted())
                .bg(theme::bar())
                .border_b_1()
                .border_color(theme::edge())
                .child(label)
                .child(n.to_string())
        };
        let mut list: Vec<AnyElement> = Vec::new();
        if truncated {
            list.push(div().px_3().py_1().text_xs().text_color(theme::fg_muted()).child("Showing the first 300 items.").into_any_element());
        }
        if empty {
            let text = match self.dashboard.view {
                super::DashView::Reviews => "No open review requests for this account.",
                super::DashView::Blocked => "None of your open changes is blocked.",
                super::DashView::Items => "Nothing here.",
            };
            list.push(div().p_6().flex().justify_center().text_color(theme::fg_muted()).child(text).into_any_element());
        }
        for (label, items) in [("Waiting for your review", &pending), (open_label, &open), ("Closed", &closed)] {
            if items.is_empty() {
                continue;
            }
            list.push(group(label, items.len()).into_any_element());
            for item in items {
                let is_selected = selected.as_ref().is_some_and(|s| s.id == item.id);
                list.push(self.render_item_row(item, is_selected, now, cx));
            }
        }
        let detail = self.render_item_detail(selected.as_ref(), now);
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
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .border_r_1()
                            .border_color(theme::edge())
                            .child(self.render_tiles(cx))
                            .child(tabs)
                            .child(toolbar)
                            .child(div().id("dash-list").flex().flex_col().flex_1().overflow_y_scroll().children(list)),
                    )
                    .child(div().flex().flex_col().w(px(440.0)).flex_none().child(detail)),
            )
            .into_any_element()
    }
}
