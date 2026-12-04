//! Settings → Agents: launch options and agent folders (accounts).

use super::settings::row;
use super::sidebar::tilde;
use super::widgets::{button, outlined, section_title, toggle};
use super::Superior;
use crate::agents::Provider;
use crate::icons::provider_icon;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context};

impl Superior {
    pub(super) fn render_agent_settings(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let s = self.state.settings.clone();
        let agents = div()
            .flex()
            .flex_col()
            .child(section_title("Agents"))
            .child(row(
                "Skip permission prompts",
                "Adds --dangerously-skip-permissions (Claude) or --dangerously-bypass-approvals-and-sandbox (Codex).",
                toggle("skip-permissions", s.skip_permissions).on_click(cx.listener(|this, _, _, cx| {
                    this.state.settings.skip_permissions ^= true;
                    this.apply_settings(cx);
                })),
            ));

        let profiles = self.state.profiles.iter().enumerate().map(|(ix, p)| {
            let usage_id = p.id.clone();
            let remove_id = p.id.clone();
            let env = if p.builtin { "default folder".to_string() } else { format!("{}={}", p.provider.env_var(), tilde(&p.dir)) };
            div()
                .flex()
                .items_center()
                .gap_3()
                .py_2()
                .border_b_1()
                .border_color(theme::edge())
                .child(provider_icon(p.provider, 18.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(p.label())
                        .child(div().truncate().text_xs().text_color(theme::fg_muted()).child(format!("{}  ·  {env}", tilde(&p.dir)))),
                )
                .child(div().text_xs().text_color(theme::fg_muted()).child("Footer"))
                .child(toggle(("profile-usage", ix), p.show_usage).on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(profile) = this.state.profiles.iter_mut().find(|x| x.id == usage_id) {
                        profile.show_usage ^= true;
                    }
                    this.save();
                    this.refresh_usage(crate::usage_cache::Refresh::Due, cx);
                    cx.notify();
                })))
                .child(if p.builtin {
                    div().w(px(60.0)).into_any_element()
                } else {
                    button(("profile-remove", ix), "Remove")
                        .w(px(60.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.remove_profile(&remove_id);
                            this.usage.remove(&remove_id);
                            this.save();
                            cx.notify();
                        }))
                        .into_any_element()
                })
        });

        let folders = div()
            .flex()
            .flex_col()
            .child(section_title("Agent folders"))
            .child(
                div()
                    .py_2()
                    .text_xs()
                    .text_color(theme::fg_muted())
                    .child("Each folder is a separate account and memory. Superior starts the CLI with CLAUDE_CONFIG_DIR or CODEX_HOME set to it."),
            )
            .children(profiles)
            .child(
                div()
                    .flex()
                    .gap_2()
                    .pt_3()
                    .child(outlined("add-claude", "+ Claude folder…").on_click(cx.listener(|this, _, _, cx| this.add_profile_dialog(Provider::Claude, cx))))
                    .child(outlined("add-codex", "+ Codex folder…").on_click(cx.listener(|this, _, _, cx| this.add_profile_dialog(Provider::Codex, cx))))
                    .child(outlined("discover", "Find ~/.claude-* and ~/.codex-*").on_click(cx.listener(|this, _, _, cx| {
                        let added = this.state.discover_profiles();
                        this.notice = (added == 0).then(|| "No new agent folders found in your home folder.".to_string());
                        this.save();
                        this.refresh_usage(crate::usage_cache::Refresh::Due, cx);
                        cx.notify();
                    }))),
            );

        vec![agents.into_any_element(), folders.into_any_element()]
    }
}
