//! Terminals of one target in the sidebar. With several tabs they are grouped
//! under the tab names, with the tab's colour on the left. A click on a tab
//! name shows the tab; dropping a terminal on it moves the terminal there.

use super::panes_view::{DragPreview, DraggedPane};
use super::sidebar::{activity_dot, row_action};
use super::Superior;
use crate::agents::Provider;
use crate::icons::{icon, provider_icon, terminal_icon};
use crate::state::Target;
use crate::terminal::Activity;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, Hsla, SharedString};

struct TerminalView {
    id: u64,
    provider: Option<Provider>,
    title: SharedString,
    detail: Option<SharedString>,
    focused: bool,
    /// The pane fills its tab and hides the others.
    maximized: bool,
    activity: Activity,
}

struct TabGroup {
    ix: usize,
    id: u64,
    label: SharedString,
    color: Hsla,
    active: bool,
    terminals: Vec<TerminalView>,
}

impl Superior {
    pub(super) fn render_target_terminals(&mut self, target: &Target, is_active: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(panes) = self.panes.get(target) else { return Vec::new() };
        let view = |id: u64, focused: Option<u64>| {
            let s = panes.session(id)?;
            let (title, detail) = s.titles(&s.term.read(cx).title);
            let maximized = panes.tabs.iter().any(|tab| tab.maximized == Some(id));
            Some(TerminalView {
                id,
                provider: s.provider,
                title,
                detail,
                focused: focused == Some(id),
                maximized,
                activity: s.activity(cx),
            })
        };
        let grouped = self.state.settings.tabs_enabled && panes.tabs.len() > 1;
        if !grouped {
            let focused = panes.focused();
            let terminals: Vec<TerminalView> = panes.sessions.iter().filter_map(|s| view(s.id, focused)).collect();
            return terminals.into_iter().map(|t| self.render_sidebar_terminal(target, t, is_active, None, cx)).collect();
        }
        let groups: Vec<TabGroup> = panes
            .tabs
            .iter()
            .enumerate()
            .map(|(ix, tab)| TabGroup {
                ix,
                id: tab.id,
                label: self.tab_label(target, tab.id, cx).into(),
                color: tab.color.map_or(theme::edge(), |c| c.solid()),
                active: ix == panes.active_tab,
                terminals: tab.ids().into_iter().filter_map(|id| view(id, tab.focused.filter(|_| ix == panes.active_tab))).collect(),
            })
            .collect();
        let mut out = Vec::new();
        for group in groups {
            out.push(self.render_sidebar_tab(target, &group, is_active, cx));
            let color = group.color;
            for t in group.terminals {
                out.push(self.render_sidebar_terminal(target, t, is_active, Some(color), cx));
            }
        }
        out
    }

    fn render_sidebar_tab(&mut self, target: &Target, group: &TabGroup, is_active: bool, cx: &mut Context<Self>) -> AnyElement {
        let (ix, id) = (group.ix, group.id);
        let current = is_active && group.active;
        let (select_target, drop_target) = (target.clone(), target.clone());
        div()
            .id(("sidebar-tab", id))
            .flex()
            .items_center()
            .gap_1p5()
            .ml(px(34.0))
            .mr_2()
            .mt_0p5()
            .pl_1p5()
            .pr_2()
            .py(px(2.0))
            .rounded_md()
            .cursor_pointer()
            .text_xs()
            .text_color(if current { theme::fg() } else { theme::fg_muted() })
            .when(current, |el| el.font_weight(FontWeight::SEMIBOLD))
            .hover(|s| s.bg(theme::hover()).text_color(theme::fg()))
            .drag_over::<DraggedPane>(|s, _, _, _| s.bg(theme::accent_bg()))
            .on_click(cx.listener(move |this, _, window, cx| this.select_tab(&select_target, ix, window, cx)))
            .on_drop(cx.listener(move |this, dragged: &DraggedPane, window, cx| {
                this.drop_hint = None;
                this.move_pane_to_tab(&drop_target, dragged.id, Some(id), window, cx);
            }))
            .child(div().flex_none().size(px(7.0)).rounded_sm().bg(group.color))
            .child(div().flex_1().min_w_0().truncate().child(group.label.clone()))
            .child(div().flex_none().text_color(theme::fg_muted()).child(format!("{}", group.terminals.len())))
            .into_any_element()
    }

    fn render_sidebar_terminal(&mut self, target: &Target, t: TerminalView, is_active: bool, stripe: Option<Hsla>, cx: &mut Context<Self>) -> AnyElement {
        let TerminalView { id, provider, title, detail, focused, maximized, activity } = t;
        let (focus_target, close_target) = (target.clone(), target.clone());
        let active = is_active && focused;
        div()
            .id(("sidebar-terminal", id))
            .group("terminal-row")
            .flex()
            .items_center()
            .gap_2()
            .ml(px(38.0))
            .mr_2()
            .pl_2()
            .pr_1()
            .py(px(3.0))
            .rounded_md()
            .cursor_pointer()
            .text_xs()
            .text_color(if active { theme::fg() } else { theme::fg_dim() })
            .when_some(stripe, |el, color| el.rounded_l_none().border_l_2().border_color(color))
            .hover(|s| s.bg(theme::hover()))
            .on_click(cx.listener(move |this, _, window, cx| this.focus_pane(&focus_target, id, window, cx)))
            .on_drag(DraggedPane { id, title: title.clone() }, |d, _, _, cx| {
                let title = d.title.clone();
                cx.new(|_| DragPreview(title))
            })
            .child(match provider {
                Some(p) => provider_icon(p, 12.0),
                None => terminal_icon(12.0),
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(title))
                    .children(detail.map(|d| div().truncate().text_color(theme::fg_muted()).child(d))),
            )
            .when(maximized, |el| {
                el.child(
                    div()
                        .id(("sidebar-terminal-maximized", id))
                        .flex_none()
                        .tooltip(super::widgets::Tooltip::text("Maximized"))
                        .child(icon("maximize", 11.0, theme::accent())),
                )
            })
            .child(activity_dot(activity))
            .child(row_action(("sidebar-terminal-close", id), "×", "terminal-row").on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.request_close(&close_target, id, window, cx);
            })))
            .into_any_element()
    }
}
