//! Settings → Integrations: GitHub, GitLab and Gitea connections. The token
//! is checked against the server, then kept in the keychain.

use super::text_field::TextField;
use super::widgets::{button, outlined, section_title};
use super::Superior;
use crate::forge::{self, secrets, Forge, Integration};
use crate::icons::forge_logo;
use crate::state::new_id;
use crate::theme;
use gpui::{div, prelude::*, AnyElement, Context, FocusHandle, KeyDownEvent, MouseButton, Window};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FormField {
    Name,
    Url,
    Token,
}

pub struct IntegrationForm {
    pub forge: Forge,
    pub name: TextField,
    pub url: TextField,
    pub token: TextField,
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

fn url_placeholder(forge: Forge) -> &'static str {
    match forge {
        Forge::Github => "https://github.com (or a GitHub Enterprise URL)",
        Forge::Gitlab => "https://gitlab.com",
        Forge::Gitea => "https://gitea.example.com",
    }
}

impl Superior {
    fn open_integration_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        window.focus(&focus);
        self.integration_form = Some(IntegrationForm {
            forge: Forge::Github,
            name: TextField::default(),
            url: TextField::default(),
            token: TextField::secret(),
            field: FormField::Token,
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
        let name = match form.name.text.trim() {
            "" => forge.label().to_string(),
            n => n.chars().take(60).collect(),
        };
        form.busy = true;
        form.error = None;
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            let username = forge::test_connection(forge, &base_url, &token).map_err(|e| e.to_string())?;
            let id = new_id();
            secrets::store(&id, &token)?;
            Ok::<_, String>(Integration { id, forge, name, base_url, username: Some(username).filter(|u| !u.is_empty()) })
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(integration) => {
                        this.state.integrations.push(integration);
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
                        (FormField::Name, false) | (FormField::Token, true) => FormField::Url,
                        (FormField::Url, false) | (FormField::Name, true) => FormField::Token,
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
            FormField::Token => &mut form.token,
        };
        if field.key(k, || cx.read_from_clipboard().and_then(|c| c.text())) {
            form.error = None;
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn render_integration_form(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.integration_form.as_ref()?;
        let selected = form.forge;
        let field = |id: &'static str, label: &str, input: &TextField, which: FormField, placeholder: &str, focused: bool| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_xs().text_color(theme::fg_dim()).child(label.to_string()))
                .child(
                    div()
                        .id(id)
                        .cursor_text()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if let Some(form) = this.integration_form.as_mut() {
                                form.field = which;
                                window.focus(&form.focus);
                            }
                            cx.notify();
                        }))
                        .child(input.render_field(placeholder, focused && form.field == which)),
                )
        };
        let focused = form.focus.is_focused(window);
        let forges = Forge::ALL.into_iter().map(|forge| {
            let active = forge == selected;
            div()
                .id(forge.label())
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py_1p5()
                .rounded_md()
                .border_1()
                .cursor_pointer()
                .border_color(if active { theme::accent() } else { theme::edge() })
                .when(active, |el| el.bg(theme::accent_bg()))
                .hover(|s| s.bg(theme::hover()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(form) = this.integration_form.as_mut() {
                        form.forge = forge;
                        form.error = None;
                    }
                    cx.notify();
                }))
                .child(forge_logo(forge, 18.0))
                .child(forge.label())
        });
        let panel = div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded_lg()
            .border_1()
            .border_color(theme::edge())
            .bg(theme::panel())
            .track_focus(&form.focus)
            .on_key_down(cx.listener(Self::integration_key))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child("New integration"))
            .child(div().flex().gap_2().children(forges))
            .child(field("int-name", "Name", &form.name, FormField::Name, selected.label(), focused))
            .child(field("int-url", "Server URL", &form.url, FormField::Url, url_placeholder(selected), focused))
            .child(field("int-token", "Access token", &form.token, FormField::Token, "Paste the token", focused))
            .child(div().text_xs().text_color(theme::fg_muted()).child(format!(
                "{} The token is kept in the macOS keychain.",
                token_hint(selected)
            )))
            .children(form.error.clone().map(|e| div().text_xs().text_color(theme::danger()).child(e)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        outlined("int-save", if form.busy { "Checking…" } else { "Test and save" })
                            .on_click(cx.listener(|this, _, _, cx| this.save_integration(cx))),
                    )
                    .child(button("int-cancel", "Cancel").on_click(cx.listener(|this, _, _, cx| {
                        this.integration_form = None;
                        cx.notify();
                    })))
                    .child(div().text_xs().text_color(theme::fg_muted()).child("Tab moves between fields.")),
            );
        Some(panel.into_any_element())
    }

    pub(super) fn render_integration_settings(&mut self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let rows = self.state.integrations.clone().into_iter().enumerate().map(|(ix, i)| {
            let id = i.id.clone();
            let user = i.username.clone().map(|u| format!("@{u}")).unwrap_or_default();
            div()
                .flex()
                .items_center()
                .gap_3()
                .py_2()
                .border_b_1()
                .border_color(theme::edge())
                .child(forge_logo(i.forge, 24.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(div().flex().gap_2().child(i.name.clone()).child(div().text_color(theme::fg_muted()).child(user)))
                        .child(div().truncate().text_xs().text_color(theme::fg_muted()).child(format!(
                            "{}  ·  {}",
                            i.forge.label(),
                            if i.base_url.is_empty() { i.forge.default_url().to_string() } else { i.base_url.clone() }
                        ))),
                )
                .child(button(("int-remove", ix), "Remove").on_click(cx.listener(move |this, _, _, cx| this.remove_integration(&id, cx))))
        });
        let empty = self.state.integrations.is_empty();
        let list = div()
            .flex()
            .flex_col()
            .child(section_title("Connected"))
            .child(div().py_2().text_xs().text_color(theme::fg_muted()).child(
                "Connect a forge to clone its repositories when you add a project, and to see issues and pull or merge requests in the dashboard.",
            ))
            .when(empty, |el| el.child(div().py_2().text_color(theme::fg_muted()).child("No integrations yet.")))
            .children(rows)
            .when(self.integration_form.is_none(), |el| {
                el.child(
                    div().pt_3().flex().child(
                        outlined("int-add", "+ Add integration…")
                            .on_click(cx.listener(|this, _, window, cx| this.open_integration_form(window, cx))),
                    ),
                )
            });
        let mut out = vec![list.into_any_element()];
        out.extend(self.render_integration_form(window, cx));
        out
    }
}
