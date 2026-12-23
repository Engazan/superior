//! Settings → Mobile: phone access through the relay, pairing with a QR
//! code, paired phones, and importing the Electron app's pairing.

use super::settings_kit::{self, block, empty_state, group, icon_tile, setting, wrap_row};
use super::widgets::{button, outlined, toggle};
use super::Superior;
use crate::icons::icon;
use crate::relay::store;
use crate::theme;
use crate::usage::now_ms;
use gpui::{canvas, div, fill, point, prelude::*, px, size, AnyElement, Bounds, ClipboardItem, Context, FontWeight};

/// A QR code drawn as squares on a white tile.
fn qr(data: &str) -> AnyElement {
    let Ok(code) = qrcode::QrCode::with_error_correction_level(data.as_bytes(), qrcode::EcLevel::M) else {
        return div().child("Cannot draw the code.").into_any_element();
    };
    let width = code.width();
    let dark: Vec<bool> = code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect();
    let module = 4.0f32;
    let quiet = 4usize;
    let side = (width + quiet * 2) as f32 * module;
    div()
        .flex_none()
        .p_1()
        .rounded_xl()
        .border_1()
        .border_color(theme::edge())
        .bg(gpui::white())
        .shadow_xs()
        .child(div().w(px(side)).h(px(side)).child(
            canvas(
                |_, _, _| (),
                move |bounds: Bounds<gpui::Pixels>, _, window, _| {
                    for (i, on) in dark.iter().enumerate() {
                        if !on {
                            continue;
                        }
                        let (x, y) = ((i % width + quiet) as f32 * module, (i / width + quiet) as f32 * module);
                        let origin = point(bounds.origin.x + px(x), bounds.origin.y + px(y));
                        window.paint_quad(fill(Bounds::new(origin, size(px(module), px(module))), gpui::black()));
                    }
                },
            )
            .size_full(),
        ))
        .into_any_element()
}

impl Superior {
    pub(super) fn render_mobile_settings(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let r = &self.relay;
        let enabled = r.config.enabled;
        let status = if !enabled {
            ("Off".to_string(), theme::fg_muted())
        } else if r.connected {
            ("Connected to the relay".to_string(), theme::status())
        } else if let Some(err) = &r.error {
            (format!("Not connected: {err}"), theme::danger())
        } else {
            ("Connecting…".to_string(), theme::warn())
        };
        let access = group(
            "Phone access",
            Some("Superior Mobile shows your terminals, agents and usage, and can type and start terminals. Traffic is end-to-end encrypted; the relay only passes it on."),
            vec![
                setting(
                    "Allow phone access",
                    "Keeps a connection to the relay while Superior runs.",
                    toggle("relay-enabled", enabled).on_click(cx.listener(move |this, _, _, cx| this.relay_set_enabled(!enabled, cx))),
                ),
                setting("Status", r.config.url(), settings_kit::status(status.0, status.1)),
                {
                    let notify = r.config.notify;
                    setting(
                        "Notify the phone",
                        "A push when an agent waits for you or is done, while Superior Mobile is closed. It has no terminal text.",
                        toggle("relay-notify", notify).on_click(cx.listener(move |this, _, _, cx| this.relay_set_notify(!notify, cx))),
                    )
                },
            ],
        );

        let invite = r.invite.as_ref().filter(|i| i.expires_at > now_ms());
        let pairing = match invite {
            Some(inv) => {
                let data = inv.pairing.clone();
                let left = (inv.expires_at - now_ms()).max(0) / 1000;
                let step = |n: usize, text: &str| {
                    div()
                        .flex()
                        .items_start()
                        .gap_2p5()
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .size(px(20.0))
                                .rounded_full()
                                .bg(theme::accent_bg())
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::accent())
                                .child(n.to_string()),
                        )
                        .child(div().pt(px(1.0)).text_sm().child(text.to_string()))
                };
                let info = div()
                    .flex()
                    .flex_col()
                    .flex_grow()
                    .flex_basis(px(240.0))
                    .min_w_0()
                    .gap_3()
                    .child(div().text_base().font_weight(FontWeight::SEMIBOLD).child("Scan with Superior Mobile"))
                    .child(step(1, "Open Superior Mobile on your phone."))
                    .child(step(2, "Tap Scan QR code."))
                    .child(step(3, "Point the camera at this code."))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(settings_kit::status(format!("Expires in {}:{:02}", left / 60, left % 60), theme::warn()))
                            .child(div().text_xs().text_color(theme::fg_muted()).child("Keep the code private.")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                outlined("copy-pairing", "Copy pairing data")
                                    .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(data.clone()))),
                            )
                            .child(button("cancel-pairing", "Cancel").on_click(cx.listener(|this, _, _, cx| this.relay_cancel_invite(cx)))),
                    );
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_center()
                    .gap_x_8()
                    .gap_y_5()
                    .px_6()
                    .py_6()
                    .child(qr(&inv.pairing))
                    .child(info)
                    .into_any_element()
            }
            None => setting(
                "Pair a phone",
                if r.connected { "Shows a QR code for the Superior Mobile app." } else { "Turn on phone access first." },
                outlined("relay-invite", "Show QR code")
                    .when(!r.connected, |el| el.opacity(0.5).cursor_default())
                    .when(r.connected, |el| el.on_click(cx.listener(|this, _, _, cx| this.relay_invite(cx)))),
            ),
        };

        let mut phones: Vec<AnyElement> = r
            .config
            .devices
            .iter()
            .enumerate()
            // A phone shows once it scanned its code; until then it is only an invite.
            .filter(|(_, d)| d.paired)
            .map(|(ix, d)| {
                let id = d.id.clone();
                let name = d.name.clone().unwrap_or_else(|| format!("Phone {}", ix + 1));
                let main = div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .min_w_0()
                    .child(icon_tile(icon("smartphone", 16.0, theme::accent()), true))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(div().font_weight(FontWeight::MEDIUM).child(name))
                            .child(div().text_xs().text_color(theme::fg_muted()).child("Paired")),
                    );
                let trailing = if r.removing(&d.id) {
                        div().text_xs().text_color(theme::fg_muted()).child("Removing…").into_any_element()
                    } else {
                        button(("relay-revoke", ix), "Remove").on_click(cx.listener(move |this, _, _, cx| this.relay_revoke(&id, cx))).into_any_element()
                    };
                div().px_4().py_3().child(wrap_row(main, trailing)).into_any_element()
            })
            .collect();
        if phones.is_empty() && invite.is_none() {
            phones.push(empty_state("smartphone", "No phones yet", "Pair a phone to follow and answer your agents away from the desk.", None));
        }
        phones.insert(0, pairing);
        if let Some(message) = &r.message {
            phones.push(block(div().text_xs().text_color(theme::danger()).child(message.clone())));
        }
        let devices = group("Phones", None, phones);

        let mut out = vec![access, devices];
        let electron = store::load_electron();
        if let Some(e) = electron.filter(|e| e.host_id != r.config.host_id) {
            out.push(group(
                "Superior (Electron) pairing",
                Some("Phones paired with the Electron app can connect here without scanning again. Keep phone access on in only one of the two apps."),
                vec![setting(
                    &format!("{} paired phone(s) found", e.devices.len()),
                    "Uses the same host identity as the Electron app.",
                    outlined("relay-import", "Use this pairing").on_click(cx.listener(|this, _, _, cx| this.relay_import_electron(cx))),
                )],
            ));
        }
        out
    }
}
