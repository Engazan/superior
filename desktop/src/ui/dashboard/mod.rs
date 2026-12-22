//! Forge dashboard: issues and pull / merge requests of the active
//! workspace's repository (GitHub, GitLab or Gitea).

mod tiles;
pub(in crate::ui) mod view;

pub use tiles::DashView;

use super::text_field::TextField;
use super::Superior;
use crate::forge::dashboard::{self, Filter, Item, ItemState, Kind};
use crate::forge::{self, secrets, ForgeBinding, Integration};
use crate::usage::now_ms;
use gpui::{Context, FocusHandle};

pub struct Dashboard {
    pub kind: Kind,
    pub mine: bool,
    pub open_only: bool,
    pub query: TextField,
    pub query_focus: FocusHandle,
    pub items: Vec<Item>,
    pub truncated: bool,
    pub loading: bool,
    pub error: Option<String>,
    /// Seconds since the epoch of the last good answer.
    pub loaded_at: Option<i64>,
    /// Workspace and filter of `items`.
    loaded_for: Option<(String, Filter)>,
    pub selected: Option<u64>,
    request: u64,
    /// Which list the tiles picked: the filtered list, review requests or blocked changes.
    pub view: DashView,
    pub summary: Option<crate::forge::attention::Summary>,
    pub summary_loading: bool,
    pub summary_error: Option<String>,
    /// Workspace of `summary`.
    summary_for: Option<String>,
    summary_request: u64,
}

impl Dashboard {
    pub fn new(cx: &mut Context<Superior>) -> Self {
        Self {
            kind: Kind::Merge,
            mine: false,
            open_only: true,
            query: TextField::default(),
            query_focus: cx.focus_handle(),
            items: Vec::new(),
            truncated: false,
            loading: false,
            error: None,
            loaded_at: None,
            loaded_for: None,
            selected: None,
            request: 0,
            view: DashView::Items,
            summary: None,
            summary_loading: false,
            summary_error: None,
            summary_for: None,
            summary_request: 0,
        }
    }

    pub fn filter(&self) -> Filter {
        Filter { kind: self.kind, open_only: self.open_only, mine: self.mine }
    }

    /// Items that match the search text: open ones first, newest first.
    pub fn visible(&self) -> Vec<&Item> {
        let q = self.query.text.trim().to_lowercase();
        self.source()
            .into_iter()
            .filter(|i| {
                if q.is_empty() {
                    return true;
                }
                let mut hay = format!("{} {} {} {}", i.title, i.reference(), i.author, i.source_branch.as_deref().unwrap_or(""));
                for extra in i.assignees.iter().chain(i.labels.iter().map(|l| &l.name)) {
                    hay.push(' ');
                    hay.push_str(extra);
                }
                hay.to_lowercase().contains(&q)
            })
            .collect()
    }

    pub fn selected_item(&self) -> Option<&Item> {
        let visible = self.visible();
        self.selected.and_then(|id| visible.iter().find(|i| i.id == id).copied()).or_else(|| visible.first().copied())
    }

    pub fn open_count(&self) -> usize {
        self.items.iter().filter(|i| i.state == ItemState::Open).count()
    }
}

impl Superior {
    /// The forge repository of the active workspace, with its integration.
    pub fn active_forge(&self) -> Option<(Integration, String)> {
        self.forge_for(self.state.active()?.id.as_str())
    }

    /// The forge repository of a workspace with Dashboard or Projects on.
    pub fn forge_for(&self, workspace: &str) -> Option<(Integration, String)> {
        let ws = self.state.workspace(workspace).filter(|ws| self.state.layout_for(ws).uses_forge())?;
        let binding = self.forge_projects.get(&ws.id)?;
        let integration = self.state.integrations.iter().find(|i| i.id == binding.integration)?.clone();
        Some((integration, binding.full_name.clone()))
    }

    /// Match workspaces with Dashboard enabled to a binding saved at clone
    /// time, else the `origin` remote. Runs `git config` off the main thread.
    pub fn resolve_forge_projects(&mut self, cx: &mut Context<Self>) {
        let integrations = self.state.integrations.clone();
        let workspaces: Vec<_> = self.state.workspaces.iter()
            .filter(|ws| self.state.layout_for(ws).uses_forge())
            .map(|w| (w.id.clone(), w.path.clone(), w.forge.clone()))
            .collect();
        if integrations.is_empty() || workspaces.is_empty() {
            self.forge_resolution = None;
            self.forge_projects.clear();
            cx.notify();
            return;
        }
        let task = cx.background_executor().spawn(async move {
            workspaces
                .into_iter()
                .filter_map(|(id, path, saved)| {
                    let saved = saved.filter(|b: &ForgeBinding| integrations.iter().any(|i| i.id == b.integration));
                    saved.or_else(|| forge::match_project(&path, &integrations)).map(|b| (id, b))
                })
                .collect::<Vec<_>>()
        });
        self.forge_resolution = Some(cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| {
                this.forge_projects = found.into_iter()
                    .filter(|(id, _)| this.state.workspace(id).is_some_and(|ws| this.state.layout_for(ws).uses_forge()))
                    .collect();
                if this.mode.uses_forge() && this.active_forge().is_none() {
                    this.mode = super::AppMode::Agents;
                }
                cx.notify();
            });
        }));
    }

    /// Load the list for the current filter; `force` reloads the same filter.
    pub fn load_dashboard(&mut self, force: bool, cx: &mut Context<Self>) {
        let Some((integration, full_name)) = self.active_forge() else { return };
        let Some(ws) = self.state.active_workspace.clone() else { return };
        if force || self.dashboard.summary_for.as_deref() != Some(ws.as_str()) {
            self.load_summary(cx);
        }
        let filter = self.dashboard.filter();
        let key = (ws, filter);
        if !force && self.dashboard.loaded_for.as_ref() == Some(&key) {
            return;
        }
        if self.dashboard.loaded_for.as_ref().map(|k| &k.0) != Some(&key.0) {
            self.dashboard.items.clear();
            self.dashboard.selected = None;
            self.dashboard.loaded_at = None;
        }
        self.dashboard.request += 1;
        let request = self.dashboard.request;
        self.dashboard.loading = true;
        self.dashboard.error = None;
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            let token = secrets::load(&integration.id).ok_or_else(|| "The token is missing in the keychain. Add the integration again.".to_string())?;
            dashboard::list(&integration, &token, &full_name, filter).map_err(|e| e.to_string())
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let d = &mut this.dashboard;
                if d.request != request {
                    return;
                }
                d.loading = false;
                match result {
                    Ok(list) => {
                        d.items = list.items;
                        d.truncated = list.truncated;
                        d.loaded_at = Some(now_ms() / 1000);
                        d.loaded_for = Some(key);
                        if d.selected.is_some_and(|id| !d.items.iter().any(|i| i.id == id)) {
                            d.selected = None;
                        }
                    }
                    Err(err) => d.error = Some(err),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_dashboard_filter(&mut self, change: impl FnOnce(&mut Dashboard), cx: &mut Context<Self>) {
        let before = self.dashboard.filter();
        self.dashboard.view = DashView::Items;
        change(&mut self.dashboard);
        if self.dashboard.filter() != before {
            if self.dashboard.kind != before.kind {
                self.dashboard.items.clear();
                self.dashboard.selected = None;
            }
            self.load_dashboard(false, cx);
        }
        cx.notify();
    }
}
