//! Settings page (whole window): a section menu on the left; general,
//! terminal, agents and integrations on the right.

use super::settings_kit::{group, seg, segs, setting};
use super::widgets::outlined;
use super::Superior;
use crate::state::{Appearance, REFRESH_CHOICES};
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, Window};

impl Superior {
    fn render_general_settings(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let s = self.state.settings.clone();
        let modes = segs(Appearance::ALL.into_iter().map(|mode| {
            seg(mode.label(), mode.label(), s.appearance == mode)
                .on_click(cx.listener(move |this, _, window, cx| this.set_appearance(mode, window, cx)))
        }));
        let intervals = segs(REFRESH_CHOICES.iter().enumerate().map(|(ix, m)| {
            let m = *m;
            seg(("interval", ix), format!("{m} min"), s.usage_refresh_minutes == m).on_click(cx.listener(move |this, _, _, cx| {
                this.state.settings.usage_refresh_minutes = m;
                this.save();
                cx.notify();
            }))
        }));
        vec![
            group("Appearance", None, vec![setting("Theme", "System follows the light or dark mode of the OS.", modes)]),
            group(
                "Welcome tour",
                None,
                vec![setting(
                    "Show the tour again",
                    "Features, AI accounts, worktree tabs and preferences.",
                    outlined("open-tour", "Start tour").on_click(cx.listener(|this, _, window, cx| this.open_onboarding(window, cx))),
                )],
            ),
            group(
                "Account usage",
                Some("Read with the agents' own sign-in. Tokens stay on this machine, except for the provider's request."),
                vec![
                    setting("Refresh interval", "Errors and rate limits wait longer each time.", intervals),
                    setting(
                        "Refresh now",
                        "Each account at most once a minute.",
                        outlined("refresh-now", if self.usage_loading { "Refreshing…" } else { "Refresh" })
                            .on_click(cx.listener(|this, _, _, cx| this.refresh_usage(crate::usage_cache::Refresh::Manual, cx))),
                    ),
                ],
            ),
        ]
    }

    pub(super) fn render_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let section = self.settings_section;
        let content: Vec<AnyElement> = match section {
            SettingsSection::General => self.render_general_settings(cx),
            SettingsSection::Terminal => self.render_terminal_settings(cx),
            SettingsSection::TerminalPresets => vec![self.render_terminal_presets(cx)],
            SettingsSection::Agents => self.render_agent_settings(cx),
            SettingsSection::AgentRoles => vec![self.render_agent_roles(cx)],
            SettingsSection::Integrations => self.render_integration_settings(window, cx),
            SettingsSection::Mobile => self.render_mobile_settings(cx),
            SettingsSection::Shortcuts => self.render_shortcut_settings(cx),
            SettingsSection::Layout => self.render_layout_settings(cx),
        };
        let nav = SettingsSection::ALL.into_iter().map(|item| {
            let active = item == section;
            div()
                .id(item.label())
                .flex()
                .items_center()
                .gap_2p5()
                .px_3()
                .py_2()
                .rounded_md()
                .cursor_pointer()
                .when(active, |el| el.bg(theme::accent_bg()))
                .when(!active, |el| el.hover(|s| s.bg(theme::hover())))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings_section = item;
                    this.layout_workspace_id = None;
                    this.layout_feedback = None;
                    this.stop_recording(cx);
                    this.shortcut_note = None;
                    cx.notify();
                }))
                .child(div().w(px(18.0)).flex().justify_center().text_color(if active { theme::accent() } else { theme::fg_muted() }).child(item.glyph()))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(div().font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }).child(item.label()))
                        .child(div().truncate().text_xs().text_color(theme::fg_muted()).child(item.note())),
                )
        });
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w(px(240.0))
                    .flex_none()
                    .p_3()
                    .bg(theme::panel())
                    .border_r_1()
                    .border_color(theme::edge())
                    .child(div().px_3().pt_1().pb_3().text_lg().font_weight(FontWeight::SEMIBOLD).child("Settings"))
                    .children(nav),
            )
            .child(
                div()
                    .id("settings")
                    .flex_1()
                    .overflow_y_scroll()
                    .bg(theme::bar())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_6()
                            .w_full()
                            .max_w(px(760.0))
                            .mx_auto()
                            .px_8()
                            .py_8()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(div().text_2xl().font_weight(FontWeight::SEMIBOLD).child(section.label()))
                                    .child(div().text_color(theme::fg_muted()).child(section.note())),
                            )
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
    TerminalPresets,
    Agents,
    AgentRoles,
    Integrations,
    Mobile,
    Shortcuts,
    Layout,
}

impl SettingsSection {
    pub const ALL: [SettingsSection; 9] = [
        SettingsSection::General,
        SettingsSection::Terminal,
        SettingsSection::TerminalPresets,
        SettingsSection::Shortcuts,
        SettingsSection::Agents,
        SettingsSection::AgentRoles,
        SettingsSection::Integrations,
        SettingsSection::Mobile,
        SettingsSection::Layout,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SettingsSection::General => "General",
            SettingsSection::Terminal => "Terminal",
            SettingsSection::TerminalPresets => "Terminal presets",
            SettingsSection::Agents => "Agents",
            SettingsSection::AgentRoles => "Agent roles",
            SettingsSection::Integrations => "Integrations",
            SettingsSection::Mobile => "Mobile",
            SettingsSection::Shortcuts => "Keyboard shortcuts",
            SettingsSection::Layout => "Layout",
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            SettingsSection::General => "◐",
            SettingsSection::Terminal => "›_",
            SettingsSection::TerminalPresets => "⊞",
            SettingsSection::Agents => "✳",
            SettingsSection::AgentRoles => "◎",
            SettingsSection::Integrations => "⇄",
            SettingsSection::Mobile => "▯",
            SettingsSection::Shortcuts => "⌘",
            SettingsSection::Layout => "◫",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            SettingsSection::General => "Theme and account usage",
            SettingsSection::Terminal => "Shortcuts, font, cursor, shell",
            SettingsSection::TerminalPresets => "Saved launch commands",
            SettingsSection::Agents => "Launch, accounts",
            SettingsSection::AgentRoles => "Orchestrator, backend, review…",
            SettingsSection::Integrations => "GitHub, GitLab, Gitea",
            SettingsSection::Mobile => "Phone access via relay",
            SettingsSection::Shortcuts => "Keys for commands",
            SettingsSection::Layout => "Global layout and workspace overrides",
        }
    }
}
