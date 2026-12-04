//! Centered picker: choose what the new terminal runs (shell or an agent profile).
//! Keys: ↑/↓ move, Enter starts, 1–9 start directly, Esc closes.

use super::sidebar::tilde;
use crate::icons::{provider_icon, terminal_icon};
use super::Superior;
use crate::agents::Launch;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, FocusHandle, KeyDownEvent, MouseButton, Window};

pub struct Launcher {
    pub selected: usize,
    pub focus: FocusHandle,
}

struct Choice {
    title: String,
    detail: String,
    provider: Option<crate::agents::Provider>,
    launch: Launch,
}

impl Superior {
    fn choices(&self) -> Vec<Choice> {
        let mut out = vec![Choice {
            title: "Terminal".into(),
            detail: crate::agents::default_shell(&self.state.settings),
            provider: None,
            launch: Launch::Shell,
        }];
        out.extend(self.state.profiles.iter().map(|p| Choice {
            title: p.label(),
            detail: if p.builtin { tilde(&p.dir) } else { format!("{}={}", p.provider.env_var(), tilde(&p.dir)) },
            provider: Some(p.provider),
            launch: Launch::Agent(p.clone()),
        }));
        out
    }

    pub fn open_launcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.active_target().is_none() {
            self.add_workspace_dialog(window, cx);
            return;
        }
        let focus = cx.focus_handle();
        window.focus(&focus);
        self.launcher = Some(Launcher { selected: 0, focus });
        cx.notify();
    }

    pub fn close_launcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.launcher = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    fn pick(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(choice) = self.choices().into_iter().nth(index) else { return };
        self.launcher = None;
        self.launch(choice.launch, window, cx);
    }

    fn launcher_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.choices().len();
        let Some(launcher) = self.launcher.as_mut() else { return };
        let key = event.keystroke.key.as_str();
        match key {
            "escape" => self.close_launcher(window, cx),
            "up" => launcher.selected = (launcher.selected + count - 1) % count,
            "down" | "tab" => launcher.selected = (launcher.selected + 1) % count,
            "enter" => {
                let ix = launcher.selected;
                self.pick(ix, window, cx);
            }
            digit if digit.len() == 1 && digit.chars().all(|c| ('1'..='9').contains(&c)) => {
                let ix = digit.parse::<usize>().unwrap_or(1) - 1;
                if ix < count {
                    self.pick(ix, window, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn render_launcher(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let launcher = self.launcher.as_ref()?;
        let selected = launcher.selected;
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
        let rows = self.choices().into_iter().enumerate().map(|(ix, choice)| {
            let is_selected = ix == selected;
            div()
                .id(("launch-choice", ix))
                .flex()
                .items_center()
                .gap_3()
                .px_3()
                .py_2()
                .rounded_md()
                .cursor_pointer()
                .when(is_selected, |el| el.bg(theme::hover()))
                .hover(|s| s.bg(theme::hover()))
                .on_click(cx.listener(move |this, _, window, cx| this.pick(ix, window, cx)))
                .child(match choice.provider {
                    Some(provider) => provider_icon(provider, 18.0),
                    None => terminal_icon(18.0),
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(choice.title)
                        .child(div().truncate().text_xs().text_color(theme::fg_muted()).child(choice.detail)),
                )
                .when(ix < 9, |el| {
                    el.child(div().text_xs().text_color(theme::fg_muted()).child(format!("{}", ix + 1)))
                })
        });
        let panel = div()
            .id("launcher")
            .w(px(440.0))
            .max_h(px(560.0))
            .flex()
            .flex_col()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::edge())
            .rounded_lg()
            .shadow_lg()
            .overflow_hidden()
            .track_focus(&launcher.focus)
            .on_key_down(cx.listener(Self::launcher_key))
            // Clicks inside the panel must not reach the backdrop.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .px_4()
                    .py_3()
                    .border_b_1()
                    .border_color(theme::edge())
                    .child(div().child("New terminal"))
                    .child(div().text_xs().text_color(theme::fg_muted()).child(format!("Runs in {workspace}"))),
            )
            .child(div().id("launch-list").flex().flex_col().flex_1().min_h_0().p_1().overflow_y_scroll().children(rows));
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
