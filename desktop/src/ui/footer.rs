//! Status bar: account usage per agent profile, with a refresh button and
//! the time of the last good reading.

use crate::icons::provider_icon;
use super::footer_menu::DraggedAccount;
use super::Superior;
use crate::theme;
use crate::usage::{now_ms, UsageReading, UsageStatus};
use gpui::{div, prelude::*, px, AnyElement, Context, Window};

/// Percent of the limit that is still available.
pub(super) fn remaining(used: f64) -> f64 {
    (100.0 - used).clamp(0.0, 100.0)
}

/// "2h13m", "4d3h", "45m" until a reset time.
pub fn until(reset_ms: i64) -> Option<String> {
    let minutes = (reset_ms - now_ms()) / 60_000;
    if minutes <= 0 {
        return None;
    }
    let (d, h, m) = (minutes / 1440, (minutes % 1440) / 60, minutes % 60);
    Some(if d > 0 {
        format!("{d}d{h}h")
    } else if h > 0 {
        format!("{h}h{m:02}m")
    } else {
        format!("{m}m")
    })
}

/// Below this much left, the chip also shows when the window resets.
const LOW_LEFT: f64 = 20.0;

/// A short bar of what is left, colored by how much is used.
fn meter(used: f64) -> gpui::Div {
    let color = theme::usage_color(used);
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_1()
        .child(
            div()
                .w(px(26.0))
                .h(px(4.0))
                .rounded_full()
                .bg(theme::edge())
                .child(div().h_full().rounded_full().bg(color).w(gpui::relative((remaining(used) / 100.0) as f32))),
        )
        .child(div().text_color(color).font_weight(gpui::FontWeight::MEDIUM).child(format!("{:.0}%", remaining(used))))
}

/// Short words for states that have no numbers.
fn status_text(status: UsageStatus) -> (&'static str, &'static str) {
    match status {
        UsageStatus::RateLimited => ("⚠", "limited"),
        UsageStatus::Expired => ("⚠", "sign in again"),
        UsageStatus::NotSignedIn => ("○", "signed out"),
        UsageStatus::Unavailable => ("⚠", "offline"),
        UsageStatus::NoData => ("·", "no data"),
        UsageStatus::Ready => ("", ""),
    }
}

impl Superior {
    /// 5h / 7d meters of one profile from the data already read for the
    /// footer (no request). Hover shows the detail card.
    pub(super) fn usage_meters(&self, profile: &str, id: impl Into<gpui::ElementId>, cx: &mut Context<Self>) -> Option<AnyElement> {
        let reading = self.usage.get(profile)?;
        let stale = self.usage_meta.get(profile).is_some_and(|m| m.error.is_some());
        let mut row = div()
            .id(id)
            .flex()
            .flex_none()
            .items_center()
            .gap_1p5()
            .px_1p5()
            .rounded_md()
            .text_xs()
            .text_color(theme::fg_muted())
            .hover(|s| s.bg(theme::hover()))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .hoverable_tooltip(super::usage_card::card(cx.entity().downgrade(), profile.to_string()));
        if reading.status != UsageStatus::Ready {
            let (glyph, text) = status_text(reading.status);
            return Some(row.child(div().flex().gap_1().text_color(theme::warn()).child(glyph).child(text)).into_any_element());
        }
        for w in shown_windows(reading, true) {
            row = row.child(w.label.clone()).child(meter(w.used_percent));
            if let Some(reset) = w.resets_at.and_then(until).filter(|_| remaining(w.used_percent) < LOW_LEFT) {
                row = row.child(div().text_color(theme::warn()).child(format!("↻{reset}")));
            }
        }
        Some(row.when(stale, |el| el.opacity(0.55)).into_any_element())
    }

    pub(super) fn render_footer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let shown: Vec<_> = super::footer_menu::ordered(&self.state.profiles, &self.state.footer_order)
            .into_iter()
            .filter(|p| p.show_usage && p.provider.has_usage())
            .cloned()
            .collect();
        // Show names while everything fits; otherwise only logo + 5h / 7d meters.
        let full_width: f32 = shown.iter().map(|p| chip_width(&p.label(), self.usage.get(&p.id), false)).sum();
        let compact = full_width + 160.0 > f32::from(window.viewport_size().width);
        let chips = shown.into_iter().enumerate().map(|(ix, profile)| {
            let reading = self.usage.get(&profile.id);
            let stale = self.usage_meta.get(&profile.id).is_some_and(|m| m.error.is_some());
            let mut chip = div()
                .id(("usage-chip", ix))
                .flex()
                .flex_none()
                .items_center()
                .gap_1p5()
                .h(px(20.0))
                .px_1p5()
                .rounded_md()
                .cursor_grab()
                .hover(|s| s.bg(theme::hover()))
                .drag_over::<DraggedAccount>(|s, _, _, _| s.bg(theme::accent_bg()))
                .on_drag(DraggedAccount { id: profile.id.clone(), label: profile.label().into() }, |d, _, _, cx| {
                    let label = d.label.clone();
                    cx.new(|_| super::panes_view::DragPreview(label))
                })
                .on_drop(cx.listener({
                    let onto = profile.id.clone();
                    move |this, dragged: &DraggedAccount, _, cx| this.move_footer_account(&dragged.id, &onto, cx)
                }))
                .child(provider_icon(profile.provider, 12.0))
                .hoverable_tooltip(super::usage_card::card(cx.entity().downgrade(), profile.id.clone()));
            if !compact {
                chip = chip.child(div().text_color(theme::fg_dim()).child(profile.label()));
            }
            if stale && reading.is_some_and(|r| r.status == UsageStatus::Ready) {
                chip = chip.opacity(0.55);
            }
            match reading {
                Some(r) if r.status == UsageStatus::Ready => {
                    for w in shown_windows(r, compact) {
                        chip = chip.child(div().pl_0p5().text_color(theme::fg_muted()).child(w.label.clone())).child(meter(w.used_percent));
                        let low = remaining(w.used_percent) < LOW_LEFT;
                        if let Some(reset) = w.resets_at.and_then(until).filter(|_| low) {
                            chip = chip.child(div().text_color(theme::warn()).child(reset));
                        }
                    }
                }
                Some(r) => {
                    let (glyph, text) = status_text(r.status);
                    let color = if r.status == UsageStatus::NoData { theme::fg_muted() } else { theme::warn() };
                    chip = chip.child(div().flex().gap_1().text_color(color).child(glyph).when(!compact, |el| el.child(text)));
                }
                None => chip = chip.child(div().text_color(theme::fg_muted()).child("…")),
            }
            chip.into_any_element()
        });
        // Thin separators between accounts.
        let mut items: Vec<AnyElement> = Vec::new();
        for (ix, chip) in chips.enumerate() {
            if ix > 0 {
                items.push(div().flex_none().w(px(1.0)).h(px(12.0)).bg(theme::edge()).into_any_element());
            }
            items.push(chip);
        }
        let updated = self.usage_meta.values().filter_map(|m| m.last_good).max();
        let status = if self.usage_loading {
            "Refreshing…".to_string()
        } else {
            updated.map(|t| format!("Updated {}", crate::gitdata::relative_time(t / 1000, now_ms() / 1000))).unwrap_or_default()
        };

        div()
            .id("usage")
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .h(px(28.0))
            .px_2()
            .bg(theme::bar_fill())
            .border_t_1()
            .border_color(theme::edge())
            .text_xs()
            .text_color(theme::fg_muted())
            .child(
                div()
                    .id("usage-refresh")
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(20.0))
                    .rounded_md()
                    .cursor_pointer()
                    .text_color(if self.usage_loading { theme::accent() } else { theme::fg_muted() })
                    .hover(|s| s.bg(theme::hover()).text_color(theme::fg()))
                    .tooltip(super::widgets::Tooltip::text("Refresh usage (each account at most once a minute)"))
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_usage(crate::usage_cache::Refresh::Manual, cx)))
                    .child("↻"),
            )
            .child(
                div()
                    .id("usage-chips")
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap_1()
                    .overflow_x_scroll()
                    .children(items),
            )
            .child(
                div()
                    .id("usage-menu")
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .ml_1()
                    .px_1p5()
                    .h(px(20.0))
                    .rounded_md()
                    .cursor_pointer()
                    .text_color(if self.footer_menu { theme::fg() } else { theme::fg_muted() })
                    .when(self.footer_menu, |el| el.bg(theme::hover()))
                    .hover(|s| s.bg(theme::hover()).text_color(theme::fg()))
                    .tooltip(super::widgets::Tooltip::text("Choose the accounts in the footer"))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_footer_menu(cx)))
                    .child(if status.is_empty() { "Accounts".to_string() } else { status })
                    .child("▾"),
            )
            .into_any_element()
    }
}

fn shown_windows(r: &UsageReading, compact: bool) -> impl Iterator<Item = &crate::usage::UsageWindow> {
    r.windows.iter().filter(move |w| !compact || w.label == "5h" || w.label == "7d")
}

/// Rough pixel width of a chip at the footer's 12px text size.
fn chip_width(label: &str, reading: Option<&UsageReading>, compact: bool) -> f32 {
    const CH: f32 = 6.8;
    let mut w = 12.0 + 12.0 + 10.0;
    if !compact {
        w += 6.0 + label.chars().count() as f32 * CH;
    }
    match reading {
        Some(r) if r.status == UsageStatus::Ready => {
            for win in shown_windows(r, compact) {
                w += 8.0 + win.label.chars().count() as f32 * CH + 30.0 + 4.0 * CH;
                if remaining(win.used_percent) < LOW_LEFT {
                    w += 5.0 * CH;
                }
            }
        }
        Some(r) => w += 16.0 + status_text(r.status).1.len() as f32 * CH,
        None => w += 12.0,
    }
    w
}

#[cfg(test)]
mod tests {
    use super::until;
    use crate::usage::now_ms;

    #[test]
    fn shows_remaining_percent() {
        assert_eq!(super::remaining(20.0), 80.0);
        assert_eq!(super::remaining(100.0), 0.0);
        assert_eq!(super::remaining(120.0), 0.0);
    }

    #[test]
    fn formats_remaining_time() {
        assert_eq!(until(now_ms() - 1000), None);
        assert_eq!(until(now_ms() + 45 * 60_000 + 30_000).as_deref(), Some("45m"));
        assert_eq!(until(now_ms() + 133 * 60_000 + 30_000).as_deref(), Some("2h13m"));
        assert_eq!(until(now_ms() + (2 * 1440 + 60) * 60_000 + 30_000).as_deref(), Some("2d1h"));
    }
}
