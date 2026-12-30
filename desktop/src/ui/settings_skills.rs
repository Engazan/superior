//! Settings → Agents → Superior Skills. Keep filesystem work off the UI thread.
use super::{
    settings_kit::{group, setting},
    widgets::{outlined, toggle},
    Superior,
};
use crate::{
    control::skills::{self, Action, Location, GUIDES},
    state::AgentProfile,
    theme,
};
use gpui::{div, prelude::*, px, AnyElement, Context};
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct SkillPanel {
    profiles: Vec<AgentProfile>,
    rows: Vec<Location>,
    busy: bool,
    preview: Option<usize>,
    confirm: Option<PathBuf>,
    note: String,
}

impl SkillPanel {
    pub fn reset(&mut self) {
        self.profiles.clear();
        self.confirm = None;
    }
    fn matches(&self, profiles: &[AgentProfile]) -> bool {
        self.profiles.len() == profiles.len()
            && self.profiles.iter().zip(profiles).all(|(a, b)| {
                a.provider == b.provider && a.builtin == b.builtin && a.dir == b.dir && a.name == b.name && a.id == b.id
            })
    }
}

impl Superior {
    pub(super) fn update_installed_skills(&mut self, cx: &mut Context<Self>) {
        self.skill_job(Some(Action::Update), None, cx);
    }

    // None selects all locations at startup. Manual actions use only the displayed paths.
    fn skill_job(&mut self, action: Option<Action>, paths: Option<Vec<PathBuf>>, cx: &mut Context<Self>) {
        if self.skill_panel.busy {
            return;
        }
        self.skill_panel.busy = true;
        self.skill_panel.confirm = None;
        let profiles = self.state.profiles.clone();
        let task = cx.background_executor().spawn(async move {
            let mut rows = skills::locations(&profiles);
            let mut note = String::new();
            if let Some(action) = action {
                let mut changed = 0;
                let mut errors = vec![];
                for row in &rows {
                    if paths.as_ref().is_some_and(|paths| !paths.contains(&row.path)) {
                        continue;
                    }
                    let Ok(inv) = &row.inventory else { continue };
                    if action == Action::Update && inv.outdated == 0 {
                        continue;
                    }
                    match skills::apply(&row.path, action) {
                        Ok(n) => changed += n,
                        Err(e) => errors.push(format!("{} — {e}", row.labels.join(", "))),
                    }
                }
                note = format!("Changed {changed} files. {}", errors.join(" · "));
                rows = skills::locations(&profiles);
            }
            (profiles, rows, note)
        });
        cx.spawn(async move |this, cx| {
            let (profiles, rows, note) = task.await;
            let _ = this.update(cx, |this, cx| {
                let panel = &mut this.skill_panel;
                panel.busy = false;
                panel.profiles = profiles;
                panel.rows = rows;
                panel.note = note;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn render_superior_skills(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if !self.skill_panel.busy && !self.skill_panel.matches(&self.state.profiles) {
            self.skill_job(None, None, cx);
        }
        let panel = &self.skill_panel;
        let mut rows = vec![];
        let mut actions = div().flex().flex_wrap().gap_2().child(
            outlined("guides-preview", if panel.preview.is_some() { "Hide preview" } else { "Preview" }).on_click(
                cx.listener(|this, _, _, cx| {
                    this.skill_panel.preview = if this.skill_panel.preview.is_some() { None } else { Some(0) };
                    cx.notify();
                }),
            ),
        );
        if !panel.busy {
            actions = actions.child(
                outlined("guides-refresh", "Refresh")
                    .on_click(cx.listener(|this, _, _, cx| this.skill_job(None, None, cx))),
            );
            for (id, label, action) in
                [("guides-install", "Install all", Action::Install), ("guides-update", "Update all", Action::Update)]
            {
                let paths: Vec<_> = panel
                    .rows
                    .iter()
                    .filter(|r| {
                        r.inventory.as_ref().is_ok_and(|i| {
                            if action == Action::Install {
                                i.missing > 0
                            } else {
                                i.outdated > 0
                            }
                        })
                    })
                    .map(|r| r.path.clone())
                    .collect();
                if !paths.is_empty() {
                    actions = actions.child(outlined(id, label).on_click(
                        cx.listener(move |this, _, _, cx| this.skill_job(Some(action), Some(paths.clone()), cx)),
                    ));
                }
            }
        }
        rows.push(setting(
            "Command guides",
            if panel.busy { "Checking account folders…" } else { &panel.note },
            actions,
        ));
        if let Some(selected) = panel.preview {
            let mut tabs = div().flex().flex_wrap().gap_1();
            for (i, &(name, _)) in GUIDES.iter().enumerate() {
                tabs = tabs.child(
                    outlined(("guide-tab", i), name)
                        .when(i == selected, |b| b.bg(theme::hover()).text_color(theme::fg()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.skill_panel.preview = Some(i);
                            cx.notify();
                        })),
                );
            }
            rows.push(
                div()
                    .flex()
                    .flex_col()
                    .p_3()
                    .gap_2()
                    .child(tabs)
                    .child(
                        div()
                            .id(("guide-body", selected))
                            .max_h(px(320.))
                            .overflow_y_scroll()
                            .text_sm()
                            .child(GUIDES[selected].1),
                    )
                    .into_any_element(),
            );
        }
        if !panel.busy {
            for (i, row) in panel.rows.iter().enumerate() {
                let mut buttons = div().flex().flex_wrap().gap_2();
                let mut hint = row.path.display().to_string();
                let status = match &row.inventory {
                    Err(e) => {
                        hint.push_str(&format!(" · {e}"));
                        "Unavailable".into()
                    }
                    Ok(inv) => {
                        let path = row.path.clone();
                        if inv.missing > 0 || inv.outdated > 0 {
                            let (label, action) = if inv.outdated > 0 {
                                ("Update", Action::Update)
                            } else {
                                ("Install", Action::Install)
                            };
                            let target = path.clone();
                            buttons = buttons.child(outlined(("guide-install", i), label).on_click(cx.listener(
                                move |this, _, _, cx| this.skill_job(Some(action), Some(vec![target.clone()]), cx),
                            )));
                        }
                        if inv.installed + inv.outdated > 0 {
                            let confirm = panel.confirm.as_ref() == Some(&path);
                            if confirm {
                                buttons = buttons.child(outlined(("guide-cancel", i), "Cancel").on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.skill_panel.confirm = None;
                                        cx.notify();
                                    },
                                )));
                            }
                            buttons = buttons.child(
                                outlined(("guide-remove", i), if confirm { "Confirm uninstall" } else { "Uninstall" })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if confirm {
                                            this.skill_job(Some(Action::Uninstall), Some(vec![path.clone()]), cx)
                                        } else {
                                            this.skill_panel.confirm = Some(path.clone());
                                            cx.notify();
                                        }
                                    })),
                            );
                        }
                        if !inv.protected.is_empty() {
                            hint.push_str(&format!(" · Skipped {}", inv.protected.join(", ")));
                            "Modified locally or unmanaged".into()
                        } else if inv.outdated > 0 {
                            "Outdated".into()
                        } else if inv.installed == 0 {
                            "Not installed".into()
                        } else if inv.missing > 0 {
                            format!("{} of {} installed", inv.installed, GUIDES.len())
                        } else {
                            "Installed".into()
                        }
                    }
                };
                rows.push(setting(&format!("{} · {status}", row.labels.join(" / ")), &hint, buttons));
            }
        }
        rows.push(setting(
            "Update installed guides at startup",
            "Keep local edits. Leave new accounts unchanged.",
            toggle("guides-auto", self.state.settings.auto_update_skills).on_click(cx.listener(|this, _, _, cx| {
                this.state.settings.auto_update_skills ^= true;
                this.save();
                cx.notify();
            })),
        ));
        group("Superior Skills",Some("Install eight guides per folder. Accounts that share a folder share these files. Open a new agent pane after installation."),rows)
    }
}
