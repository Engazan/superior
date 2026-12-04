//! Welcome tour window: a step list on the left, the step on the right,
//! Back / Next below. "Skip tour" closes it at any step.

use super::onboarding::{Step, MAX_ACCOUNTS};
use super::sidebar::tilde;
use super::widgets::outlined;
use super::Superior;
use crate::icons::{icon, provider_icon};
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, Div, ElementId, FontWeight, MouseButton, SharedString, Stateful};

pub(super) const MAC: bool = cfg!(target_os = "macos");

pub(super) fn primary(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .px_4()
        .py_1p5()
        .rounded_md()
        .bg(theme::accent())
        .text_color(gpui::white())
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|s| s.opacity(0.9))
        .child(label.into())
}

pub(super) fn kbd(keys: &str) -> Div {
    div()
        .flex_none()
        .px_1p5()
        .rounded_sm()
        .border_1()
        .border_color(theme::edge())
        .bg(theme::bar())
        .font_family(theme::mono())
        .text_xs()
        .text_color(theme::fg_dim())
        .child(keys.to_string())
}

pub(super) fn paragraph(text: &str) -> Div {
    div().text_sm().text_color(theme::fg_dim()).child(text.to_string())
}

fn feature(icon_el: impl IntoElement, title: &str, text: &str) -> Div {
    div()
        .flex()
        .gap_3()
        .w(px(268.0))
        .p_3()
        .rounded_lg()
        .border_1()
        .border_color(theme::edge())
        .bg(theme::bar())
        .child(div().flex_none().flex().items_center().justify_center().size(px(32.0)).rounded_md().bg(theme::accent_bg()).child(icon_el))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .min_w_0()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(title.to_string()))
                .child(div().text_xs().text_color(theme::fg_muted()).child(text.to_string())),
        )
}

impl Superior {
    pub(super) fn render_onboarding(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tour = self.onboarding.as_ref()?;
        let step = tour.step;
        let (title, subtitle, body) = match step {
            Step::Welcome => ("Welcome to Superior", "Run AI coding agents side by side, one terminal per task.", self.tour_welcome()),
            Step::Accounts => ("How many AI accounts do you use?", "Superior keeps each account in its own folder.", self.tour_accounts(cx)),
            Step::Tabs => ("Tabs inside each worktree", "Keep agents, servers and reviews apart in one worktree.", self.tour_tabs(cx)),
            Step::Preferences => ("A few preferences", "You can change all of them later in Settings.", self.tour_preferences(cx)),
            Step::Done => ("You are all set", "Here is what the tour set up.", self.tour_done(cx)),
        };
        let tour = self.onboarding.as_ref()?;
        let new_accounts: usize = tour.accounts.iter().map(|d| d.new.len()).sum();
        let next_label: SharedString = match step {
            Step::Welcome => "Get started".into(),
            Step::Accounts if new_accounts > 0 => {
                format!("Create {new_accounts} folder{} and continue", if new_accounts == 1 { "" } else { "s" }).into()
            }
            Step::Done => "Finish".into(),
            _ => "Continue".into(),
        };

        let steps = Step::ALL.into_iter().map(|s| {
            let (done, active) = (s.index() < step.index(), s == step);
            let marker = div()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .size(px(22.0))
                .rounded_full()
                .text_xs()
                .border_1()
                .when(active, |el| el.bg(theme::accent()).border_color(theme::accent()).text_color(gpui::white()))
                .when(done, |el| el.bg(theme::accent_bg()).border_color(theme::accent()))
                .when(!active && !done, |el| el.border_color(theme::edge()).text_color(theme::fg_muted()))
                .child(if done { icon("check", 12.0, theme::accent()).into_any_element() } else { format!("{}", s.index() + 1).into_any_element() });
            div()
                .flex()
                .items_center()
                .gap_2p5()
                .px_2()
                .py_1p5()
                .rounded_md()
                .when(active, |el| el.bg(theme::hover()))
                .child(marker)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(div().text_color(if active { theme::fg() } else { theme::fg_dim() }).font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }).child(s.title()))
                        .child(div().truncate().text_xs().text_color(theme::fg_muted()).child(s.note())),
                )
        });
        let rail = div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(230.0))
            .p_4()
            .gap_1()
            .bg(theme::bar())
            .border_r_1()
            .border_color(theme::edge())
            .child(
                div()
                    .px_2()
                    .pb_4()
                    .child(div().text_lg().font_weight(FontWeight::BOLD).child("Superior"))
                    .child(div().text_xs().text_color(theme::fg_muted()).child("Welcome tour")),
            )
            .children(steps)
            .child(div().flex_1())
            .when(step != Step::Done, |el| {
                el.child(
                    div()
                        .id("tour-skip")
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .text_xs()
                        .text_color(theme::fg_muted())
                        .cursor_pointer()
                        .hover(|s| s.text_color(theme::fg()).bg(theme::hover()))
                        .on_click(cx.listener(|this, _, window, cx| this.finish_onboarding(window, cx)))
                        .child("Skip tour  →"),
                )
            });

        let dots = Step::ALL.into_iter().map(|s| {
            div().h(px(6.0)).w(px(if s == step { 18.0 } else { 6.0 })).rounded_full().bg(if s.index() <= step.index() { theme::accent() } else { theme::edge() })
        });
        let footer = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .px_8()
            .py_4()
            .border_t_1()
            .border_color(theme::edge())
            .child(div().flex().items_center().gap_1p5().children(dots))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .when(step != Step::Welcome, |el| {
                        el.child(outlined("tour-back", "Back").on_click(cx.listener(|this, _, window, cx| this.onboarding_back(window, cx))))
                    })
                    .child(primary("tour-next", next_label).on_click(cx.listener(|this, _, window, cx| this.onboarding_next(window, cx)))),
            );

        let main = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .flex_none()
                    .px_8()
                    .pt_7()
                    .pb_2()
                    .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(theme::accent()).child(format!("STEP {} OF {}", step.index() + 1, Step::ALL.len())))
                    .child(div().pt_1().text_2xl().font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(div().text_color(theme::fg_muted()).child(subtitle)),
            )
            .child(div().id("tour-body").flex_1().min_h_0().overflow_y_scroll().px_8().py_4().child(body))
            .child(footer);

        let focus = tour.focus.clone();
        let card = div()
            .id("tour")
            .flex()
            .w(px(860.0))
            .h(px(580.0))
            .max_w_full()
            .max_h_full()
            .rounded_xl()
            .overflow_hidden()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::edge())
            .shadow_2xl()
            .text_sm()
            .track_focus(&focus)
            .on_key_down(cx.listener(Self::onboarding_key))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(rail)
            .child(main);
        Some(
            div()
                .id("tour-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .p_6()
                .bg(theme::backdrop())
                .child(card)
                .into_any_element(),
        )
    }

    fn tour_welcome(&self) -> AnyElement {
        let accent = theme::accent();
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(paragraph("A short tour of the main features. It takes about a minute, and you can skip it at any step."))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_3()
                    .child(feature(icon("branch", 16.0, accent), "Workspaces and worktrees", "Open a project folder. Each git worktree gets its own terminals, so parallel tasks never collide."))
                    .child(feature(icon("claude", 16.0, accent), "Many AI accounts", "Run Claude Code, Codex and Gemini CLI with separate accounts. The footer shows the usage left on each."))
                    .child(feature(icon("terminal", 16.0, accent), "Tabs and split panes", "Group terminals into tabs per worktree. Drag panes to split them, drag tabs to sort them."))
                    .child(feature(icon("merge-open", 16.0, accent), "Git and reviews", "Commit, diff and history in the Git view. Issues and merge requests in the Dashboard.")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_xs()
                    .text_color(theme::fg_muted())
                    .child(icon("chat", 14.0, theme::fg_muted()))
                    .child("Away from the desk? Pair a phone in Settings → Mobile to follow and answer your agents."),
            )
            .into_any_element()
    }

    fn tour_accounts(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(tour) = self.onboarding.as_ref() else { return div().into_any_element() };
        let cards = tour.accounts.iter().enumerate().map(|(slot, draft)| {
            let provider = draft.provider;
            let existing = self.account_names(provider);
            let count = 1 + existing.len() + draft.new.len();
            let min = 1 + existing.len();
            let step_btn = |id: &'static str, label: &'static str, to: usize, enabled: bool, cx: &mut Context<Self>| {
                div()
                    .id((id, slot))
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(26.0))
                    .rounded_md()
                    .border_1()
                    .border_color(theme::edge())
                    .text_color(if enabled { theme::fg() } else { theme::fg_muted() })
                    .when(enabled, |el| {
                        el.cursor_pointer()
                            .hover(|s| s.bg(theme::hover()))
                            .on_click(cx.listener(move |this, _, window, cx| this.set_account_count(slot, to, window, cx)))
                    })
                    .child(label)
            };
            let stepper = div()
                .flex()
                .items_center()
                .gap_2()
                .child(step_btn("tour-less", "−", count.saturating_sub(1), count > min, cx))
                .child(div().w(px(22.0)).flex().justify_center().text_lg().font_weight(FontWeight::SEMIBOLD).child(format!("{count}")))
                .child(step_btn("tour-more", "+", count + 1, count < MAX_ACCOUNTS.max(min), cx));

            let row = |path: SharedString, tag: &'static str, tag_color: gpui::Hsla| {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(30.0))
                    .px_2()
                    .rounded_md()
                    .bg(theme::bar())
                    .child(div().font_family(theme::mono()).text_xs().text_color(theme::fg_dim()).child(path))
                    .child(div().text_xs().text_color(tag_color).child(tag))
            };
            let mut rows: Vec<AnyElement> = vec![row(tilde(&provider.default_dir()).into(), "Default", theme::fg_muted()).into_any_element()];
            rows.extend(existing.iter().map(|name| {
                row(format!("~/{}{name}", provider.dir_prefix()).into(), "Ready", theme::status()).into_any_element()
            }));
            rows.extend(draft.new.iter().enumerate().map(|(row_ix, field)| {
                let editing = tour.editing == Some((slot, row_ix));
                div()
                    .id(("tour-account", slot * 16 + row_ix))
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(30.0))
                    .px_2()
                    .rounded_md()
                    .border_1()
                    .border_color(if editing { theme::accent() } else { theme::edge() })
                    .cursor_text()
                    .on_click(cx.listener(move |this, _, window, cx| this.edit_account_name(slot, row_ix, window, cx)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .font_family(theme::mono())
                            .text_xs()
                            .child(div().text_color(theme::fg_muted()).child(format!("~/{}", provider.dir_prefix())))
                            .child(field.render_lines("name", editing)),
                    )
                    .child(div().text_xs().text_color(theme::accent()).child(if editing { "Enter to confirm" } else { "New · click to rename" }))
                    .into_any_element()
            }));
            div()
                .flex()
                .flex_col()
                .gap_2()
                .p_4()
                .rounded_lg()
                .border_1()
                .border_color(theme::edge())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(provider_icon(provider, 22.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("{} accounts", provider.label())))
                                .child(div().text_xs().text_color(theme::fg_muted()).child(format!("{} is set to the folder of each account.", provider.env_var()))),
                        )
                        .child(stepper),
                )
                .children(rows)
        });
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(paragraph("Each account keeps its own sign-in, history and usage limits. Pick how many you have, and Superior creates one folder for each extra account."))
            .children(cards)
            .children(tour.error.clone().map(|e| div().text_xs().text_color(theme::danger()).child(e)))
            .child(div().text_xs().text_color(theme::fg_muted()).child(
                "The first start of a new account asks you to sign in. Add or remove accounts later in Settings → Agents.",
            ))
            .into_any_element()
    }
}
