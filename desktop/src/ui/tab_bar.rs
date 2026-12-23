//! Tab bar above the panes of a target: click to switch, double-click to
//! rename, right-click for the menu (colour, move), × or middle click to
//! close, + for a new tab. Drag a tab to sort it. Drop a pane header on a
//! tab to move the pane there, or on + to give it a tab of its own.

use super::panes_view::{DragPreview, DraggedPane};
use super::tabs::TabColor;
use super::widgets::Tooltip;
use super::Superior;
use crate::state::Target;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, MouseButton, SharedString};

/// Drag payload for sorting tabs.
#[derive(Clone)]
pub struct DraggedTab {
    pub id: u64,
    pub label: SharedString,
}

struct TabView {
    id: u64,
    label: SharedString,
    color: Option<TabColor>,
    active: bool,
    activity: Option<crate::terminal::Activity>,
    panes: usize,
}

impl Superior {
    /// Turn tabs on or off. Off puts the panes of all tabs into one tab.
    pub fn set_tabs_enabled(&mut self, on: bool, cx: &mut Context<Self>) {
        self.state.settings.tabs_enabled = on;
        if !on {
            let next_id = &mut self.next_id;
            for panes in self.panes.values_mut() {
                panes.merge_tabs(|| {
                    *next_id += 1;
                    *next_id
                });
            }
            self.tab_rename = None;
            self.tab_menu = None;
            self.save_terminals();
        }
        self.save();
        cx.notify();
    }

    pub(super) fn render_tab_bar(&mut self, target: &Target, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.state.settings.tabs_enabled {
            return None;
        }
        let panes = self.panes.get(target)?;
        if panes.tabs.is_empty() {
            return None;
        }
        let tabs: Vec<TabView> = panes
            .tabs
            .iter()
            .enumerate()
            .map(|(ix, tab)| TabView {
                id: tab.id,
                label: self.tab_label(target, tab.id, cx).into(),
                color: tab.color,
                active: ix == panes.active_tab,
                activity: panes.tab_activity(tab, cx),
                panes: tab.ids().len(),
            })
            .collect();
        let several = tabs.len() > 1;
        let items: Vec<AnyElement> = tabs.into_iter().enumerate().map(|(ix, tab)| self.render_tab(target, ix, tab, several, cx)).collect();

        let end_target = target.clone();
        let new_tab = div()
            .id("tab-new")
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .w(px(28.0))
            .h_full()
            .text_color(theme::fg_muted())
            .cursor_pointer()
            .hover(|s| s.bg(theme::hover()).text_color(theme::fg()))
            .drag_over::<DraggedPane>(|s, _, _, _| s.bg(theme::accent_bg()))
            .tooltip(Tooltip::text(match self.key_hint("new-tab") { k if k.is_empty() => "New tab".to_string(), k => format!("New tab ({k})") }))
            .on_click(cx.listener(|this, _, window, cx| this.new_tab(window, cx)))
            .on_drop(cx.listener(|this, dragged: &DraggedPane, window, cx| {
                this.drop_hint = None;
                if let Some(target) = this.state.active_target() {
                    this.move_pane_to_tab(&target, dragged.id, None, window, cx);
                }
            }))
            .on_drop(cx.listener(move |this, dragged: &DraggedTab, _, cx| this.move_tab(&end_target, dragged.id, usize::MAX, cx)))
            .child("+");

        Some(
            div()
                .id("tab-bar")
                .flex()
                .flex_none()
                .h(px(30.0))
                .bg(theme::bar_fill())
                .border_b_1()
                .border_color(theme::edge())
                .text_xs()
                .child(div().id("tab-strip").flex().flex_shrink_1().min_w_0().overflow_x_scroll().children(items))
                .child(new_tab)
                .into_any_element(),
        )
    }

    fn render_tab(&mut self, target: &Target, ix: usize, tab: TabView, several: bool, cx: &mut Context<Self>) -> AnyElement {
        let TabView { id, label, color, active, activity, panes } = tab;
        let confirming = self.confirm_close == Some(id);
        let renaming = self.tab_rename.as_ref().filter(|r| r.tab == id && &r.target == target);
        let group: SharedString = format!("tab-{id}").into();

        let title = match renaming {
            Some(rename) => {
                let caret = div().flex_none().w(px(1.5)).h(px(14.0)).bg(theme::accent());
                div()
                    .id(("tab-rename", id))
                    .flex()
                    .items_center()
                    .min_w(px(60.0))
                    .px_1()
                    .rounded_sm()
                    .border_1()
                    .border_color(theme::accent())
                    .track_focus(&rename.focus)
                    .on_key_down(cx.listener(Self::tab_rename_key))
                    .on_mouse_down_out(cx.listener(|this, _, window, cx| this.commit_tab_rename(window, cx)))
                    .child(div().truncate().child(rename.field.text.clone()))
                    .child(caret)
                    .into_any_element()
            }
            None => div().max_w(px(200.0)).truncate().child(label.clone()).into_any_element(),
        };

        let dot = activity.map(|a| {
            let (color, tip) = super::sidebar::activity_style(a);
            div()
                .id(("tab-activity", id))
                .flex_none()
                .size(px(7.0))
                .rounded_full()
                .bg(color)
                .tooltip(Tooltip::text(tip))
        });

        let close_target = target.clone();
        let close = div()
            .id(("tab-close", id))
            .flex_none()
            .px_1()
            .rounded_sm()
            .cursor_pointer()
            .when(confirming, |el| el.bg(theme::danger_bg()).text_color(theme::danger()))
            .when(!confirming, |el| {
                el.text_color(theme::fg_muted())
                    .when(!active, |el| el.invisible().group_hover(group.clone(), |s| s.visible()))
                    .hover(|s| s.text_color(theme::fg()).bg(theme::hover()))
            })
            .tooltip(Tooltip::text("Close tab and its terminals"))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.request_close_tab(&close_target, id, window, cx);
            }))
            .child(if confirming { "Agent is working · click to stop" } else { "×" });

        let (select_target, middle_target, drop_target) = (target.clone(), target.clone(), target.clone());
        let (menu_target, sort_target) = (target.clone(), target.clone());
        let rename_label = label.to_string();
        div()
            .id(("tab", id))
            .group(group.clone())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap_1p5()
            .pl_3()
            .pr_1()
            .border_r_1()
            .border_color(theme::edge())
            .cursor_pointer()
            .when(active, |el| el.bg(theme::c(theme::term_bg())).text_color(theme::fg()))
            .when(!active, |el| el.text_color(theme::fg_dim()))
            .when_some(color, |el, c| el.bg(c.background(active)))
            // One hover style only: GPUI panics when a second one is set.
            .hover(move |s| match color {
                Some(c) => s.bg(c.background(true)),
                None if !active => s.bg(theme::hover()),
                None => s,
            })
            .drag_over::<DraggedPane>(|s, _, _, _| s.bg(theme::accent_bg()))
            .drag_over::<DraggedTab>(move |s, d, _, _| if d.id == id { s } else { s.bg(theme::accent_bg()) })
            .on_drag(DraggedTab { id, label: label.clone() }, |d, _, _, cx| {
                let label = d.label.clone();
                cx.new(|_| DragPreview(label))
            })
            .on_drop(cx.listener(move |this, dragged: &DraggedTab, _, cx| {
                if let Some(to) = this.panes.get(&sort_target).and_then(|p| p.tab_index(id)) {
                    this.move_tab(&sort_target, dragged.id, to, cx);
                }
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &gpui::MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.open_tab_menu(&menu_target, id, e.position, window, cx);
            }))
            .on_click(cx.listener(move |this, e: &gpui::ClickEvent, window, cx| {
                if e.click_count() >= 2 {
                    this.start_tab_rename(&select_target, id, rename_label.clone(), window, cx);
                } else {
                    this.select_tab(&select_target, ix, window, cx);
                }
            }))
            .on_mouse_down(MouseButton::Middle, cx.listener(move |this, _, window, cx| {
                this.request_close_tab(&middle_target, id, window, cx);
            }))
            .on_drop(cx.listener(move |this, dragged: &DraggedPane, window, cx| {
                this.drop_hint = None;
                if this.state.active_target().as_ref() == Some(&drop_target) {
                    this.move_pane_to_tab(&drop_target, dragged.id, Some(id), window, cx);
                }
            }))
            .when(active, |el| el.child(div().absolute().top_0().left_0().right_0().h(px(2.0)).bg(theme::accent())))
            .when(several && ix < 9, |el| el.child(div().flex_none().text_color(theme::fg_muted()).child(format!("{}", ix + 1))))
            .children(dot)
            .child(title)
            .when(panes > 1, |el| el.child(div().flex_none().text_color(theme::fg_muted()).child(format!("{panes}"))))
            .child(close)
            .into_any_element()
    }
}
