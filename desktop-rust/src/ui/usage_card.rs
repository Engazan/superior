//! Hover card of a footer usage chip: plan, every limit window with its
//! reset time, and for Codex the free resets with a "Reset" button.

use super::footer::{remaining, until};
use super::Superior;
use crate::icons::provider_icon;
use crate::theme;
use crate::usage::UsageStatus;
use crate::usage_reset::{self, ResetOutcome};
use gpui::{div, prelude::*, px, relative, AnyView, App, Context, FontWeight, Hsla, WeakEntity, Window};

/// Reset flow of one profile: ask to confirm, run, then show the result.
#[derive(Default)]
pub struct ResetUi {
    pub confirming: bool,
    pub busy: bool,
    /// (success, message)
    pub message: Option<(bool, String)>,
}

pub struct UsageCard {
    app: WeakEntity<Superior>,
    profile: String,
}

/// Builder for `hoverable_tooltip`: the card follows app changes while open.
pub fn card(app: WeakEntity<Superior>, profile: String) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_, cx| {
        let app = app.clone();
        let profile = profile.clone();
        cx.new(|cx| {
            if let Some(strong) = app.upgrade() {
                cx.observe(&strong, |_, _, cx| cx.notify()).detach();
            }
            UsageCard { app, profile }
        })
        .into()
    }
}

fn button(id: &'static str, label: &'static str, color: Hsla, filled: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px_2p5()
        .py_1()
        .rounded_md()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .when(filled, |el| el.bg(color).text_color(gpui::white()))
        .when(!filled, |el| el.border_1().border_color(theme::edge()).text_color(color))
        .hover(|s| s.opacity(0.85))
        .child(label)
}

impl Superior {
    fn confirm_reset(&mut self, profile_id: &str, cx: &mut Context<Self>) {
        let Some(profile) = self.state.profiles.iter().find(|p| p.id == profile_id).cloned() else { return };
        let Some(fp) = self.usage.get(profile_id).and_then(|r| r.fingerprint.clone()) else { return };
        let ui = self.usage_reset.entry(profile_id.to_string()).or_default();
        if ui.busy {
            return;
        }
        ui.busy = true;
        ui.confirming = false;
        ui.message = None;
        // One key per account until the server gives a final answer.
        let key = self.reset_keys.entry(fp.clone()).or_insert_with(|| uuid::Uuid::new_v4().to_string()).clone();
        cx.notify();
        let dir = profile.dir.clone();
        let task = cx.background_executor().spawn({
            let fp = fp.clone();
            async move { usage_reset::consume(&dir, &fp, &key) }
        });
        let id = profile_id.to_string();
        cx.spawn(async move |this, cx| {
            let outcome = task.await;
            let _ = this.update(cx, |this, cx| {
                if !outcome.retry_safe() {
                    this.reset_keys.remove(&fp);
                }
                let ui = this.usage_reset.entry(id).or_default();
                ui.busy = false;
                ui.message = Some((matches!(outcome, ResetOutcome::Reset | ResetOutcome::AlreadyRedeemed), outcome.message().to_string()));
                this.refresh_usage(crate::usage_cache::Refresh::Now, cx);
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for UsageCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frame = div()
            .w(px(300.0))
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_lg()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::edge())
            .shadow_lg()
            .text_xs()
            .text_color(theme::fg());
        let Some(app) = self.app.upgrade() else { return frame };
        let app = app.read(cx);
        let Some(profile) = app.state.profiles.iter().find(|p| p.id == self.profile).cloned() else { return frame };
        let reading = app.usage.get(&self.profile).cloned();
        let stale = app.usage_staleness(&self.profile);
        let reset_ui = app.usage_reset.get(&self.profile).map(|u| (u.confirming, u.busy, u.message.clone()));

        let header = div()
            .flex()
            .items_center()
            .gap_2()
            .child(provider_icon(profile.provider, 16.0))
            .child(div().flex_1().min_w_0().truncate().text_sm().font_weight(FontWeight::SEMIBOLD).child(profile.label()))
            .children(reading.as_ref().and_then(|r| r.plan.clone()).map(|plan| {
                div().px_1p5().rounded_sm().bg(theme::hover()).text_color(theme::fg_dim()).child(plan)
            }));
        let frame = frame.child(header).child(div().truncate().text_color(theme::fg_muted()).child(super::sidebar::tilde(&profile.dir)));

        let frame = frame.children(stale.map(|text| div().text_color(theme::warn()).child(text)));
        let Some(reading) = reading else {
            return frame.child(div().text_color(theme::fg_muted()).child("Loading usage…"));
        };
        if reading.status != UsageStatus::Ready {
            return frame.child(div().text_color(theme::warn()).child(format!("Usage: {}", reading.status.label())));
        }
        let windows = reading.windows.iter().map(|w| {
            let color = theme::usage_color(w.used_percent);
            let reset = match w.resets_at {
                Some(t) => until(t).map(|u| format!("Resets in {u}")).unwrap_or_else(|| "Resets now".into()),
                None => "No reset time".into(),
            };
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(w.label.clone()))
                        .child(div().text_color(color).child(format!("{:.0}% left", remaining(w.used_percent)))),
                )
                .child(
                    div()
                        .h(px(5.0))
                        .w_full()
                        .rounded_full()
                        .bg(theme::hover())
                        .child(div().h_full().rounded_full().bg(color).w(relative((remaining(w.used_percent) / 100.0) as f32))),
                )
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .text_color(theme::fg_muted())
                        .child(format!("{:.0}% used", w.used_percent))
                        .child(reset),
                )
        });
        let mut frame = frame.child(div().flex().flex_col().gap_2p5().pt_1().children(windows));

        if profile.provider == crate::agents::Provider::Codex {
            let (confirming, busy, message) = reset_ui.unwrap_or((false, false, None));
            let credits = reading.reset_credits.clone();
            let available = credits.as_ref().map_or(0, |c| c.available);
            let summary = match &credits {
                None => "Free resets: unknown".to_string(),
                Some(c) if c.available == 0 => "Free resets: none available".to_string(),
                Some(c) => format!("Free resets: {} available", c.available),
            };
            let expiries: Vec<String> = credits
                .iter()
                .flat_map(|c| c.expires.iter())
                .map(|e| match e.and_then(until) {
                    Some(u) => format!("One expires in {u}"),
                    None => "One has no expiry date".into(),
                })
                .collect();
            let can_reset = available > 0 && reading.fingerprint.is_some();
            let profile_id = self.profile.clone();
            let confirm_id = self.profile.clone();
            let cancel_id = self.profile.clone();
            let actions = if busy {
                div().text_color(theme::fg_muted()).child("Resetting…").into_any_element()
            } else if confirming {
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(div().text_color(theme::warn()).child("This uses one free reset for this account. Other profiles of the same account share the limits."))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(button("reset-confirm", "Confirm reset", theme::danger(), true).on_click(cx.listener(move |card, _, _, cx| {
                                let id = confirm_id.clone();
                                let _ = card.app.update(cx, |this, cx| this.confirm_reset(&id, cx));
                            })))
                            .child(button("reset-cancel", "Cancel", theme::fg_dim(), false).on_click(cx.listener(move |card, _, _, cx| {
                                let id = cancel_id.clone();
                                let _ = card.app.update(cx, |this, cx| {
                                    this.usage_reset.entry(id).or_default().confirming = false;
                                    cx.notify();
                                });
                            }))),
                    )
                    .into_any_element()
            } else if can_reset {
                div().flex().child(button("reset-start", "Reset", theme::accent(), true)
                    .on_click(cx.listener(move |card, _, _, cx| {
                        let id = profile_id.clone();
                        let _ = card.app.update(cx, |this, cx| {
                            let ui = this.usage_reset.entry(id).or_default();
                            ui.confirming = true;
                            ui.message = None;
                            cx.notify();
                        });
                    })))
                    .into_any_element()
            } else {
                div().into_any_element()
            };
            frame = frame.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .pt_2()
                    .border_t_1()
                    .border_color(theme::edge())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(summary)),
                    )
                    .children(expiries.into_iter().map(|e| div().text_color(theme::fg_muted()).child(e)))
                    .child(actions)
                    .children(message.map(|(ok, text)| div().text_color(if ok { theme::status() } else { theme::danger() }).child(text))),
            );
        }
        frame
    }
}
