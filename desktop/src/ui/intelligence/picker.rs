//! The top of Settings → Intelligence: a profile choice and the list of
//! its projects. The choice only filters this page; the sidebar keeps its
//! own profile.

use super::super::settings_kit::{block, empty_state, group, icon_tile, seg, segs, setting, status};
use super::{panel::FEATURES, Panel, Superior};
use crate::{icons::icon, profiles::WorkspaceProfile, state::Workspace, theme};
use gpui::{div, prelude::*, AnyElement, Context, FontWeight};

impl Superior {
    /// The profile whose projects the page lists: the chosen one, else the sidebar's.
    fn intelligence_profile(&self) -> Option<&WorkspaceProfile> {
        let s = &self.state;
        self.intelligence
            .profile
            .as_deref()
            .and_then(|id| s.workspace_profiles.iter().find(|p| p.id == id))
            .or_else(|| s.active_profile())
            .or_else(|| s.workspace_profiles.first())
    }

    /// The projects of the chosen profile, in sidebar order.
    pub(super) fn intelligence_projects(&self) -> Vec<Workspace> {
        self.intelligence_profile()
            .map(|p| p.workspaces.iter().filter_map(|id| self.state.workspace(id).cloned()).collect())
            .unwrap_or_default()
    }

    /// Show the projects of another profile and open its first project.
    fn pick_intelligence_profile(&mut self, id: String, cx: &mut Context<Self>) {
        self.intelligence.profile = Some(id);
        match self.intelligence_projects().first() {
            Some(w) => {
                let id = w.id.clone();
                self.open_intelligence(&id, "", cx);
            }
            None => {
                self.intelligence.generation += 1;
                self.intelligence.panel = Panel::default();
                cx.notify();
            }
        }
    }

    /// The "Profile and project" group.
    pub(super) fn render_project_picker(&self, projects: &[Workspace], cx: &mut Context<Self>) -> AnyElement {
        let chosen = self.intelligence_profile().map(|p| p.id.clone());
        let sidebar = self.state.active_profile().map(|p| p.name.clone()).unwrap_or_default();
        let profiles = segs(self.state.workspace_profiles.iter().enumerate().map(|(i, p)| {
            let id = p.id.clone();
            seg(("intelligence-profile", i), p.name.clone(), chosen.as_ref() == Some(&p.id))
                .on_click(cx.listener(move |this, _, _, cx| this.pick_intelligence_profile(id.clone(), cx)))
        }));
        let mut rows = vec![setting(
            "Profile",
            &format!("The sidebar shows {sidebar}. Pick a profile to list its projects here."),
            profiles,
        )];
        if projects.is_empty() {
            rows.push(empty_state(
                "folder",
                "No projects in this profile",
                "Add a project to this profile in the sidebar, or pick a different profile.",
                None,
            ));
        }
        for (i, w) in projects.iter().enumerate() {
            rows.push(self.project_row(i, w, cx));
        }
        group(
            "Profile and project",
            Some("Each project has its own features. All worktrees of a project share them."),
            rows,
        )
    }

    /// One project: name, path and how many features are on. Click to select.
    fn project_row(&self, i: usize, w: &Workspace, cx: &mut Context<Self>) -> AnyElement {
        let selected = w.id == self.intelligence.panel.id;
        let opts = self.intelligence_options(&w.id);
        let on = FEATURES.iter().filter(|(f, ..)| opts.enabled(f)).count();
        let state = if on == 0 {
            status("Off", theme::fg_muted())
        } else {
            status(format!("{on} of {} on", FEATURES.len()), theme::accent())
        };
        let id = w.id.clone();
        let row = div()
            .id(("intelligence-project", i))
            .flex()
            .items_center()
            .gap_3()
            .min_w_0()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.open_intelligence(&id, "", cx)))
            .child(icon_tile(icon("folder", 16.0, if selected { theme::accent() } else { theme::fg_muted() }), selected))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().when(selected, |el| el.font_weight(FontWeight::MEDIUM)).child(w.name.clone()))
                    .child(div().truncate().text_xs().text_color(theme::fg_muted()).child(w.path.display().to_string())),
            )
            .child(state)
            .child(div().w(gpui::px(16.0)).children(selected.then(|| icon("check", 14.0, theme::accent()))));
        div()
            .when(selected, |el| el.bg(theme::accent_bg()))
            .when(!selected, |el| el.hover(|s| s.bg(theme::hover())))
            .child(block(row))
            .into_any_element()
    }
}
