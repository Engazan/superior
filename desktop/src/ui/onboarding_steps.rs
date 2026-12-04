//! Welcome tour, last steps: worktree tabs, preferences, summary.

use super::onboarding_view::{kbd, paragraph, MAC};
use super::settings_kit::{seg, segs};
use super::tabs::TabColor;
use super::widgets::{outlined, toggle};
use super::Superior;
use crate::agents::Provider;
use crate::icons::icon;
use crate::state::Appearance;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight};

impl Superior {
    pub(super) fn tour_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.state.settings.tabs_enabled;
        let mock_tab = |label: &'static str, color: Option<TabColor>, active: bool| {
            div()
                .flex()
                .items_center()
                .px_3()
                .h_full()
                .border_r_1()
                .border_color(theme::edge())
                .text_xs()
                .text_color(if active { theme::fg() } else { theme::fg_dim() })
                .when(active, |el| el.bg(theme::c(theme::term_bg())))
                .when_some(color, |el, c| el.bg(c.background(active)))
                .child(label)
        };
        let pane = |label: &'static str| {
            div().flex_1().p_2().rounded_md().border_1().border_color(theme::edge()).font_family(theme::mono()).text_xs().text_color(theme::fg_muted()).child(label)
        };
        let mock = div()
            .flex()
            .flex_col()
            .h(px(150.0))
            .rounded_lg()
            .overflow_hidden()
            .border_1()
            .border_color(theme::edge())
            .when(!on, |el| el.opacity(0.5))
            .child(
                div()
                    .flex()
                    .h(px(28.0))
                    .bg(theme::bar())
                    .border_b_1()
                    .border_color(theme::edge())
                    .child(mock_tab("agents", Some(TabColor::Blue), true))
                    .child(mock_tab("server", Some(TabColor::Green), false))
                    .child(mock_tab("review", None, false))
                    .child(div().px_2().flex().items_center().text_color(theme::fg_muted()).child("+")),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .gap_1()
                    .p_1()
                    .bg(theme::c(theme::term_bg()))
                    .child(pane("$ claude"))
                    .child(pane("$ codex")),
            );
        let shortcuts: [(&str, &str); 5] = if MAC {
            [("New tab", "⌘⇧T"), ("Close tab", "⌘⇧W"), ("Next / previous tab", "⌘⇧] / ⌘⇧["), ("Go to tab", "⌘1 … ⌘9"), ("New terminal in tab", "⌘T")]
        } else {
            [("New tab", "Ctrl+Alt+T"), ("Close tab", "Ctrl+Alt+W"), ("Next / previous tab", "Ctrl+Alt+] / ["), ("Go to tab", "Ctrl+Alt+1 … 9"), ("New terminal in tab", "Ctrl+Shift+T")]
        };
        let keys = shortcuts.into_iter().map(|(label, keys)| {
            div().flex().items_center().justify_between().w(px(270.0)).py_0p5().child(div().text_xs().text_color(theme::fg_dim()).child(label)).child(kbd(keys))
        });
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(paragraph("A workspace is a project folder; each worktree is a separate checkout of it. Inside both you can open tabs, and each tab has its own split panes."))
            .child(mock)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .p_3()
                    .rounded_lg()
                    .border_1()
                    .border_color(if on { theme::accent() } else { theme::edge() })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child("Use tabs in workspaces and worktrees"))
                            .child(div().text_xs().text_color(theme::fg_muted()).child("Double-click renames a tab; right-click sets its colour. Off keeps one layout per worktree.")),
                    )
                    .child(toggle("tour-tabs", on).flex_none().on_click(cx.listener(|this, _, _, cx| {
                        let on = !this.state.settings.tabs_enabled;
                        this.set_tabs_enabled(on, cx);
                    }))),
            )
            .child(div().flex().flex_wrap().gap_x_6().children(keys))
            .into_any_element()
    }

    pub(super) fn tour_preferences(&self, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.state.settings;
        let themes = segs(Appearance::ALL.into_iter().map(|mode| {
            seg(("tour-theme", mode as usize), mode.label(), s.appearance == mode)
                .on_click(cx.listener(move |this, _, window, cx| this.set_appearance(mode, window, cx)))
        }));
        let option = |title: &str, hint: &str, warn: Option<&str>, control: AnyElement| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .p_3()
                .rounded_lg()
                .border_1()
                .border_color(theme::edge())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(title.to_string()))
                        .child(div().text_xs().text_color(theme::fg_muted()).child(hint.to_string()))
                        .children(warn.map(|w| div().pt_0p5().text_xs().text_color(theme::warn()).child(w.to_string()))),
                )
                .child(control)
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(option("Theme", "System follows the light or dark mode of the OS.", None, themes.into_any_element()))
            .child(option(
                "Skip permission prompts",
                "Agents run commands and edit files without asking each time.",
                Some("Turn this off if you want to approve each action."),
                toggle("tour-skip-perms", s.skip_permissions)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.settings.skip_permissions ^= true;
                        this.apply_settings(cx);
                    }))
                    .into_any_element(),
            ))
            .child(option(
                "Confirm closing a working agent",
                "A second click on × is needed while the agent works.",
                None,
                toggle("tour-confirm-close", s.confirm_close_working)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.settings.confirm_close_working ^= true;
                        this.save();
                        cx.notify();
                    }))
                    .into_any_element(),
            ))
            .into_any_element()
    }

    pub(super) fn tour_done(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(tour) = self.onboarding.as_ref() else { return div().into_any_element() };
        let accounts: Vec<String> = Provider::ALL
            .into_iter()
            .map(|p| format!("{} · {} account{}", p.label(), 1 + self.account_names(p).len(), if self.account_names(p).is_empty() { "" } else { "s" }))
            .collect();
        let created = if tour.created.is_empty() { "No new account folders".to_string() } else { format!("Created: {}", tour.created.join(", ")) };
        let item = |text: String| {
            div().flex().items_center().gap_2().child(icon("check", 14.0, theme::status())).child(div().text_sm().child(text))
        };
        let new_terminal = if MAC { "⌘T" } else { "Ctrl+Shift+T" };
        let settings = if MAC { "⌘," } else { "Ctrl+Shift+," };
        let no_workspace = self.state.workspaces.is_empty();
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .rounded_lg()
                    .bg(theme::bar())
                    .children(accounts.into_iter().map(item))
                    .child(item(created))
                    .child(item(format!("Tabs in worktrees: {}", if self.state.settings.tabs_enabled { "on" } else { "off" })))
                    .child(item(format!("Theme: {}", self.state.settings.appearance.label()))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(theme::fg_muted()).child("NEXT"))
                    .child(div().flex().items_center().gap_2().child(kbd(new_terminal)).child(paragraph("starts a shell or an agent account")))
                    .child(div().flex().items_center().gap_2().child(kbd(settings)).child(paragraph("opens Settings; the tour is in General"))),
            )
            .when(no_workspace, |el| {
                el.child(
                    div().flex().pt_1().child(
                        outlined("tour-open-folder", "Open a project folder…").on_click(cx.listener(|this, _, window, cx| {
                            this.finish_onboarding(window, cx);
                            this.add_workspace_dialog(window, cx);
                        })),
                    ),
                )
            })
            .into_any_element()
    }
}
