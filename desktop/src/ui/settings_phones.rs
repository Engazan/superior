//! Settings → Mobile: one paired phone, with its name, model and system,
//! and a field to rename it.

use super::settings_kit::{icon_tile, wrap_row};
use super::text_field::TextField;
use super::widgets::{button, outlined};
use super::Superior;
use crate::icons::icon;
use crate::relay::store::{self, Device};
use crate::theme;
use gpui::{div, prelude::*, AnyElement, Context, FocusHandle, FontWeight, KeyDownEvent, Window};

/// The name field of a phone while the user renames it.
pub struct PhoneRename {
    device: String,
    field: TextField,
    focus: FocusHandle,
}

impl Superior {
    fn start_phone_rename(&mut self, device: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((ix, d)) = self.relay.config.devices.iter().enumerate().find(|(_, d)| d.id == device) else { return };
        let rename = PhoneRename {
            device: device.to_string(),
            field: TextField { text: d.label(ix), ..TextField::default() },
            focus: cx.focus_handle(),
        };
        window.focus(&rename.focus, cx);
        self.phone_rename = Some(rename);
        cx.notify();
    }

    /// Keep the typed name; an empty name shows the phone's own name again.
    fn save_phone_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rename) = self.phone_rename.take() else { return };
        let typed = store::clean_label(&rename.field.text);
        if let Some(d) = self.relay.config.device_mut(&rename.device) {
            // A name equal to the phone's own name is no custom name.
            d.name = typed.filter(|t| d.device_name.as_ref() != Some(t) && d.model.as_ref() != Some(t));
            store::save(&self.relay.config);
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    fn phone_rename_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        match k.key.as_str() {
            "enter" => self.save_phone_rename(window, cx),
            "escape" => {
                self.phone_rename = None;
                self.focus_active(window, cx);
            }
            _ => {
                let Some(rename) = self.phone_rename.as_mut() else { return };
                if !rename.field.key(k, cx) {
                    return;
                }
                if rename.field.text.chars().count() > store::DEVICE_LABEL_MAX {
                    rename.field.text = rename.field.text.chars().take(store::DEVICE_LABEL_MAX).collect();
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// One paired phone: name, model and system, Rename and Remove.
    pub(super) fn render_phone(&self, ix: usize, d: &Device, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let id = d.id.clone();
        let renaming = self.phone_rename.as_ref().filter(|r| r.device == d.id);
        let details = match d.details() {
            Some(details) => format!("{details} · Paired"),
            None => "Paired".to_string(),
        };
        let title = match renaming {
            Some(rename) => div()
                .id(("phone-name", ix))
                .w_full()
                .max_w(gpui::px(280.0))
                .track_focus(&rename.focus)
                .on_key_down(cx.listener(Self::phone_rename_key))
                .child(rename.field.render_field("Phone name", rename.focus.is_focused(window)))
                .into_any_element(),
            None => div().font_weight(FontWeight::MEDIUM).child(d.label(ix)).into_any_element(),
        };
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
                    .gap_0p5()
                    .child(title)
                    .child(div().text_xs().text_color(theme::fg_muted()).child(if renaming.is_some() {
                        "Enter saves. Esc cancels. Leave it empty to use the phone's own name.".to_string()
                    } else {
                        details
                    })),
            );
        let trailing = if self.relay.removing(&d.id) {
            div().text_xs().text_color(theme::fg_muted()).child("Removing…").into_any_element()
        } else if renaming.is_some() {
            div()
                .flex()
                .gap_2()
                .child(outlined(("phone-save", ix), "Save").on_click(cx.listener(|this, _, window, cx| this.save_phone_rename(window, cx))))
                .child(button(("phone-cancel", ix), "Cancel").on_click(cx.listener(|this, _, window, cx| {
                    this.phone_rename = None;
                    this.focus_active(window, cx);
                    cx.notify();
                })))
                .into_any_element()
        } else {
            let rename_id = id.clone();
            div()
                .flex()
                .gap_2()
                .child(
                    button(("phone-rename", ix), "Rename")
                        .on_click(cx.listener(move |this, _, window, cx| this.start_phone_rename(&rename_id, window, cx))),
                )
                .child(button(("relay-revoke", ix), "Remove").on_click(cx.listener(move |this, _, _, cx| this.relay_revoke(&id, cx))))
                .into_any_element()
        };
        div().px_4().py_3().child(wrap_row(main, trailing)).into_any_element()
    }
}
