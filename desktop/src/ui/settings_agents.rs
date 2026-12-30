//! Settings → Agents: launch options and the accounts of each agent CLI.
//! One card per provider; "Add account" creates `~/.<cli>-<name>` in place.

use super::onboarding::{check_names, suggest_name};
use super::onboarding_view::primary;
use super::settings_kit::{card, group, group_title, setting, wrap_row};
use super::sidebar::tilde;
use super::text_field::TextField;
use super::widgets::{outlined, toggle, Tooltip};
use super::Superior;
use crate::agents::Provider;
use crate::icons::provider_icon;
use crate::state::AgentProfile;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, FocusHandle, FontWeight, KeyDownEvent, MouseButton, Window};

/// The account name typed in a provider card.
pub struct AccountForm {
    pub provider: Provider,
    pub name: TextField,
    pub focus: FocusHandle,
    pub error: Option<String>,
}

impl Superior {
    fn open_account_form(&mut self, provider: Provider, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let name = TextField { text: suggest_name(&self.account_names(provider)), ..TextField::with_space('-') };
        self.account_form = Some(AccountForm { provider, name, focus, error: None });
        cx.notify();
    }

    fn close_account_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.account_form = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    fn submit_account_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.account_form.as_ref() else { return };
        let (provider, name) = (form.provider, form.name.text.trim().trim_matches('-').to_string());
        let result = check_names(provider, std::slice::from_ref(&name), &self.account_names(provider))
            .and_then(|()| self.create_account_folder(provider, &name));
        match result {
            Ok(_) => {
                self.save();
                self.refresh_usage(crate::usage_cache::Refresh::Due, cx);
                self.close_account_form(window, cx);
            }
            Err(error) => {
                if let Some(form) = self.account_form.as_mut() {
                    form.error = Some(error);
                }
                cx.notify();
            }
        }
    }

    fn account_form_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        match k.key.as_str() {
            "escape" => return self.close_account_form(window, cx),
            "enter" => return self.submit_account_form(window, cx),
            _ => {
                let Some(form) = self.account_form.as_mut() else { return };
                if !form.name.key(k, cx) {
                    return;
                }
                form.name.text = form.name.text.to_lowercase();
                form.error = None;
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn remove_account(&mut self, id: &str, cx: &mut Context<Self>) {
        self.state.remove_profile(id);
        self.usage.remove(id);
        self.save();
        cx.notify();
    }

    /// Install `superior` in ~/.local/bin, for terminals outside Superior.
    fn render_cli_setting(&self, cx: &mut Context<Self>) -> AnyElement {
        let installed = crate::control::install::installed();
        let hint = match &self.cli_note {
            Some(Ok(note)) | Some(Err(note)) => note.as_str(),
            None if installed => "superior is in ~/.local/bin. Superior panes have it on PATH without this link.",
            None => "Adds superior to ~/.local/bin, so any terminal can run it. Superior panes have it on PATH without this link.",
        };
        setting(
            "Command line",
            hint,
            outlined("install-cli", if installed { "Reinstall" } else { "Install" }).on_click(cx.listener(|this, _, _, cx| {
                #[cfg(unix)]
                {
                    this.cli_note = Some(match crate::control::install::install() {
                        Ok(link) => Ok(format!("Installed {}. If your shell cannot find superior, add ~/.local/bin to PATH.", link.display())),
                        Err(error) => Err(format!("Cannot install the command: {error}")),
                    });
                }
                cx.notify();
            })),
        )
    }

    pub(super) fn render_agent_settings(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let s = self.state.settings.clone();
        let launch = group(
            "Launch",
            None,
            vec![
                setting(
                    "Skip permission prompts",
                    "Agents run commands and edit files without asking. Adds --dangerously-skip-permissions (Claude), --dangerously-bypass-approvals-and-sandbox (Codex) or --approval-mode=yolo (Gemini).",
                    toggle("skip-permissions", s.skip_permissions).on_click(cx.listener(|this, _, _, cx| {
                        this.state.settings.skip_permissions ^= true;
                        this.apply_settings(cx);
                    })),
                ),
                setting(
                    "Agents can control other panes",
                    "An agent can list the panes, read their output, prompt other agents and start new ones with superior agent. See Superior Skills below. Applies to new panes.",
                    toggle("agent-control", s.agent_control).on_click(cx.listener(|this, _, _, cx| {
                        this.state.settings.agent_control ^= true;
                        this.apply_settings(cx);
                    })),
                ),
            ]
            .into_iter()
            .chain(cfg!(unix).then(|| self.render_cli_setting(cx)))
            .collect(),
        );

        let header = wrap_row(
            group_title(
                "Accounts",
                Some("Each account has its own folder: its own sign-in, history and settings. Superior points the CLI to it when it starts."),
            ),
            outlined("discover", "Find existing folders")
                .flex_none()
                .tooltip(Tooltip::text("Adds ~/.claude-*, ~/.codex-* and ~/.gemini-* folders from your home folder."))
                .on_click(cx.listener(|this, _, _, cx| {
                    let added = this.state.discover_profiles();
                    this.notice = (added == 0).then(|| "No new agent folders found in your home folder.".to_string());
                    this.save();
                    this.refresh_usage(crate::usage_cache::Refresh::Due, cx);
                    cx.notify();
                })),
        )
        .items_end();
        let cards: Vec<AnyElement> = Provider::ALL.into_iter().map(|p| self.provider_card(p, cx)).collect();
        let accounts = div().flex().flex_col().gap_3().child(header).children(cards).into_any_element();

        let alerts = group(
            "Alerts",
            Some("When an agent waits for you or finishes while you look at another pane."),
            vec![
                setting(
                    "Play a sound",
                    "A short system sound: one when an agent waits, another when it is done.",
                    toggle("alert-sound", s.alert_sound).on_click(cx.listener(|this, _, _, cx| {
                        this.state.settings.alert_sound ^= true;
                        this.apply_settings(cx);
                    })),
                ),
                setting(
                    "Show a notification",
                    "A system notification with the agent's name. A click opens its pane.",
                    toggle("alert-notification", s.alert_notification).on_click(cx.listener(|this, _, _, cx| {
                        this.state.settings.alert_notification ^= true;
                        this.apply_settings(cx);
                    })),
                ),
                setting(
                    "Count waiting agents on the Dock icon",
                    "macOS: a badge with the number of agents that wait for your answer.",
                    toggle("dock-badge", s.dock_badge).on_click(cx.listener(|this, _, _, cx| {
                        this.state.settings.dock_badge ^= true;
                        this.apply_settings(cx);
                    })),
                ),
            ],
        );
        let fallback = self.render_fallback_settings(cx);
        vec![launch, alerts, fallback, accounts, self.render_superior_skills(cx)]
    }

    fn provider_card(&mut self, provider: Provider, cx: &mut Context<Self>) -> AnyElement {
        let profiles: Vec<AgentProfile> = self.state.profiles.iter().filter(|p| p.provider == provider).cloned().collect();
        let count = profiles.len();
        let header = div()
            .flex()
            .items_center()
            .gap_3()
            .px_4()
            .py_3()
            .bg(theme::bar())
            .child(div().flex_none().flex().items_center().justify_center().size(px(32.0)).rounded_md().bg(theme::panel()).border_1().border_color(theme::edge()).child(provider_icon(provider, 18.0)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(provider.product()))
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(theme::fg_muted())
                            .child(format!("{} is set to the account folder", provider.env_var())),
                    ),
            )
            .child(div().flex_none().text_xs().text_color(theme::fg_muted()).child(format!("{count} account{}", if count == 1 { "" } else { "s" })));

        let mut rows = vec![header.into_any_element()];
        rows.extend(profiles.iter().map(|p| self.account_row(p, cx)));
        rows.push(self.account_footer(provider, cx));
        card(rows).into_any_element()
    }

    fn account_row(&self, p: &AgentProfile, cx: &mut Context<Self>) -> AnyElement {
        let (usage_id, remove_id) = (p.id.clone(), p.id.clone());
        let group_name: gpui::SharedString = format!("account-{}", p.id).into();
        let name = if p.builtin { "Default".to_string() } else { p.name.clone() };
        let usage = p.provider.has_usage().then(|| self.usage_badges(&p.id)).flatten();
        let footer_switch = p.provider.has_usage().then(|| {
            div()
                .id(gpui::ElementId::Name(format!("account-footer-{}", p.id).into()))
                .flex()
                .flex_none()
                .items_center()
                .gap_2()
                .tooltip(Tooltip::text("Show the usage left of this account in the footer."))
                .child(div().text_xs().text_color(theme::fg_muted()).child("Footer"))
                .child(toggle(gpui::ElementId::Name(format!("profile-usage-{}", p.id).into()), p.show_usage).on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(profile) = this.state.profiles.iter_mut().find(|x| x.id == usage_id) {
                        profile.show_usage ^= true;
                    }
                    this.save();
                    this.refresh_usage(crate::usage_cache::Refresh::Due, cx);
                    cx.notify();
                })))
        });
        let remove = (!p.builtin).then(|| {
            div()
                .id(gpui::ElementId::Name(format!("profile-remove-{}", p.id).into()))
                .flex_none()
                .px_2()
                .py_0p5()
                .rounded_md()
                .text_xs()
                .text_color(theme::fg_muted())
                .cursor_pointer()
                .invisible()
                .group_hover(group_name.clone(), |s| s.visible())
                .hover(|s| s.bg(theme::danger_bg()).text_color(theme::danger()))
                .tooltip(Tooltip::text("Remove from Superior. The folder and its sign-in stay on disk."))
                .on_click(cx.listener(move |this, _, _, cx| this.remove_account(&remove_id, cx)))
                .child("Remove")
        });
        let main = div()
            .flex()
            .flex_col()
            .min_w_0()
            .child(div().font_weight(FontWeight::MEDIUM).child(name))
            .child(div().truncate().font_family(theme::mono()).text_xs().text_color(theme::fg_muted()).child(tilde(&p.dir)));
        let no_usage = (!p.provider.has_usage()).then(|| {
            div()
                .id(gpui::ElementId::Name(format!("no-usage-{}", p.id).into()))
                .flex_none()
                .text_xs()
                .text_color(theme::fg_muted())
                .tooltip(Tooltip::text("Gemini CLI has no public API for usage limits."))
                .child("No usage data")
        });
        let trailing = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_3()
            .children(usage.map(|u| u.flex_none()))
            .children(no_usage)
            .children(footer_switch)
            .child(div().w(px(64.0)).flex().flex_none().justify_end().children(remove));
        div()
            .id(gpui::ElementId::Name(format!("account-{}", p.id).into()))
            .group(group_name)
            .w_full()
            .px_4()
            .py_2p5()
            .hover(|s| s.bg(theme::hover()))
            .child(wrap_row(main, trailing))
            .into_any_element()
    }

    fn account_footer(&self, provider: Provider, cx: &mut Context<Self>) -> AnyElement {
        if let Some(form) = self.account_form.as_ref().filter(|f| f.provider == provider) {
            let field = div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .h(px(30.0))
                .px_2()
                .rounded_md()
                .border_1()
                .border_color(if form.error.is_some() { theme::danger() } else { theme::accent() })
                .bg(theme::bar())
                .font_family(theme::mono())
                .text_xs()
                .child(div().flex_none().text_color(theme::fg_muted()).child(format!("~/{}", provider.dir_prefix())))
                .child(form.name.render_lines("name", true));
            return div()
                .id("account-form")
                .flex()
                .flex_col()
                .gap_2()
                .px_4()
                .py_3()
                .track_focus(&form.focus)
                .on_key_down(cx.listener(Self::account_form_key))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                    if let Some(form) = this.account_form.as_ref() {
                        window.focus(&form.focus, cx);
                    }
                    cx.notify();
                }))
                .child(div().text_xs().font_weight(FontWeight::MEDIUM).child(format!("New {} account", provider.label())))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(field)
                        .child(primary("account-create", "Create").on_click(cx.listener(|this, _, window, cx| this.submit_account_form(window, cx))))
                        .child(outlined("account-cancel", "Cancel").on_click(cx.listener(|this, _, window, cx| this.close_account_form(window, cx)))),
                )
                .child(match &form.error {
                    Some(error) => div().text_xs().text_color(theme::danger()).child(error.clone()),
                    None => div().text_xs().text_color(theme::fg_muted()).child(
                        "Lowercase letters, digits and “-”. The first start of the account asks you to sign in.",
                    ),
                })
                .into_any_element();
        }
        div()
            .flex()
            .items_center()
            .justify_between()
            .px_2()
            .py_1p5()
            .child(
                div()
                    .id(gpui::ElementId::Name(format!("add-{}", provider.key()).into()))
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .text_sm()
                    .text_color(theme::accent())
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::hover()))
                    .on_click(cx.listener(move |this, _, window, cx| this.open_account_form(provider, window, cx)))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("+"))
                    .child(format!("Add {} account", provider.label())),
            )
            .child(
                div()
                    .id(gpui::ElementId::Name(format!("existing-{}", provider.key()).into()))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .text_xs()
                    .text_color(theme::fg_muted())
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::hover()).text_color(theme::fg()))
                    .tooltip(Tooltip::text("Pick a folder that already holds this CLI's sign-in."))
                    .on_click(cx.listener(move |this, _, _, cx| this.add_profile_dialog(provider, cx)))
                    .child("Use existing folder…"),
            )
            .into_any_element()
    }
}
