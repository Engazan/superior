//! "Add project" dialog: open a local folder, or clone a repository from a
//! connected GitHub, GitLab or Gitea integration.

use super::text_field::TextField;
use super::widgets::outlined;
use super::{MainView, Superior};
use crate::forge::{self, secrets, ForgeBinding, RemoteRepo};
use crate::icons::forge_logo;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, FocusHandle, KeyDownEvent, MouseButton, PathPromptOptions, Window};

pub struct AddProject {
    /// Index into the integrations list.
    pub integration: usize,
    pub repos: Vec<RemoteRepo>,
    pub loading: bool,
    pub error: Option<String>,
    pub query: TextField,
    pub focus: FocusHandle,
    /// Repository being cloned.
    pub cloning: Option<String>,
    request: u64,
}

impl Superior {
    /// "+" next to Workspaces: a folder picker, or this dialog when an integration exists.
    pub fn add_workspace_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.integrations.is_empty() {
            return self.open_folder_dialog(cx);
        }
        let focus = cx.focus_handle();
        window.focus(&focus);
        self.add_project = Some(AddProject {
            integration: 0,
            repos: Vec::new(),
            loading: false,
            error: None,
            query: TextField::default(),
            focus,
            cloning: None,
            request: 0,
        });
        self.load_repos(cx);
    }

    fn close_add_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.add_project = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    fn load_repos(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.add_project.as_mut() else { return };
        let Some(integration) = self.state.integrations.get(dialog.integration).cloned() else { return };
        dialog.request += 1;
        let request = dialog.request;
        dialog.loading = true;
        dialog.error = None;
        dialog.repos.clear();
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            let token = secrets::load(&integration.id).ok_or_else(|| "The token is missing in the keychain.".to_string())?;
            forge::list_repos(&integration, &token).map_err(|e| e.to_string())
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let Some(dialog) = this.add_project.as_mut().filter(|d| d.request == request) else { return };
                dialog.loading = false;
                match result {
                    Ok(repos) => dialog.repos = repos,
                    Err(err) => dialog.error = Some(err),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Ask for the parent folder, clone into it, then open it as a workspace.
    fn clone_repo(&mut self, repo: RemoteRepo, cx: &mut Context<Self>) {
        let Some(dialog) = self.add_project.as_ref().filter(|d| d.cloning.is_none()) else { return };
        let Some(integration) = self.state.integrations.get(dialog.integration).cloned() else { return };
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Clone here".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let Some(parent) = paths.into_iter().next() else { return };
            let full_name = repo.full_name.clone();
            let Ok(task) = this.update(cx, |this, cx| {
                if let Some(d) = this.add_project.as_mut() {
                    d.cloning = Some(full_name.clone());
                    d.error = None;
                }
                cx.notify();
                let integration = integration.clone();
                cx.background_executor().spawn(async move {
                    let token = secrets::load(&integration.id).ok_or_else(|| "The token is missing in the keychain.".to_string())?;
                    forge::clone(&integration, &token, &repo, &parent).map_err(|e| e.to_string())
                })
            }) else {
                return;
            };
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result.and_then(|dest| this.state.add_workspace(&dest)) {
                    Ok(id) => {
                        if let Some(ws) = this.state.workspace_mut(&id) {
                            ws.forge = Some(ForgeBinding { integration: integration.id.clone(), full_name });
                        }
                        this.add_project = None;
                        this.view = MainView::Terminals;
                        this.save();
                        this.sync_worktrees(&id, cx);
                        this.refresh_active_git(cx);
                        this.resolve_forge_projects(cx);
                    }
                    Err(err) => {
                        if let Some(d) = this.add_project.as_mut() {
                            d.cloning = None;
                            d.error = Some(err);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn add_project_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if k.key == "escape" {
            return self.close_add_project(window, cx);
        }
        let Some(dialog) = self.add_project.as_mut() else { return };
        if dialog.query.key(k, || cx.read_from_clipboard().and_then(|c| c.text())) {
            cx.stop_propagation();
            cx.notify();
        }
    }

    pub(super) fn render_add_project(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.add_project.as_ref()?;
        let q = dialog.query.text.trim().to_lowercase();
        let busy = dialog.cloning.is_some();
        let tabs = self.state.integrations.iter().enumerate().map(|(ix, i)| {
            let active = ix == dialog.integration;
            div()
                .id(("add-int", ix))
                .flex()
                .items_center()
                .gap_1p5()
                .px_2p5()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .border_1()
                .border_color(if active { theme::accent() } else { theme::edge() })
                .when(active, |el| el.bg(theme::accent_bg()))
                .hover(|s| s.bg(theme::hover()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(d) = this.add_project.as_mut().filter(|d| d.cloning.is_none()) {
                        d.integration = ix;
                        this.load_repos(cx);
                    }
                }))
                .child(forge_logo(i.forge, 16.0))
                .child(div().text_xs().child(i.name.clone()))
        });
        let repos = dialog
            .repos
            .iter()
            .filter(|r| q.is_empty() || r.full_name.to_lowercase().contains(&q) || r.description.to_lowercase().contains(&q))
            .take(200)
            .enumerate()
            .map(|(ix, repo)| {
                let pick = repo.clone();
                let cloning = dialog.cloning.as_deref() == Some(repo.full_name.as_str());
                div()
                    .id(("add-repo", ix))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_1p5()
                    .rounded_md()
                    .when(!busy, |el| el.cursor_pointer().hover(|s| s.bg(theme::hover())))
                    .when(cloning, |el| el.bg(theme::accent_bg()))
                    .on_click(cx.listener(move |this, _, _, cx| this.clone_repo(pick.clone(), cx)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(repo.full_name.clone()))
                            .when(!repo.description.is_empty(), |el| {
                                el.child(div().truncate().text_xs().text_color(theme::fg_muted()).child(repo.description.clone()))
                            }),
                    )
                    .child(div().text_xs().text_color(theme::fg_muted()).child(if cloning {
                        "Cloning…"
                    } else if repo.private {
                        "private"
                    } else {
                        "public"
                    }))
            });
        let status = if dialog.loading {
            Some("Loading repositories…".to_string())
        } else if dialog.repos.is_empty() && dialog.error.is_none() {
            Some("No repositories found.".to_string())
        } else {
            None
        };
        let panel = div()
            .id("add-project")
            .w(px(620.0))
            .h(px(560.0))
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::edge())
            .rounded_lg()
            .shadow_lg()
            .track_focus(&dialog.focus)
            .on_key_down(cx.listener(Self::add_project_key))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_base().font_weight(gpui::FontWeight::SEMIBOLD).child("Add project"))
                    .child(outlined("add-local", "Open local folder…").on_click(cx.listener(|this, _, window, cx| {
                        this.close_add_project(window, cx);
                        this.open_folder_dialog(cx);
                    }))),
            )
            .child(div().text_xs().text_color(theme::fg_muted()).child("Or clone a repository. Click one, then choose where to put it."))
            .child(div().flex().flex_wrap().gap_2().children(tabs))
            .child(dialog.query.render_field("Filter repositories…", true))
            .children(dialog.error.clone().map(|e| div().text_xs().text_color(theme::danger()).child(e)))
            .children(status.map(|s| div().text_xs().text_color(theme::fg_muted()).child(s)))
            .child(div().id("add-repos").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().children(repos));
        Some(
            div()
                .id("add-project-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::backdrop())
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                    if this.add_project.as_ref().is_some_and(|d| d.cloning.is_none()) {
                        this.close_add_project(window, cx);
                    }
                }))
                .child(panel)
                .into_any_element(),
        )
    }
}
