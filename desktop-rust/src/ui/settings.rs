//! Settings page (whole window): a section menu on the left; general,
//! terminal, agents and integrations on the right.

use super::widgets::{outlined, section_title, toggle};
use super::Superior;
use crate::agents::default_shell;
use crate::state::{Appearance, FONT_CHOICES, REFRESH_CHOICES};
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, Div, IntoElement, Window};

pub(super) fn row(label: &str, hint: &str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .py_2()
        .border_b_1()
        .border_color(theme::edge())
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(label.to_string())
                .child(div().text_xs().text_color(theme::fg_muted()).child(hint.to_string())),
        )
        .child(div().flex().flex_none().items_center().gap_1().child(control))
}

fn next<T: PartialEq + Copy>(choices: &[T], current: T) -> T {
    let ix = choices.iter().position(|c| *c == current).map_or(0, |i| (i + 1) % choices.len());
    choices[ix]
}

impl Superior {
    pub(super) fn render_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let s = self.state.settings.clone();

        let modes = Appearance::ALL.into_iter().map(|mode| {
            let active = s.appearance == mode;
            div()
                .id(mode.label())
                .px_3()
                .py(px(3.0))
                .rounded_md()
                .text_xs()
                .cursor_pointer()
                .when(active, |el| el.bg(theme::panel()).text_color(theme::fg()).shadow_sm())
                .when(!active, |el| el.text_color(theme::fg_muted()).hover(|s| s.text_color(theme::fg())))
                .on_click(cx.listener(move |this, _, window, cx| this.set_appearance(mode, window, cx)))
                .child(mode.label())
        });
        let appearance = div().flex().flex_col().child(section_title("Appearance")).child(row(
            "Theme",
            "System follows the macOS / Windows light or dark mode.",
            div().flex().gap_0p5().p_0p5().rounded_md().bg(theme::hover()).children(modes),
        ));

        let terminal = div()
            .flex()
            .flex_col()
            .child(section_title("Terminal"))
            .child(row(
                "Font size",
                "Also Cmd/Ctrl + and Cmd/Ctrl −.",
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(outlined("font-smaller", "−").on_click(cx.listener(|this, _, _, cx| this.change_font_size(-1.0, cx))))
                    .child(div().w(px(36.0)).flex().justify_center().child(format!("{}", s.font_size)))
                    .child(outlined("font-larger", "+").on_click(cx.listener(|this, _, _, cx| this.change_font_size(1.0, cx)))),
            ))
            .child(row(
                "Font family",
                "Click to switch. The font must be installed.",
                outlined("font-family", s.font_family.clone()).on_click(cx.listener(|this, _, _, cx| {
                    let current = this.state.settings.font_family.clone();
                    let ix = FONT_CHOICES.iter().position(|f| *f == current).map_or(0, |i| (i + 1) % FONT_CHOICES.len());
                    this.state.settings.font_family = FONT_CHOICES[ix].to_string();
                    this.apply_settings(cx);
                })),
            ))
            .child(row(
                "Shell",
                "From $SHELL. New terminals start a login shell.",
                div().text_color(theme::fg_dim()).child(default_shell(&s)),
            ))
            .child(row(
                "Option key as Meta",
                "macOS: Option+key sends ESC+key (word jumps in shells).",
                toggle("option-meta", s.option_as_meta).on_click(cx.listener(|this, _, _, cx| {
                    this.state.settings.option_as_meta ^= true;
                    this.apply_settings(cx);
                })),
            ));

        let usage = div()
            .flex()
            .flex_col()
            .child(section_title("Usage"))
            .child(row(
                "Refresh interval",
                "How often the footer reads account limits.",
                outlined("refresh-interval", format!("{} min", s.usage_refresh_minutes)).on_click(cx.listener(|this, _, _, cx| {
                    this.state.settings.usage_refresh_minutes = next(REFRESH_CHOICES, this.state.settings.usage_refresh_minutes);
                    this.save();
                    cx.notify();
                })),
            ))
            .child(row(
                "Refresh now",
                "Reads OAuth tokens locally. Tokens never leave this machine except to the provider.",
                outlined("refresh-now", if self.usage_loading { "Refreshing…" } else { "Refresh" })
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_usage(crate::usage_cache::Refresh::Manual, cx))),
            ));

        let section = self.settings_section;
        let content: Vec<AnyElement> = match section {
            SettingsSection::General => vec![appearance.into_any_element(), usage.into_any_element()],
            SettingsSection::Terminal => vec![terminal.into_any_element()],
            SettingsSection::Agents => self.render_agent_settings(cx),
            SettingsSection::Integrations => self.render_integration_settings(window, cx),
        };
        let nav = SettingsSection::ALL.into_iter().map(|item| {
            let active = item == section;
            div()
                .id(item.label())
                .px_3()
                .py_1p5()
                .rounded_md()
                .cursor_pointer()
                .when(active, |el| el.bg(theme::hover()).text_color(theme::fg()).font_weight(gpui::FontWeight::SEMIBOLD))
                .when(!active, |el| el.text_color(theme::fg_dim()).hover(|s| s.bg(theme::hover())))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings_section = item;
                    cx.notify();
                }))
                .child(item.label())
        });
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .w(px(220.0))
                    .flex_none()
                    .p_3()
                    .bg(theme::panel())
                    .border_r_1()
                    .border_color(theme::edge())
                    .child(div().px_3().pt_1().pb_3().text_lg().child("Settings"))
                    .children(nav),
            )
            .child(
                div()
                    .id("settings")
                    .flex_1()
                    .overflow_y_scroll()
                    .bg(theme::c(theme::term_bg()))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_6()
                            .max_w(px(780.0))
                            .p_6()
                            .child(div().text_xl().child(section.label()))
                            .children(content),
                    ),
            )
            .into_any_element()
    }
}

/// Settings page sections, in the left menu.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SettingsSection {
    General,
    Terminal,
    Agents,
    Integrations,
}

impl SettingsSection {
    pub const ALL: [SettingsSection; 4] =
        [SettingsSection::General, SettingsSection::Terminal, SettingsSection::Agents, SettingsSection::Integrations];

    pub fn label(self) -> &'static str {
        match self {
            SettingsSection::General => "General",
            SettingsSection::Terminal => "Terminal",
            SettingsSection::Agents => "Agents",
            SettingsSection::Integrations => "Integrations",
        }
    }
}
