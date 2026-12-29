//! "What's new": the changelog of the app, built into the binary. It opens
//! by itself once after a new version is installed, and from the version
//! at the bottom of the settings menu.

use super::chat_markdown::inline_markdown;
use super::chat_select::{marked_runs, Fonts, Tone};
use super::widgets::primary;
use super::Superior;
use crate::icons::icon;
use crate::theme;
use gpui::{
    div, prelude::*, px, relative, AnyElement, Context, FocusHandle, FontWeight, KeyDownEvent, MouseButton, StyledText,
    Window,
};
use gpui_component::ActiveTheme;

const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// One released version: its sections ("Added", "Fixed") and their items.
#[derive(Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub date: String,
    pub sections: Vec<(String, Vec<String>)>,
}

/// The released versions in a Keep a Changelog file, newest first.
/// "Unreleased" and versions without items are left out.
pub fn releases(text: &str) -> Vec<Release> {
    let mut out: Vec<Release> = Vec::new();
    let mut current: Option<Release> = None;
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("## ") {
            out.extend(current.take());
            let Some((version, rest)) = head.strip_prefix('[').and_then(|h| h.split_once(']')) else { continue };
            if version.eq_ignore_ascii_case("unreleased") {
                continue;
            }
            let date = rest.trim().trim_start_matches(['-', '–']).trim().to_string();
            current = Some(Release { version: version.to_string(), date, sections: Vec::new() });
        } else if let Some(release) = current.as_mut() {
            if let Some(title) = line.strip_prefix("### ") {
                release.sections.push((title.trim().to_string(), Vec::new()));
            } else if let Some(item) = line.strip_prefix("- ") {
                if release.sections.is_empty() {
                    release.sections.push((String::new(), Vec::new()));
                }
                release.sections.last_mut().unwrap().1.push(item.trim().to_string());
            } else if line.starts_with("  ") && !line.trim().is_empty() {
                // A wrapped item goes on in an indented line.
                if let Some(item) = release.sections.last_mut().and_then(|(_, items)| items.last_mut()) {
                    item.push(' ');
                    item.push_str(line.trim());
                }
            }
        }
    }
    out.extend(current);
    out.retain(|r| r.sections.iter().any(|(_, items)| !items.is_empty()));
    out
}

pub struct Changelog {
    focus: FocusHandle,
}

impl Superior {
    pub(super) fn open_changelog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.changelog = Some(Changelog { focus });
        cx.notify();
    }

    /// Open the changelog once for each new version.
    pub(super) fn show_changelog_once(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.changelog_seen.as_deref() == Some(VERSION) || self.onboarding.is_some() {
            return;
        }
        self.state.changelog_seen = Some(VERSION.to_string());
        self.save();
        if releases(CHANGELOG).iter().any(|r| r.version == VERSION) {
            self.open_changelog(window, cx);
        }
    }

    fn close_changelog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.changelog = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    /// The app version at the bottom of the settings menu; a click opens the changelog.
    pub(super) fn render_version_button(&self, rail: bool, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("app-version")
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(px(28.0))
            .rounded_md()
            .cursor_pointer()
            .text_xs()
            .text_color(theme::fg_muted())
            .when(rail, |el| el.justify_center().w(px(44.0)))
            .when(!rail, |el| el.px_2p5())
            .hover(|s| s.bg(theme::hover()).text_color(theme::fg()))
            .tooltip(super::widgets::Tooltip::text("What's new"))
            .on_click(cx.listener(|this, _, window, cx| this.open_changelog(window, cx)))
            .when(!rail, |el| el.child(icon("bell", 14.0, theme::fg_muted())).child(format!("Superior {VERSION}")))
            .when(rail, |el| el.child(format!("v{VERSION}")))
            .into_any_element()
    }

    pub(super) fn render_changelog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let focus = self.changelog.as_ref()?.focus.clone();
        let fonts = Fonts { base: gpui::font(cx.theme().font_family.clone()), mono: gpui::font(theme::mono()) };
        let line = |text: &str, color| {
            let (text, marks, links) = inline_markdown(text);
            let ranges: Vec<_> = links.into_iter().map(|(r, _)| r).collect();
            let runs = marked_runs(&text, &marks, &ranges, Tone { color, bold: false, mono: false }, &fonts);
            StyledText::new(text).with_runs(runs)
        };
        let body = releases(CHANGELOG).into_iter().enumerate().map(|(i, r)| {
            let current = r.version == VERSION;
            div()
                .flex()
                .flex_col()
                .gap_3()
                .when(i > 0, |el| el.pt_5().border_t_1().border_color(theme::edge()))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_base().font_weight(FontWeight::SEMIBOLD).child(r.version.clone()))
                        .when(current, |el| {
                            el.child(
                                div()
                                    .px_1p5()
                                    .rounded_sm()
                                    .bg(theme::accent_bg())
                                    .text_xs()
                                    .text_color(theme::accent())
                                    .child("Installed"),
                            )
                        })
                        .child(div().text_xs().text_color(theme::fg_muted()).child(r.date.clone())),
                )
                .children(r.sections.into_iter().filter(|(_, items)| !items.is_empty()).map(|(title, items)| {
                    div()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .when(!title.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::fg_muted())
                                    .child(title.to_uppercase()),
                            )
                        })
                        .children(items.iter().map(|item| {
                            div()
                                .flex()
                                .gap_2()
                                .text_sm()
                                .child(div().flex_none().text_color(theme::fg_muted()).child("•"))
                                .child(div().flex_1().min_w_0().child(line(item, theme::fg())))
                        }))
                }))
        });
        let panel = div()
            .id("changelog-dialog")
            .w(px(600.0))
            .max_w(relative(0.92))
            .max_h(relative(0.85))
            .flex()
            .flex_col()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::edge())
            .rounded_xl()
            .shadow_lg()
            .track_focus(&focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                cx.stop_propagation();
                if matches!(event.keystroke.key.as_str(), "escape" | "enter") {
                    this.close_changelog(window, cx);
                }
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_3()
                    .p_5()
                    .pb_4()
                    .border_b_1()
                    .border_color(theme::edge())
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(40.0))
                            .rounded_lg()
                            .bg(theme::accent_bg())
                            .child(icon("bell", 20.0, theme::accent())),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(div().text_base().font_weight(FontWeight::SEMIBOLD).child("What's new"))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme::fg_muted())
                                    .child(format!("Superior {VERSION}. Changes of each version, newest first.")),
                            ),
                    ),
            )
            .child(div().id("changelog-body").flex_1().min_h_0().overflow_y_scroll().px_5().py_4().child(
                div().flex().flex_col().gap_5().children(body),
            ))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .justify_end()
                    .px_5()
                    .py_3()
                    .border_t_1()
                    .border_color(theme::edge())
                    .bg(theme::bar())
                    .rounded_b_xl()
                    .child(
                        primary("changelog-close", "Close")
                            .on_click(cx.listener(|this, _, window, cx| this.close_changelog(window, cx))),
                    ),
            );
        Some(
            div()
                .id("changelog-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::backdrop())
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.close_changelog(window, cx)))
                .child(panel)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_released_versions_newest_first() {
        let text = "# Changelog\n\n## [Unreleased]\n\n- Not yet\n\n## [1.1.0] - 2026-12-29\n\n### Fixed\n\n- A `bug` is gone.\n  It spans two lines.\n\n## [1.0.0] - 2026-12-01\n\n### Added\n\n- First\n- Second\n";
        let r = releases(text);
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].version.as_str(), r[0].date.as_str()), ("1.1.0", "2026-12-29"));
        assert_eq!(r[0].sections, vec![("Fixed".to_string(), vec!["A `bug` is gone. It spans two lines.".to_string()])]);
        assert_eq!(r[1].sections[0].1.len(), 2);
    }

    #[test]
    fn the_built_in_changelog_has_this_version() {
        assert!(releases(CHANGELOG).iter().any(|r| r.version == VERSION), "add {VERSION} to CHANGELOG.md");
    }
}
