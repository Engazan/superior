//! Settings → Terminal presets.

use super::settings_kit::{block, group};
use super::text_field::TextField;
use super::widgets::{button, outlined};
use super::Superior;
use crate::icons::terminal_icon;
use crate::state::TerminalPreset;
use crate::theme;
use gpui::{
    div, prelude::*, px, AnyElement, Context, FocusHandle, FontWeight, KeyDownEvent, MouseButton,
    PromptButton, PromptLevel, Window,
};

const FIELDS: [(&str, &str); 3] = [
    ("Name", "Development server"),
    ("Description", "Optional"),
    ("Command", "npm run dev"),
];

pub(super) struct TerminalPresetForm {
    id: Option<String>,
    fields: [TextField; FIELDS.len()],
    selected: usize,
    focus: FocusHandle,
    error: Option<&'static str>,
}

impl Superior {
    fn open_terminal_preset(
        &mut self,
        preset: Option<&TerminalPreset>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = cx.focus_handle();
        window.focus(&focus);
        let fields = preset
            .map(|p| {
                [&p.name, &p.description, &p.command].map(|text| TextField {
                    text: text.clone(),
                    ..TextField::default()
                })
            })
            .unwrap_or_default();
        self.terminal_preset_form = Some(TerminalPresetForm {
            id: preset.map(|p| p.id.clone()),
            fields,
            selected: 0,
            focus,
            error: None,
        });
        cx.notify();
    }

    fn close_terminal_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.terminal_preset_form = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    fn save_terminal_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.terminal_preset_form.as_mut() else {
            return;
        };
        let [name, description, command] = &form.fields;
        let preset = match TerminalPreset::from_fields(
            form.id.clone(),
            &name.text,
            &description.text,
            &command.text,
        ) {
            Ok(preset) => preset,
            Err(error) => {
                form.error = Some(error);
                cx.notify();
                return;
            }
        };
        if let Some(existing) = self
            .state
            .terminal_presets
            .iter_mut()
            .find(|p| p.id == preset.id)
        {
            *existing = preset;
        } else {
            self.state.terminal_presets.push(preset);
        }
        self.save();
        self.close_terminal_preset(window, cx);
    }

    fn remove_terminal_preset(
        &mut self,
        preset: &TerminalPreset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Remove {}?", preset.name),
            Some("Open terminals will keep running."),
            &[
                PromptButton::Cancel("Cancel".into()),
                PromptButton::Ok("Remove".into()),
            ],
            cx,
        );
        let id = preset.id.clone();
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(1) {
                let _ = this.update(cx, |this, cx| {
                    this.state.terminal_presets.retain(|p| p.id != id);
                    this.save();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn terminal_preset_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(form) = self.terminal_preset_form.as_mut() else {
            return;
        };
        let key = &event.keystroke;
        match key.key.as_str() {
            "escape" => self.close_terminal_preset(window, cx),
            "enter" => self.save_terminal_preset(window, cx),
            "tab" => {
                let count = form.fields.len();
                form.selected = if key.modifiers.shift {
                    (form.selected + count - 1) % count
                } else {
                    (form.selected + 1) % count
                };
                cx.notify();
            }
            _ => {
                if !form.fields[form.selected]
                    .key(key, || cx.read_from_clipboard().and_then(|c| c.text()))
                {
                    return;
                }
                form.error = None;
                cx.notify();
            }
        }
        cx.stop_propagation();
    }

    pub(super) fn render_terminal_presets(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut rows = vec![block(
            outlined("add-terminal-preset", "+ Add preset").on_click(
                cx.listener(|this, _, window, cx| this.open_terminal_preset(None, window, cx)),
            ),
        )];
        rows.extend(
            self.state
                .terminal_presets
                .iter()
                .enumerate()
                .map(|(index, preset)| {
                    let edit = preset.clone();
                    let remove = preset.clone();
                    let command = if preset.command.is_empty() {
                        "Interactive shell".to_string()
                    } else {
                        preset.command.clone()
                    };
                    block(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(terminal_icon(18.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .truncate()
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(preset.name.clone()),
                                    )
                                    .when(!preset.description.is_empty(), |row| {
                                        row.child(
                                            div()
                                                .truncate()
                                                .text_xs()
                                                .text_color(theme::fg_dim())
                                                .child(preset.description.clone()),
                                        )
                                    })
                                    .child(
                                        div()
                                            .truncate()
                                            .text_xs()
                                            .text_color(theme::fg_muted())
                                            .font_family(theme::mono())
                                            .child(command),
                                    ),
                            )
                            .child(outlined(("edit-terminal-preset", index), "Edit").on_click(
                                cx.listener(move |this, _, window, cx| {
                                    this.open_terminal_preset(Some(&edit), window, cx)
                                }),
                            ))
                            .child(
                                outlined(("remove-terminal-preset", index), "Remove").on_click(
                                    cx.listener(move |this, _, window, cx| {
                                        this.remove_terminal_preset(&remove, window, cx)
                                    }),
                                ),
                            ),
                    )
                }),
        );
        group("Saved presets", None, rows)
    }

    pub(super) fn render_terminal_preset_form(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let form = self.terminal_preset_form.as_ref()?;
        let focused = form.focus.is_focused(window);
        let hint = if cfg!(windows) {
            "Commands run in Command Prompt. Use wsl.exe to run a WSL command."
        } else {
            "Commands run in your login shell."
        };
        let fields = FIELDS.iter().zip(&form.fields).enumerate().map(
            |(index, ((label, placeholder), input))| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_xs().text_color(theme::fg_dim()).child(*label))
                    .child(
                        div()
                            .id(("terminal-preset-field", index))
                            .cursor_text()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(form) = this.terminal_preset_form.as_mut() {
                                    form.selected = index;
                                    window.focus(&form.focus);
                                }
                                cx.notify();
                            }))
                            .child(
                                input.render_field(placeholder, focused && form.selected == index),
                            ),
                    )
            },
        );
        let panel = div()
            .id("terminal-preset-form")
            .track_focus(&form.focus)
            .on_key_down(cx.listener(Self::terminal_preset_key))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .w(px(480.0))
            .max_w_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded_lg()
            .shadow_lg()
            .border_1()
            .border_color(theme::edge())
            .bg(theme::panel())
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(if form.id.is_some() {
                        "Edit terminal preset"
                    } else {
                        "Add terminal preset"
                    }),
            )
            .children(fields)
            .child(div().text_xs().text_color(theme::fg_muted()).child(format!(
                "{hint} Leave Command empty for an interactive shell."
            )))
            .children(
                form.error
                    .map(|error| div().text_xs().text_color(theme::danger()).child(error)),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(outlined("cancel-terminal-preset", "Cancel").on_click(
                        cx.listener(|this, _, window, cx| this.close_terminal_preset(window, cx)),
                    ))
                    .child(button("save-terminal-preset", "Save").on_click(
                        cx.listener(|this, _, window, cx| this.save_terminal_preset(window, cx)),
                    )),
            );
        Some(
            div()
                .id("terminal-preset-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .p_3()
                .bg(theme::backdrop())
                .occlude()
                .child(panel)
                .into_any_element(),
        )
    }
}
