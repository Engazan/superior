//! Settings → Integrations: GitHub, GitLab and Gitea connections. The token
//! is checked against the server, then kept in the keychain. SSH host
//! aliases let remotes such as `git@github-work:org/app.git` match too.

use super::text_field::TextField;
use super::settings_kit::{empty_state, group, group_with_action, icon_tile, wrap_row};
use super::widgets::{button, outlined, primary};
use super::Superior;
use crate::forge::{self, secrets, Forge, Integration};
use crate::icons::forge_logo;
use crate::state::new_id;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, FocusHandle, FontWeight, KeyDownEvent, MouseButton, Window};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FormField {
    Name,
    Url,
    Aliases,
    Token,
}

pub struct IntegrationForm {
    pub forge: Forge,
    pub name: TextField,
    pub url: TextField,
    pub aliases: TextField,
    pub token: TextField,
    /// The integration being changed; `None` adds a new one.
    pub editing: Option<String>,
    pub field: FormField,
    pub focus: FocusHandle,
    pub busy: bool,
    pub error: Option<String>,
}

fn token_hint(forge: Forge) -> &'static str {
    match forge {
        Forge::Github => "Personal access token with the repo and read:user scopes.",
        Forge::Gitlab => "Personal access token with the read_api and read_repository scopes.",
        Forge::Gitea => "Access token with read access to repositories, issues and the user.",
    }
}

/// The page where the user creates an access token with the right scopes.
fn token_url(forge: Forge, url: &str) -> String {
    let base = if url.starts_with("http") { url.trim_end_matches('/') } else { forge.default_url() };
    match forge {
        Forge::Github if base == "https://github.com" => {
            "https://github.com/settings/tokens/new?scopes=repo,read:user&description=Superior".into()
        }
        Forge::Github => format!("{base}/settings/tokens/new?scopes=repo,read:user&description=Superior"),
        Forge::Gitlab => format!("{base}/-/user_settings/personal_access_tokens?name=Superior&scopes=read_api,read_repository"),
        Forge::Gitea => format!("{base}/user/settings/applications"),
    }
}

fn url_placeholder(forge: Forge) -> &'static str {
    match forge {
        Forge::Github => "https://github.com (or a GitHub Enterprise URL)",
        Forge::Gitlab => "https://gitlab.com",
        Forge::Gitea => "https://gitea.example.com",
    }
}

impl Superior {
    /// Open the form for a new integration, or to change `existing`.
    fn open_integration_form(&mut self, existing: Option<&Integration>, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let text = |text: &str| TextField { text: text.to_string(), ..TextField::default() };
        self.integration_form = Some(IntegrationForm {
            forge: existing.map_or(Forge::Github, |i| i.forge),
            name: text(existing.map_or("", |i| i.name.as_str())),
            url: text(existing.map_or("", |i| i.base_url.as_str())),
            aliases: text(&existing.map(|i| i.ssh_aliases.join(", ")).unwrap_or_default()),
            token: TextField::secret(),
            editing: existing.map(|i| i.id.clone()),
            field: if existing.is_some() { FormField::Aliases } else { FormField::Token },
            focus,
            busy: false,
            error: None,
        });
        cx.notify();
    }

    /// Check the token, keep it in the keychain, then add the integration.
    fn save_integration(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.integration_form.as_mut().filter(|f| !f.busy) else { return };
        let forge = form.forge;
        let token = form.token.text.trim().to_string();
        let mut base_url = form.url.text.trim().trim_end_matches('/').to_string();
        if base_url.is_empty() {
            base_url = forge.default_url().to_string();
        }
        if !base_url.is_empty() && !(base_url.starts_with("https://") || base_url.starts_with("http://")) {
            form.error = Some("The URL must start with https:// or http://.".into());
            cx.notify();
            return;
        }
        if !token.is_empty() && !secrets::valid_token(&token) {
            form.error = Some("The token has characters that are not allowed.".into());
            cx.notify();
            return;
        }
        let ssh_aliases = match forge::parse_aliases(&form.aliases.text) {
            Ok(aliases) => aliases,
            Err(error) => {
                form.error = Some(error.into());
                cx.notify();
                return;
            }
        };
        let editing = form.editing.clone();
        let name = match form.name.text.trim() {
            "" => forge.label().to_string(),
            n => n.chars().take(60).collect(),
        };
        form.busy = true;
        form.error = None;
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            // An empty token keeps the one in the keychain when you change an integration.
            let token = match (&editing, token.is_empty()) {
                (Some(id), true) => secrets::load(id).unwrap_or_default(),
                _ => token,
            };
            let username = forge::test_connection(forge, &base_url, &token).map_err(|e| e.to_string())?;
            let id = editing.unwrap_or_else(new_id);
            secrets::store(&id, &token)?;
            let username = Some(username).filter(|u| !u.is_empty());
            Ok::<_, String>(Integration { id, forge, name, base_url, username, ssh_aliases })
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(integration) => {
                        match this.state.integrations.iter_mut().find(|i| i.id == integration.id) {
                            Some(existing) => *existing = integration,
                            None => this.state.integrations.push(integration),
                        }
                        this.save();
                        this.integration_form = None;
                        this.resolve_forge_projects(cx);
                    }
                    Err(err) => {
                        if let Some(form) = this.integration_form.as_mut() {
                            form.busy = false;
                            form.error = Some(err);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn remove_integration(&mut self, id: &str, cx: &mut Context<Self>) {
        secrets::delete(id);
        self.state.integrations.retain(|i| i.id != id);
        for ws in &mut self.state.workspaces {
            if ws.forge.as_ref().is_some_and(|b| b.integration == id) {
                ws.forge = None;
            }
        }
        self.save();
        self.resolve_forge_projects(cx);
        cx.notify();
    }

    fn integration_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        match k.key.as_str() {
            "escape" => {
                self.integration_form = None;
                cx.notify();
                return;
            }
            "enter" => return self.save_integration(cx),
            "tab" => {
                if let Some(form) = self.integration_form.as_mut() {
                    form.field = match (form.field, k.modifiers.shift) {
                        (FormField::Name, false) | (FormField::Aliases, true) => FormField::Url,
                        (FormField::Url, false) | (FormField::Token, true) => FormField::Aliases,
                        (FormField::Aliases, false) | (FormField::Name, true) => FormField::Token,
                        (FormField::Token, false) | (FormField::Url, true) => FormField::Name,
                    };
                }
                cx.stop_propagation();
                cx.notify();
                return;
            }
            _ => {}
        }
        let Some(form) = self.integration_form.as_mut().filter(|f| !f.busy) else { return };
        let field = match form.field {
            FormField::Name => &mut form.name,
            FormField::Url => &mut form.url,
            FormField::Aliases => &mut form.aliases,
            FormField::Token => &mut form.token,
        };
        if field.key(k, cx) {
            form.error = None;
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn render_integration_form(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.integration_form.as_ref()?;
        let selected = form.forge;
        let focused = form.focus.is_focused(window);
        let field = |id: &'static str, label: &str, hint: Option<String>, input: &TextField, which: FormField, placeholder: &str| {
            div()
                .flex()
                .flex_col()
                .gap_1p5()
                .w_full()
                .min_w_0()
                .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(label.to_string()))
                .child(
                    div()
                        .id(id)
                        .w_full()
                        .cursor_text()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if let Some(form) = this.integration_form.as_mut() {
                                form.field = which;
                                window.focus(&form.focus, cx);
                            }
                            cx.notify();
                        }))
                        .child(input.render_field(placeholder, focused && form.field == which).w_full()),
                )
                .children(hint.map(|h| div().text_xs().text_color(theme::fg_muted()).child(h)))
        };
        let forges = Forge::ALL.into_iter().map(|forge| {
            let active = forge == selected;
            div()
                .id(forge.label())
                .flex()
                .flex_grow_1()
                .flex_basis(px(120.0))
                .items_center()
                .justify_center()
                .gap_2()
                .px_3()
                .py_2p5()
                .rounded_lg()
                .border_1()
                .cursor_pointer()
                .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                .border_color(if active { theme::accent() } else { theme::edge() })
                .when(active, |el| el.border_2().bg(theme::accent_bg()))
                .when(!active, |el| el.hover(|s| s.bg(theme::hover())))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(form) = this.integration_form.as_mut() {
                        form.forge = forge;
                        form.error = None;
                    }
                    cx.notify();
                }))
                .child(forge_logo(forge, 20.0))
                .child(forge.label())
        });
        let token_page = token_url(selected, form.url.text.trim());
        let section = |title: &str| div().pt_1().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(theme::fg_muted()).child(title.to_uppercase());
        let panel = div()
            .flex()
            .flex_col()
            .gap_4()
            .p_5()
            .rounded_xl()
            .border_1()
            .border_color(theme::edge())
            .bg(theme::panel())
            .shadow_sm()
            .track_focus(&form.focus)
            .on_key_down(cx.listener(Self::integration_key))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(div().text_base().font_weight(FontWeight::SEMIBOLD).child(if form.editing.is_some() { "Edit integration" } else { "New integration" }))
                    .child(div().text_sm().text_color(theme::fg_muted()).child("Connect a repository host. Projects and Dashboard read its issues and merge requests.")),
            )
            .child(div().flex().flex_wrap().gap_2().children(forges))
            .child(section("Server"))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_3()
                    .child(div().flex_grow_1().flex_basis(px(160.0)).min_w_0().child(field("int-name", "Name", None, &form.name, FormField::Name, selected.label())))
                    .child(div().flex_grow_1().flex_shrink_1().flex_basis(px(280.0)).min_w_0().child(field("int-url", "Server URL", None, &form.url, FormField::Url, url_placeholder(selected)))),
            )
            .child(field(
                "int-aliases",
                "SSH host aliases (optional)",
                Some("Host names from ~/.ssh/config that remotes use in place of the server, as in git@github-work:org/app.git. Aliases with a matching HostName are found without this.".into()),
                &form.aliases,
                FormField::Aliases,
                "github-work, gitlab-company",
            ))
            .child(section("Access"))
            .child(field(
                "int-token",
                "Access token",
                Some(format!("{} The token is kept in the system keychain.", token_hint(selected))),
                &form.token,
                FormField::Token,
                if form.editing.is_some() { "Leave empty to keep the saved token" } else { "Paste the token" },
            ))
            .child(
                div()
                    .flex()
                    .child(button("int-token-page", format!("Create a token on {} ↗", selected.label())).text_color(theme::accent()).on_click(
                        move |_, _, cx| cx.open_url(&token_page),
                    )),
            )
            .children(form.error.clone().map(|e| {
                div().px_3().py_2().rounded_md().bg(theme::danger_bg()).text_sm().text_color(theme::danger()).child(e)
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .pt_3()
                    .flex_wrap()
                    .border_t_1()
                    .border_color(theme::edge())
                    .child(div().flex_grow_1().flex_basis(px(200.0)).text_xs().text_color(theme::fg_muted()).child("Tab moves between fields. Enter saves."))
                    .child(button("int-cancel", "Cancel").on_click(cx.listener(|this, _, _, cx| {
                        this.integration_form = None;
                        cx.notify();
                    })))
                    .child(
                        primary("int-save", if form.busy { "Checking…" } else { "Test and save" })
                            .when(form.busy, |el| el.opacity(0.6))
                            .on_click(cx.listener(|this, _, _, cx| this.save_integration(cx))),
                    ),
            );
        Some(panel.into_any_element())
    }

    pub(super) fn render_integration_settings(&mut self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let form_open = self.integration_form.is_some();
        let add = |id: &'static str, cx: &mut Context<Self>| {
            primary(id, "+ Add integration").on_click(cx.listener(|this, _, window, cx| this.open_integration_form(None, window, cx)))
        };
        let mut items: Vec<AnyElement> = self.state.integrations.clone().into_iter().enumerate().map(|(ix, i)| {
            let id = i.id.clone();
            let user = i.username.clone().map(|u| format!("@{u}")).unwrap_or_default();
            let aliases = if i.ssh_aliases.is_empty() { String::new() } else { format!("  ·  SSH: {}", i.ssh_aliases.join(", ")) };
            let edit = i.clone();
            let main = div()
                .flex()
                .items_center()
                .gap_3()
                .min_w_0()
                .child(icon_tile(forge_logo(i.forge, 18.0), false))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_x_2()
                                .child(div().font_weight(FontWeight::MEDIUM).child(i.name.clone()))
                                .child(div().text_color(theme::fg_muted()).child(user)),
                        )
                        .child(div().truncate().text_xs().text_color(theme::fg_muted()).child(format!(
                            "{}  ·  {}{aliases}",
                            i.forge.label(),
                            if i.base_url.is_empty() { i.forge.default_url().to_string() } else { i.base_url.clone() }
                        ))),
                );
            let trailing = div()
                .flex()
                .gap_1()
                .child(outlined(("int-edit", ix), "Edit").on_click(cx.listener(move |this, _, window, cx| {
                    this.open_integration_form(Some(&edit), window, cx)
                })))
                .child(button(("int-remove", ix), "Remove").on_click(cx.listener(move |this, _, _, cx| this.remove_integration(&id, cx))));
            div().px_4().py_3().child(wrap_row(main, trailing)).into_any_element()
        }).collect();
        if items.is_empty() {
            items.push(empty_state(
                "plug",
                "No integrations yet",
                "Connect GitHub, GitLab or Gitea with an access token.",
                (!form_open).then(|| add("int-add-empty", cx).into_any_element()),
            ));
        }
        let title = "Connected";
        let note = Some("Clone repositories when you add a project, and see issues and pull or merge requests in the dashboard.");
        let list = if form_open || self.state.integrations.is_empty() {
            group(title, note, items)
        } else {
            group_with_action(title, note, add("int-add", cx), items)
        };
        // With no integrations yet, the open form replaces the empty list.
        let mut out = if form_open && self.state.integrations.is_empty() { vec![] } else { vec![list] };
        out.extend(self.render_integration_form(window, cx));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_pages_follow_the_server() {
        assert_eq!(token_url(Forge::Github, ""), "https://github.com/settings/tokens/new?scopes=repo,read:user&description=Superior");
        assert!(token_url(Forge::Github, "https://git.corp.io/").starts_with("https://git.corp.io/settings/tokens/new"));
        assert!(token_url(Forge::Gitlab, "").starts_with("https://gitlab.com/-/user_settings/personal_access_tokens"));
        assert_eq!(token_url(Forge::Gitea, "https://gitea.x.io"), "https://gitea.x.io/user/settings/applications");
    }
}
