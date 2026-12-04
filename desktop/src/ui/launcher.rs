//! Centered picker: choose what the new terminal runs (shell or an agent
//! account). Type to filter; ↑/↓ move, Enter starts, 1–9 start directly
//! (while the filter is empty), Esc closes. Agent rows show the usage left.

use super::footer::remaining;
use super::sidebar::tilde;
use super::text_field::TextField;
use super::widgets::badge;
use super::Superior;
use crate::agents::{Launch, Provider};
use crate::icons::{provider_icon, terminal_icon};
use crate::theme;
use crate::usage::UsageStatus;
use gpui::{div, prelude::*, px, AnyElement, Context, Div, FocusHandle, FontWeight, KeyDownEvent, MouseButton, Window};

pub struct Launcher {
    pub selected: usize,
    pub focus: FocusHandle,
    pub query: TextField,
}

pub(super) struct Choice {
    pub title: String,
    pub detail: String,
    pub provider: Option<Provider>,
    pub profile: Option<String>,
    pub launch: Launch,
}

fn section(choice: &Choice) -> &'static str {
    match &choice.launch {
        Launch::Shell => "Shell",
        Launch::Preset(_) => "Terminal presets",
        Launch::Agent(profile) => match profile.provider {
            Provider::Claude => "Claude Code",
            Provider::Codex => "Codex",
        },
    }
}

impl Superior {
    /// Every launch choice: the shell first, then agent accounts by provider.
    pub(super) fn choices(&self) -> Vec<Choice> {
        let mut out = vec![Choice {
            title: "Terminal".into(),
            detail: crate::agents::default_shell(&self.state.settings),
            provider: None,
            profile: None,
            launch: Launch::Shell,
        }];
        for provider in Provider::ALL {
            out.extend(self.state.profiles.iter().filter(|p| p.provider == provider).map(|p| Choice {
                title: p.label(),
                detail: tilde(&p.dir),
                provider: Some(p.provider),
                profile: Some(p.id.clone()),
                launch: Launch::Agent(p.clone()),
            }));
        }
        out.extend(self.state.terminal_presets.iter().map(|preset| {
            let detail = if !preset.description.is_empty() {
                preset.description.clone()
            } else if preset.command.is_empty() {
                "Interactive shell".into()
            } else {
                preset.command.clone()
            };
            Choice {
                title: preset.name.clone(),
                detail,
                provider: None,
                profile: None,
                launch: Launch::Preset(preset.clone()),
            }
        }));
        out
    }

    fn filtered_choices(&self) -> Vec<Choice> {
        let q = self.launcher.as_ref().map(|l| l.query.text.trim().to_lowercase()).unwrap_or_default();
        self.choices()
            .into_iter()
            .filter(|c| {
                q.is_empty()
                    || format!("{} {} {}", c.title, c.detail, section(c)).to_lowercase().contains(&q)
                    || matches!(&c.launch, Launch::Preset(p) if p.command.to_lowercase().contains(&q))
            })
            .collect()
    }

    /// "5h 80% · 7d 42%" badges: what is left of the account's limits.
    pub(super) fn usage_badges(&self, profile: &str) -> Option<Div> {
        let reading = self.usage.get(profile)?;
        if reading.status != UsageStatus::Ready {
            return Some(div().text_xs().text_color(theme::fg_muted()).child(reading.status.label()));
        }
        let stale = self.usage_meta.get(profile).is_some_and(|m| m.error.is_some());
        let windows = reading.windows.iter().filter(|w| w.label == "5h" || w.label == "7d").map(|w| {
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(div().text_color(theme::fg_muted()).child(w.label.clone()))
                .child(badge(format!("{:.0}%", remaining(w.used_percent)), theme::usage_color(w.used_percent)))
        });
        Some(div().flex().flex_none().items_center().gap_2().text_xs().when(stale, |el| el.opacity(0.6)).children(windows))
    }

    pub fn open_launcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.active_target().is_none() {
            self.add_workspace_dialog(window, cx);
            return;
        }
        let focus = cx.focus_handle();
        window.focus(&focus);
        self.launcher = Some(Launcher { selected: 0, focus, query: TextField::default() });
        cx.notify();
    }

    pub fn close_launcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.launcher = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    fn pick(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(choice) = self.filtered_choices().into_iter().nth(index) else { return };
        self.launcher = None;
        self.launch(choice.launch, window, cx);
    }

    fn launcher_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.filtered_choices().len();
        let Some(launcher) = self.launcher.as_mut() else { return };
        let k = &event.keystroke;
        let shortcut = launcher.query.text.is_empty() && k.key.len() == 1 && k.key.chars().all(|c| ('1'..='9').contains(&c));
        match k.key.as_str() {
            "escape" if !launcher.query.text.is_empty() => {
                launcher.query.text.clear();
                launcher.selected = 0;
            }
            "escape" => return self.close_launcher(window, cx),
            "up" if count > 0 => launcher.selected = (launcher.selected + count - 1) % count,
            "down" | "tab" if count > 0 => launcher.selected = (launcher.selected + 1) % count,
            "enter" => {
                let ix = launcher.selected;
                return self.pick(ix, window, cx);
            }
            digit if shortcut => {
                let ix = digit.parse::<usize>().unwrap_or(1) - 1;
                if ix < count {
                    return self.pick(ix, window, cx);
                }
            }
            _ => {
                if !launcher.query.key(k, || cx.read_from_clipboard().and_then(|c| c.text())) {
                    return;
                }
                launcher.selected = 0;
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn render_launcher(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let launcher = self.launcher.as_ref()?;
        let filtering = !launcher.query.text.trim().is_empty();
        let choices = self.filtered_choices();
        let selected = launcher.selected.min(choices.len().saturating_sub(1));
        let workspace = self
            .state
            .active_target()
            .and_then(|t| {
                let ws = self.state.workspace(&t.workspace)?;
                let place = match &t.worktree {
                    None => "default".to_string(),
                    Some(id) => ws.worktrees.iter().find(|w| &w.id == id)?.branch.clone(),
                };
                Some(format!("{} / {place}", ws.name))
            })
            .unwrap_or_default();
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut last_section = "";
        for (ix, choice) in choices.iter().enumerate() {
            let name = section(choice);
            if !filtering && name != last_section {
                last_section = name;
                rows.push(
                    div()
                        .px_3()
                        .pt_2()
                        .pb_1()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::fg_muted())
                        .child(name)
                        .into_any_element(),
                );
            }
            let is_selected = ix == selected;
            let usage = choice.profile.as_deref().and_then(|p| self.usage_badges(p));
            rows.push(
                div()
                    .id(("launch-choice", ix))
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .px_3()
                    .py_1p5()
                    .rounded_md()
                    .cursor_pointer()
                    .when(is_selected, |el| el.bg(theme::accent_bg()))
                    .when(!is_selected, |el| el.hover(|s| s.bg(theme::hover())))
                    .on_click(cx.listener(move |this, _, window, cx| this.pick(ix, window, cx)))
                    .child(match choice.provider {
                        Some(provider) => provider_icon(provider, 16.0),
                        None => terminal_icon(16.0),
                    })
                    .child(div().flex_none().font_weight(FontWeight::MEDIUM).child(choice.title.clone()))
                    .child(div().flex_1().min_w_0().truncate().text_xs().text_color(theme::fg_muted()).child(choice.detail.clone()))
                    .children(usage)
                    .child(
                        div()
                            .flex_none()
                            .w(px(16.0))
                            .flex()
                            .justify_end()
                            .text_xs()
                            .text_color(theme::fg_muted())
                            .child(if ix < 9 && !filtering { format!("{}", ix + 1) } else { String::new() }),
                    )
                    .into_any_element(),
            );
        }
        if choices.is_empty() {
            rows.push(div().p_4().text_color(theme::fg_muted()).child("Nothing matches.").into_any_element());
        }
        let panel = div()
            .id("launcher")
            .w(px(560.0))
            .max_h(px(580.0))
            .flex()
            .flex_col()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::edge())
            .rounded_xl()
            .shadow_lg()
            .overflow_hidden()
            .track_focus(&launcher.focus)
            .on_key_down(cx.listener(Self::launcher_key))
            // Clicks inside the panel must not reach the backdrop.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .px_4()
                    .pt_3()
                    .pb_3()
                    .border_b_1()
                    .border_color(theme::edge())
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .justify_between()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child("New terminal"))
                            .child(div().text_xs().text_color(theme::fg_muted()).child(format!("in {workspace}"))),
                    )
                    .child(launcher.query.render_field("Search shells, agent accounts, and presets", true)),
            )
            .child(div().id("launch-list").flex().flex_col().flex_1().min_h_0().p_1().overflow_y_scroll().children(rows))
            .child(
                div()
                    .flex()
                    .gap_3()
                    .px_4()
                    .py_2()
                    .border_t_1()
                    .border_color(theme::edge())
                    .bg(theme::bar())
                    .text_xs()
                    .text_color(theme::fg_muted())
                    .child("↑↓ move")
                    .child("Enter start")
                    .child("1–9 quick start")
                    .child("Esc close"),
            );
        Some(
            div()
                .id("launcher-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::backdrop())
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.close_launcher(window, cx)))
                .child(panel)
                .into_any_element(),
        )
    }
}
