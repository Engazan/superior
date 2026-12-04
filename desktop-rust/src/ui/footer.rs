//! Status bar: workspace, branch, terminal count and account usage per profile.

use super::widgets::{badge, Tooltip};
use crate::icons::provider_icon;
use super::Superior;
use crate::theme;
use crate::usage::{now_ms, UsageReading, UsageStatus};
use gpui::{div, prelude::*, px, AnyElement, Context, Window};

/// Percent of the limit that is still available.
fn remaining(used: f64) -> f64 {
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

/// Full detail for the hover tooltip of a usage chip.
fn tooltip_text(label: &str, reading: Option<&UsageReading>) -> String {
    let Some(r) = reading else { return format!("{label}: loading…") };
    if r.status != UsageStatus::Ready {
        return format!("{label}: {}", r.status.label());
    }
    let mut parts = vec![match &r.plan {
        Some(plan) => format!("{label} ({plan})"),
        None => label.to_string(),
    }];
    for w in &r.windows {
        let reset = w.resets_at.and_then(until).map(|t| format!(", resets in {t}")).unwrap_or_default();
        parts.push(format!("{}: {:.0}% left ({:.0}% used){reset}", w.label, remaining(w.used_percent), w.used_percent));
    }
    parts.join("\n")
}

impl Superior {
    pub(super) fn render_footer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let shown: Vec<_> = self.state.profiles.iter().filter(|p| p.show_usage).cloned().collect();
        // Show names while everything fits; otherwise only logo + 5h / 7d badges.
        let full_width: f32 = shown.iter().map(|p| chip_width(&p.label(), self.usage.get(&p.id), false)).sum();
        let compact = full_width + 48.0 > f32::from(window.viewport_size().width);
        let chips = shown.into_iter().enumerate().map(|(ix, profile)| {
            let reading = self.usage.get(&profile.id);
            let mut chip = div()
                .id(("usage-chip", ix))
                .flex()
                .flex_none()
                .items_center()
                .gap_1()
                .child(provider_icon(profile.provider, 13.0))
                .tooltip(Tooltip::text(tooltip_text(&profile.label(), reading)));
            if !compact {
                chip = chip.child(div().pl_0p5().text_color(theme::fg_dim()).child(profile.label()));
            }
            match reading {
                Some(r) if r.status == UsageStatus::Ready => {
                    for w in shown_windows(r, compact) {
                        chip = chip
                            .child(div().pl_1().text_color(theme::fg_muted()).child(w.label.clone()))
                            .child(badge(format!("{:.0}%", remaining(w.used_percent)), theme::usage_color(w.used_percent)));
                    }
                }
                Some(_) if compact => chip = chip.child(badge("–".into(), theme::fg_muted())),
                Some(r) => chip = chip.child(div().text_color(theme::fg_muted()).child(r.status.label())),
                None => chip = chip.child(div().text_color(theme::fg_muted()).child("…")),
            }
            chip
        });

        div()
            .id("usage")
            .flex()
            .flex_none()
            .items_center()
            .gap_4()
            .h(px(26.0))
            .px_3()
            .bg(theme::bar())
            .border_t_1()
            .border_color(theme::edge())
            .text_xs()
            .text_color(theme::fg_muted())
            .overflow_x_scroll()
            .cursor_pointer()
            .children(chips)
            .child(div().text_color(if self.usage_loading { theme::accent() } else { theme::fg_muted() }).child("↻"))
            .on_click(cx.listener(|this, _, _, cx| this.refresh_usage(cx)))
            .into_any_element()
    }
}

fn shown_windows(r: &UsageReading, compact: bool) -> impl Iterator<Item = &crate::usage::UsageWindow> {
    r.windows.iter().filter(move |w| !compact || w.label == "5h" || w.label == "7d")
}

/// Rough pixel width of a chip at the footer's 12px text size.
fn chip_width(label: &str, reading: Option<&UsageReading>, compact: bool) -> f32 {
    const CH: f32 = 6.8;
    let mut w = 13.0 + 16.0;
    if !compact {
        w += 6.0 + label.chars().count() as f32 * CH;
    }
    match reading {
        Some(r) if r.status == UsageStatus::Ready => {
            for win in shown_windows(r, compact) {
                w += 8.0 + win.label.chars().count() as f32 * CH + 12.0 + 4.0 * CH;
            }
        }
        Some(r) => w += 6.0 + r.status.label().len() as f32 * CH,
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
