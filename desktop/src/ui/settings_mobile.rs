//! Settings → Mobile: phone access through the relay, the text of the
//! pushes, pairing with a QR code, paired phones, and importing the
//! Electron app's pairing.

use super::settings_kit::{self, block, empty_state, group, icon_tile, seg, segs, setting, wrap_row};
use super::widgets::{button, outlined, toggle};
use super::Superior;
use crate::icons::icon;
use crate::relay::store;
use crate::theme;
use crate::usage::now_ms;
use super::text_field::TextField;
use gpui::{
    canvas, div, fill, point, prelude::*, px, size, AnyElement, Bounds, ClipboardItem, Context, FocusHandle, FontWeight, KeyDownEvent,
    Window,
};

/// The default push text in English, as the relay sends it (the relay
/// translates it to the phone's language).
const DEFAULT_PUSH: [&str; 4] = ["An agent waits for you", "Open Superior to answer.", "An agent finished", "Open Superior to see the result."];

/// The push text fields while the user edits them.
pub struct PushTextForm {
    fields: [TextField; 4],
    selected: usize,
    focus: FocusHandle,
}

/// The longest text of push field `index` (titles are 0 and 2).
fn push_max(index: usize) -> usize {
    if index.is_multiple_of(2) { store::PUSH_TITLE_MAX } else { store::PUSH_BODY_MAX }
}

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
    fn open_push_text(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let form = self.push_text_form.get_or_insert_with(|| PushTextForm {
            fields: self.relay.config.push_text.lines().map(|line| TextField { text: line.clone(), ..TextField::default() }),
            selected: index,
            focus: cx.focus_handle(),
        });
        form.selected = index;
        window.focus(&form.focus, cx);
        cx.notify();
    }

    fn push_text_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.push_text_form.as_mut() else { return };
        let k = &event.keystroke;
        match k.key.as_str() {
            "escape" | "enter" => {
                self.push_text_form = None;
                self.focus_active(window, cx);
            }
            "tab" => {
                form.selected = if k.modifiers.shift { (form.selected + 3) % 4 } else { (form.selected + 1) % 4 };
                // Show the kind of push whose field has the focus.
                self.push_text_kind = form.selected - form.selected % 2;
            }
            _ => {
                let index = form.selected;
                let field = &mut form.fields[index];
                if !field.key(k, cx) {
                    return;
                }
                if field.text.chars().count() > push_max(index) {
                    field.text = field.text.chars().take(push_max(index)).collect();
                }
                *self.relay.config.push_text.line_mut(index) = field.text.clone();
                store::save(&self.relay.config);
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn reset_push_text(&mut self, cx: &mut Context<Self>) {
        self.relay.config.push_text = store::PushText::default();
        self.push_text_form = None;
        store::save(&self.relay.config);
        cx.notify();
    }

    /// Title and message fields for one kind of push, with a preview.
    fn render_push_kind(&self, first: usize, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let form = self.push_text_form.as_ref();
        let focused = form.is_some_and(|f| f.focus.is_focused(window));
        let lines = self.relay.config.push_text.lines();
        let field = |index: usize, label: &'static str, cx: &mut Context<Self>| {
            let active = focused && form.is_some_and(|f| f.selected == index);
            let input = match form {
                Some(f) => f.fields[index].render_field(DEFAULT_PUSH[index], active),
                None => TextField { text: lines[index].clone(), ..TextField::default() }.render_field(DEFAULT_PUSH[index], false),
            };
            let count = lines[index].chars().count();
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .text_xs()
                        .child(div().text_color(theme::fg_dim()).child(label))
                        .when(active, |el| el.child(div().text_color(theme::fg_muted()).child(format!("{count}/{}", push_max(index))))),
                )
                .child(
                    div()
                        .id(("push-text", index))
                        .cursor_text()
                        .on_click(cx.listener(move |this, _, window, cx| this.open_push_text(index, window, cx)))
                        .child(input),
                )
        };
        // The preview fills the names with examples.
        let workspace = self.state.active().map(|w| w.name.clone()).unwrap_or_else(|| "my-app".into());
        let shown = |index: usize| {
            store::fill_push_line(lines[index], &workspace, "Claude Code", push_max(index)).unwrap_or_else(|| DEFAULT_PUSH[index].to_string())
        };
        let preview = div()
            .flex()
            .items_start()
            .gap_2p5()
            .p_3()
            .rounded_xl()
            .bg(theme::hover())
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(28.0))
                    .rounded_lg()
                    .bg(theme::accent())
                    .text_color(gpui::white())
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .child("S"),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_grow_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(div().flex().justify_between().gap_2().text_xs().text_color(theme::fg_muted()).child("SUPERIOR").child("now"))
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(shown(first)))
                    .child(div().text_sm().text_color(theme::fg_dim()).child(shown(first + 1))),
            );
        div()
            .flex()
            .flex_col()
            .w_full()
            .gap_3()
            .child(field(first, "Title", cx))
            .child(field(first + 1, "Message", cx))
            .child(preview)
            .into_any_element()
    }

    /// The editor of the push text, under "Notify the phone".
    fn render_push_text(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let custom = !self.relay.config.push_text.is_default();
        let editor = div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(div().font_weight(FontWeight::MEDIUM).child("Notification text"))
                            .child(
                                button("reset-push-text", "Use default text")
                                    .when(!custom, |el| el.opacity(0.5).cursor_default())
                                    .when(custom, |el| el.on_click(cx.listener(|this, _, _, cx| this.reset_push_text(cx)))),
                            ),
                    )
                    .child(div().text_xs().text_color(theme::fg_muted()).child(
                        "Empty fields keep the default text in the phone's language. {workspace} and {terminal} add the names of the workspace and the terminal.",
                    )),
            )
            // One kind of push at a time, so the fields fit a narrow window.
            .child(div().flex().child(segs([("When an agent waits", 0usize), ("When an agent is done", 2)].map(|(label, first)| {
                seg(("push-kind", first), label, self.push_text_kind == first).on_click(cx.listener(move |this, _, _, cx| {
                    this.push_text_kind = first;
                    cx.notify();
                }))
            }))))
            .child(self.render_push_kind(self.push_text_kind, window, cx))
            .child(
                div()
                    .text_xs()
                    .text_color(theme::fg_muted())
                    .child("Apple or Google and the Expo push service carry this text. Keep secrets out of it."),
            );
        let wrapper = div().id("push-text-editor").flex().flex_col().px_4().py_4();
        match self.push_text_form.as_ref() {
            Some(form) => wrapper.track_focus(&form.focus).on_key_down(cx.listener(Self::push_text_key)).child(editor),
            None => wrapper.child(editor),
        }
        .into_any_element()
    }

    pub(super) fn render_mobile_settings(&mut self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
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
            ]
            .into_iter()
            .chain(self.relay.config.notify.then(|| {
                let on = r.config.notify_self_started;
                setting(
                    "Notify about turns the agent starts",
                    "Scheduled tasks, /loop and background work. When off, \"done\" comes only after your input.",
                    toggle("relay-notify-self", on).on_click(cx.listener(move |this, _, _, cx| this.relay_set_notify_self_started(!on, cx))),
                )
            }))
            .chain(self.relay.config.notify.then(|| self.render_push_text(window, cx)))
            .collect(),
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
                    .flex_grow_1()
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
