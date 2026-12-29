//! Settings page (whole window): a section menu on the left; general,
//! terminal, agents and integrations on the right.

use super::settings_kit::{block, group, icon_tile, seg, segs, setting};
use super::widgets::{outlined, Tooltip};
use super::Superior;
use crate::state::{Appearance, REFRESH_CHOICES};
use crate::icons::icon;
use crate::theme;
use gpui::{
    div, linear_color_stop, linear_gradient, prelude::*, px, relative, AnyElement, Background, Context, Div, FontWeight, Hsla, Window,
};

impl Superior {
    fn render_general_settings(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let s = self.state.settings.clone();
        let themes = div().flex().flex_wrap().gap_3().children(Appearance::ALL.into_iter().map(|mode| {
            theme_card(mode, s.appearance == mode).on_click(cx.listener(move |this, _, window, cx| this.set_appearance(mode, window, cx)))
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
            group(
                "Appearance",
                Some("System follows the light or dark mode of the OS."),
                vec![
                    block(themes),
                    setting(
                        "Welcome tour",
                        "Features, AI accounts, worktree tabs and preferences.",
                        outlined("open-tour", "Start tour").on_click(cx.listener(|this, _, window, cx| this.open_onboarding(window, cx))),
                    ),
                ],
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

    fn select_settings_section(&mut self, item: SettingsSection, cx: &mut Context<Self>) {
        self.settings_section = item;
        self.layout_workspace_id = None;
        self.layout_feedback = None;
        self.stop_recording(cx);
        self.shortcut_note = None;
        cx.notify();
    }

    /// One entry of the section menu. In the rail only the icon shows.
    fn settings_nav_item(&self, item: SettingsSection, rail: bool, cx: &mut Context<Self>) -> AnyElement {
        let active = item == self.settings_section;
        let color = if active { theme::accent() } else { theme::fg_muted() };
        div()
            .id(item.label())
            .flex()
            .flex_none()
            .items_center()
            .gap_2p5()
            .h(px(32.0))
            .rounded_md()
            .cursor_pointer()
            .when(rail, |el| el.justify_center().w(px(36.0)).tooltip(Tooltip::text(item.label())))
            .when(!rail, |el| el.px_2p5())
            .when(active, |el| el.bg(theme::accent_bg()).text_color(theme::fg()).font_weight(FontWeight::MEDIUM))
            .when(!active, |el| el.text_color(theme::fg_dim()).hover(|s| s.bg(theme::hover()).text_color(theme::fg())))
            .on_click(cx.listener(move |this, _, _, cx| this.select_settings_section(item, cx)))
            .child(icon(item.icon(), 16.0, color))
            .when(!rail, |el| el.child(div().flex_1().min_w_0().truncate().text_sm().child(item.label())))
            .into_any_element()
    }

    /// The section menu: a labeled list, or a rail of icons in a narrow window.
    fn render_settings_nav(&self, rail: bool, cx: &mut Context<Self>) -> AnyElement {
        let groups = SettingsSection::GROUPS.iter().enumerate().map(|(ix, (title, items))| {
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .when(rail, |el| el.items_center())
                .when(ix > 0 && rail, |el| el.pt_2().mt_1().border_t_1().border_color(theme::edge()))
                .when(ix > 0 && !rail, |el| el.pt_4())
                .when(!rail, |el| {
                    el.child(
                        div()
                            .px_2p5()
                            .pb_1()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::fg_muted())
                            .child(title.to_uppercase()),
                    )
                })
                .children(items.iter().map(|item| self.settings_nav_item(*item, rail, cx)))
        });
        div()
            .id("settings-nav")
            .flex()
            .flex_col()
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .when(rail, |el| el.w(px(56.0)).items_center().py_3())
            .when(!rail, |el| el.w(px(216.0)).px_3().pt_5().pb_4())
            .bg(theme::panel_fill())
            .border_r_1()
            .border_color(theme::edge())
            .children(groups)
            // The app version stays at the bottom when the menu fits the window.
            .child(div().flex_1().min_h(px(16.0)))
            .child(self.render_version_button(rail, cx))
            .into_any_element()
    }

    pub(super) fn render_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let section = self.settings_section;
        let content: Vec<AnyElement> = match section {
            SettingsSection::Intelligence => self.render_intelligence(window, cx),
            SettingsSection::General => self.render_general_settings(cx),
            SettingsSection::Terminal => self.render_terminal_settings(cx),
            SettingsSection::TerminalPresets => vec![self.render_terminal_presets(cx)],
            SettingsSection::Agents => self.render_agent_settings(cx),
            SettingsSection::AgentRoles => vec![self.render_agent_roles(cx)],
            SettingsSection::Integrations => self.render_integration_settings(window, cx),
            SettingsSection::Mobile => self.render_mobile_settings(window, cx),
            SettingsSection::Shortcuts => self.render_shortcut_settings(window, cx),
            SettingsSection::Layout => self.render_layout_settings(cx),
        };
        let fit = SettingsFit::for_width(f32::from(window.viewport_size().width));
        // The page column: the same width and padding for the title and the content.
        let column = || div().flex().flex_col().w_full().max_w(px(CONTENT_WIDTH)).mx_auto().px(px(fit.padding));
        let header = div()
            .flex_none()
            .w_full()
            .border_b_1()
            .border_color(theme::edge())
            .child(
                column()
                    .gap_0p5()
                    .pt(px(fit.padding * 0.6 + 4.0))
                    .pb_4()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .child(icon_tile(icon(section.icon(), 18.0, theme::accent()), true))
                            .child(div().min_w_0().truncate().text_xl().font_weight(FontWeight::SEMIBOLD).child(section.label())),
                    )
                    .child(div().pt_1().text_sm().text_color(theme::fg_muted()).child(section.note())),
            );
        let page = div()
            // A new id per section, so each page opens at its top.
            .id(section.label())
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .child(column().gap_8().pt_6().pb_16().children(content));
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .child(self.render_settings_nav(fit.rail, cx))
            .child(div().flex().flex_col().flex_1().min_w_0().min_h_0().bg(theme::app_fill()).child(header).child(page))
            .into_any_element()
    }
}

/// Colors of a theme miniature: window, panel, line, accent.
struct Swatch {
    window: Background,
    panel: Hsla,
    line: Hsla,
    accent: Hsla,
}

fn swatch(mode: Appearance) -> Swatch {
    let c = theme::c;
    match mode {
        Appearance::Dark => Swatch { window: c(0x0f131a).into(), panel: c(0x171c25), line: c(0x2d3542), accent: c(0xf08a72) },
        Appearance::Gradient => Swatch {
            window: linear_gradient(135.0, linear_color_stop(c(0xf1eefc), 0.0), linear_color_stop(c(0xe8f2fd), 1.0)),
            panel: c(0xfbfbfe),
            line: c(0xdcdcec),
            accent: c(0x007aff),
        },
        _ => Swatch { window: c(0xf1f3f7).into(), panel: c(0xffffff), line: c(0xe1e5ec), accent: c(0x3550c8) },
    }
}

/// A miniature window in the colors of one theme.
fn mini_window(sw: Swatch) -> Div {
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .h_full()
        .gap_1()
        .p_1p5()
        .bg(sw.window)
        .child(div().flex().flex_col().gap_1().w(px(22.0)).flex_none().p_1().rounded_sm().bg(sw.panel).children(
            [0.9, 0.6, 0.75].map(|w| div().h(px(3.0)).w(relative(w)).rounded_full().bg(sw.line)),
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap_1()
                .p_1p5()
                .rounded_sm()
                .bg(sw.panel)
                .child(div().h(px(4.0)).w(relative(0.5)).rounded_full().bg(sw.accent))
                .children([0.85, 0.65, 0.75].map(|w| div().h(px(3.0)).w(relative(w)).rounded_full().bg(sw.line))),
        )
}

/// A theme choice: a miniature and its name. System shows light and dark.
fn theme_card(mode: Appearance, active: bool) -> gpui::Stateful<Div> {
    let picture = div()
        .flex()
        .h(px(64.0))
        .w_full()
        .rounded_md()
        .overflow_hidden()
        .border_1()
        .border_color(theme::edge())
        .when(mode == Appearance::System, |el| el.child(mini_window(swatch(Appearance::Light))).child(mini_window(swatch(Appearance::Dark))))
        .when(mode != Appearance::System, |el| el.child(mini_window(swatch(mode))));
    div()
        .id(mode.label())
        .flex()
        .flex_col()
        .flex_grow_1()
        .flex_basis(px(118.0))
        .max_w(px(180.0))
        .gap_2()
        .p_1p5()
        .rounded_lg()
        .border_2()
        .cursor_pointer()
        .border_color(if active { theme::accent() } else { gpui::transparent_black() })
        .when(!active, |el| el.hover(|s| s.bg(theme::hover())))
        .child(picture)
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap_1p5()
                .pb_0p5()
                .text_sm()
                .when(active, |el| el.font_weight(FontWeight::SEMIBOLD))
                .when(active, |el| el.child(icon("check", 12.0, theme::accent())))
                .child(mode.label()),
        )
}

/// The widest the settings content gets; wider windows center it.
const CONTENT_WIDTH: f32 = 820.0;

/// How the settings page fits the window width.
#[derive(Debug, Clone, Copy, PartialEq)]
struct SettingsFit {
    /// The section menu shows only icons.
    rail: bool,
    /// Space left and right of the content.
    padding: f32,
}

impl SettingsFit {
    fn for_width(width: f32) -> Self {
        match width {
            w if w < 860.0 => SettingsFit { rail: true, padding: 20.0 },
            w if w < 1100.0 => SettingsFit { rail: false, padding: 28.0 },
            _ => SettingsFit { rail: false, padding: 40.0 },
        }
    }
}

/// Settings page sections, in the left menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSection {
    General,
    Terminal,
    TerminalPresets,
    Agents,
    AgentRoles,
    Intelligence,
    Integrations,
    Mobile,
    Shortcuts,
    Layout,
}

impl SettingsSection {
    pub const ALL: [SettingsSection; 10] = [
        SettingsSection::General,
        SettingsSection::Layout,
        SettingsSection::Shortcuts,
        SettingsSection::Terminal,
        SettingsSection::TerminalPresets,
        SettingsSection::Agents,
        SettingsSection::AgentRoles,
        SettingsSection::Intelligence,
        SettingsSection::Integrations,
        SettingsSection::Mobile,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SettingsSection::Intelligence => "Intelligence",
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

    /// The sections in the menu, in titled groups.
    pub const GROUPS: [(&'static str, &'static [SettingsSection]); 4] = [
        ("App", &[SettingsSection::General, SettingsSection::Layout, SettingsSection::Shortcuts]),
        ("Terminal", &[SettingsSection::Terminal, SettingsSection::TerminalPresets]),
        ("Agents", &[SettingsSection::Agents, SettingsSection::AgentRoles, SettingsSection::Intelligence]),
        ("Connections", &[SettingsSection::Integrations, SettingsSection::Mobile]),
    ];

    /// The icon file stem (see `crate::icons::icon`).
    pub fn icon(self) -> &'static str {
        match self {
            SettingsSection::Intelligence => "brain",
            SettingsSection::General => "settings",
            SettingsSection::Terminal => "square-terminal",
            SettingsSection::TerminalPresets => "square-play",
            SettingsSection::Agents => "bot",
            SettingsSection::AgentRoles => "users",
            SettingsSection::Integrations => "plug",
            SettingsSection::Mobile => "smartphone",
            SettingsSection::Shortcuts => "keyboard",
            SettingsSection::Layout => "layout",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            SettingsSection::Intelligence => "Session Search, Project Memory, Smart Handoff and Skill Learning",
            SettingsSection::General => "Theme, welcome tour and account usage",
            SettingsSection::Terminal => "Font, cursor, behavior, shell and terminal keys",
            SettingsSection::TerminalPresets => "Saved launch commands",
            SettingsSection::Agents => "Launch options and agent accounts",
            SettingsSection::AgentRoles => "Orchestrator, backend, review…",
            SettingsSection::Integrations => "GitHub, GitLab, Gitea",
            SettingsSection::Mobile => "Phone access via relay",
            SettingsSection::Shortcuts => "Keys for commands",
            SettingsSection::Layout => "Global layout and workspace overrides",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_section_is_in_one_menu_group() {
        let grouped: Vec<SettingsSection> = SettingsSection::GROUPS.iter().flat_map(|(_, items)| items.iter().copied()).collect();
        assert_eq!(grouped, SettingsSection::ALL);
    }

    #[test]
    fn every_section_icon_loads() {
        use gpui::AssetSource;
        for section in SettingsSection::ALL {
            let path = format!("icons/{}.svg", section.icon());
            assert!(crate::icons::Assets.load(&path).unwrap().is_some(), "{path} is missing");
        }
    }

    #[test]
    fn narrow_windows_get_an_icon_rail() {
        assert!(SettingsFit::for_width(720.0).rail);
        assert!(!SettingsFit::for_width(900.0).rail);
        assert!(SettingsFit::for_width(1400.0).padding > SettingsFit::for_width(900.0).padding);
    }
}
