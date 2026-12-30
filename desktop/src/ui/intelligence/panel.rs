use super::super::{
    settings_kit::{block, group, seg, segs, setting},
    widgets::{button, outlined, primary, toggle},
};
use super::*;
use crate::theme;
use gpui::{div, prelude::*, AnyElement, KeyDownEvent, PromptButton, PromptLevel, Window};

pub(super) const FEATURES: [(&str, &str, &str); 4] = [
    ("history", "Session Search", "Index new messages locally. Import older project sessions manually."),
    ("memory", "Project Memory", "Share approved notes with all agent accounts in this project."),
    (
        "context",
        "Smart Handoff",
        "Keep task notes across account switches. Configure the usage limit rule separately in Agents.",
    ),
    ("skills", "Skill Learning", "Let agents propose reusable procedures for your review."),
];
impl Superior {
    fn reveal_hit(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.intelligence.panel;
        let Some(hit) = p.hits.get(index) else { return };
        let found = self.panes.iter_mut().filter(|(t, _)| t.workspace == p.id).find_map(|(target, panes)| {
            panes.sessions.iter_mut().filter(|s| !s.offline).find_map(|s| {
                let chat = s.chat.as_ref()?;
                if chat.log.path.as_ref() != Some(&hit.path) {
                    return None;
                }
                let ix = chat.log.items.iter().position(|item| {
                    let same_role = matches!(
                        (item.kind, hit.speaker.as_str()),
                        (crate::chat::ChatKind::User, "user") | (crate::chat::ChatKind::Assistant, "assistant")
                    );
                    same_role && item.time == hit.stamp && crate::intelligence::clean(&item.text) == hit.body
                })?;
                chat.reveal.set(Some(ix));
                s.show_chat = true;
                Some((target.clone(), s.id))
            })
        });
        if let Some((target, pane)) = found {
            self.focus_pane(&target, pane, window, cx);
        } else {
            p.expanded = (p.expanded != Some(index)).then_some(index);
            cx.notify();
        }
    }
    fn switch_feature(&mut self, feature: &'static str, cx: &mut Context<Self>) {
        let id = self.intelligence.panel.id.clone();
        let mut opts = self.intelligence_options(&id);
        match feature {
            "history" => {
                self.stop_index(&id);
                opts.since = opts.since.is_none().then(crate::usage::now_ms);
            }
            "memory" => opts.memory ^= true,
            "context" => {
                self.reset_handoff_jobs(&id);
                opts.handoff ^= true;
            }
            "skills" => opts.skills ^= true,
            _ => return,
        }
        let settings = &mut self.state.settings.intelligence;
        if opts == Options::default() {
            settings.remove(&id);
        } else {
            settings.insert(id.clone(), opts);
        }
        self.save();
        if feature != "history" {
            for (_, panes) in self.panes.iter().filter(|(t, _)| t.workspace == id) {
                for s in &panes.sessions {
                    self.intelligence.sent.remove(&s.uuid);
                }
            }
        }
        self.open_intelligence(&id, if opts.enabled(feature) && feature != "context" { feature } else { "" }, cx);
    }
    fn clear_feature(&mut self, feature: &'static str, label: &str, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.intelligence.panel.id.clone();
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Delete {label} data for this project?"),
            Some("This cannot be undone. Original agent logs stay on disk."),
            &[PromptButton::Cancel("Cancel".into()), PromptButton::Ok("Delete".into())],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await != Ok(1) {
                return;
            }
            let _ = this.update(cx, |this, cx| {
                if feature == "context" {
                    this.reset_handoff_jobs(&id);
                }
                if feature == "history" {
                    this.stop_index(&id);
                    if let Some(opt) = this.state.settings.intelligence.get_mut(&id).filter(|o| o.since.is_some()) {
                        opt.since = Some(crate::usage::now_ms());
                        this.save();
                    }
                }
                let result = if Db::exists(&id) { Db::open(&id).and_then(|mut db| db.clear(feature)) } else { Ok(()) };
                if this.intelligence.panel.id == id {
                    this.open_intelligence(&id, "", cx);
                    this.intelligence.panel.message = match result {
                        Ok(()) => "Project data deleted.".into(),
                        Err(e) => e.to_string(),
                    };
                }
            });
        })
        .detach();
    }
    pub(in crate::ui) fn render_intelligence(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let projects = self.intelligence_projects();
        if !projects.iter().any(|w| w.id == self.intelligence.panel.id) {
            let pick =
                projects.iter().find(|w| Some(&w.id) == self.state.active_workspace.as_ref()).or(projects.first());
            if let Some(id) = pick.map(|w| w.id.clone()) {
                self.open_intelligence(&id, "", cx);
            }
        }
        let mut groups = vec![self.render_project_picker(&projects, cx)];
        let p = &self.intelligence.panel;
        let Some(project) = projects.iter().find(|w| w.id == p.id) else { return groups };
        let opts = self.intelligence_options(&p.id);
        let mut rows = Vec::new();
        let exists = Db::exists(&p.id);
        for (i, (feature, label, hint)) in FEATURES.into_iter().enumerate() {
            let on = opts.enabled(feature);
            let mut controls = div().flex().gap_2().items_center();
            if on && feature != "context" {
                controls =
                    controls.child(outlined(("manage-feature", i), if i == 0 { "Search" } else { "Manage" }).on_click(
                        cx.listener(move |this, _, _, cx| {
                            let id = this.intelligence.panel.id.clone();
                            this.open_intelligence(&id, feature, cx);
                        }),
                    ));
            }
            if exists || on {
                controls = controls.child(
                    button(("clear-feature", i), "Clear")
                        .on_click(cx.listener(move |this, _, w, cx| this.clear_feature(feature, label, w, cx))),
                );
            }
            rows.push(setting(
                label,
                hint,
                controls.child(
                    toggle(("feature", i), on)
                        .on_click(cx.listener(move |this, _, _, cx| this.switch_feature(feature, cx))),
                ),
            ));
        }
        if opts.handoff {
            let policy = opts.checkpoints;
            for (i, (label, hint, on)) in [
                ("Automatic checkpoints", "Save changed tasks at the interval below.", policy.periodic),
                (
                    "Before the usage limit",
                    "Save changed tasks when a reported usage window reaches 95%.",
                    policy.before_limit,
                ),
                ("Before closing a terminal", "Save changed tasks when closing a pane or tab.", policy.before_close),
                ("After each step", "Save changed tasks when an agent finishes a turn.", policy.after_step),
                ("Verify Git before resume", "Require confirmation if the branch or HEAD changed.", policy.verify),
                (
                    "Allow cross-worktree transfer",
                    "Tasks stay isolated. An explicit --cross-worktree copies a task to a new ID.",
                    policy.cross,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let id = p.id.clone();
                rows.push(setting(
                    label,
                    hint,
                    toggle(("checkpoint-policy", i), on).on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(o) = this.state.settings.intelligence.get_mut(&id) {
                            let c = &mut o.checkpoints;
                            let flag = match i {
                                0 => &mut c.periodic,
                                1 => &mut c.before_limit,
                                2 => &mut c.before_close,
                                3 => &mut c.after_step,
                                4 => &mut c.verify,
                                _ => &mut c.cross,
                            };
                            *flag ^= true;
                            this.save();
                            cx.notify();
                        }
                    })),
                ));
            }
            for (i, (label, unit, values, current)) in [
                ("Checkpoint interval", "min", [5, 15, 30, 60], policy.interval),
                ("Checkpoint history", "days", [7, 14, 30, 90], policy.days),
            ]
            .into_iter()
            .enumerate()
            {
                rows.push(setting(
                    label,
                    "",
                    segs(values.into_iter().enumerate().map(|(j, n)| {
                        let id = p.id.clone();
                        seg(("checkpoint-choice", i * 4 + j), format!("{n} {unit}"), current == n).on_click(
                            cx.listener(move |this, _, _, cx| {
                                if let Some(o) = this.state.settings.intelligence.get_mut(&id) {
                                    if i == 0 {
                                        o.checkpoints.interval = n;
                                    } else {
                                        o.checkpoints.days = n;
                                    }
                                    this.save();
                                    cx.notify();
                                }
                            }),
                        )
                    })),
                ));
            }
        }
        if !self.state.settings.agent_control {
            rows.push(block(
                div()
                    .text_sm()
                    .child("Enable agent control in Agents for CLI access, proposals and agent-written task notes."),
            ));
        }
        if !p.message.is_empty() {
            rows.push(block(div().text_sm().child(p.message.clone())));
        }
        if let Some(err) = self.intelligence.errors.get(&p.id) {
            rows.push(block(div().text_sm().child(err.clone())));
        }
        let note = format!(
            "For {}. Open a new agent pane after you enable a feature. Notes sent to agents use extra tokens. Turning a feature off keeps its data.",
            project.name
        );
        groups.push(group("Features", Some(&note), rows));
        if opts.enabled(p.tab) {
            let focus = p.focus.as_ref().unwrap();
            let focused = focus.is_focused(window);
            let mut content = div().id("intelligence-panel").track_focus(focus).flex().flex_col().gap_3().on_key_down(
                cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    let p = &mut this.intelligence.panel;
                    let k = &event.keystroke;
                    if k.key == "enter" && p.tab == "history" {
                        p.page = 0;
                        this.refresh_intelligence(cx);
                    } else if k.key == "escape" {
                        p.edit = None;
                    } else if !p.fields[p.selected].key(k, cx) {
                        return;
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            );
            let field = |i: usize, hint: &str, cx: &mut Context<Self>| {
                div()
                    .id(("data-field", i))
                    .cursor_text()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let p = &mut this.intelligence.panel;
                        p.selected = i;
                        if let Some(f) = &p.focus {
                            window.focus(f, cx);
                        }
                        cx.notify();
                    }))
                    .child(p.fields[i].render_field(hint, focused && p.selected == i))
            };
            let heading = match p.tab {
                "history" => "Session Search",
                "memory" => "Project Memory",
                _ => "Skill Learning",
            };
            if p.tab == "history" {
                let importing = self.intelligence.importing.contains(&p.id);
                content = content
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::fg_dim())
                            .child("Filter by agent:codex, account:work, tree:main or date:2026-12-28 (UTC)."),
                    )
                    .child(
                        outlined("search-scope", if p.all_trees { "All worktrees" } else { "Current worktree" })
                            .on_click(cx.listener(|this, _, _, cx| {
                                let p = &mut this.intelligence.panel;
                                p.all_trees ^= true;
                                p.page = 0;
                                p.hits.clear();
                                this.refresh_intelligence(cx);
                            })),
                    )
                    .child(field(0, "Search messages", cx))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(primary("run-search", "Search").on_click(cx.listener(|this, _, _, cx| {
                                this.intelligence.panel.page = 0;
                                this.refresh_intelligence(cx)
                            })))
                            .child(
                                button(
                                    "import-history",
                                    if importing { "Importing…" } else { "Import project history" },
                                )
                                .on_click(cx.listener(|this, _, _, cx| this.import_history(cx))),
                            )
                            .when(p.page > 0, |el| {
                                el.child(button("prev-hits", "Previous").on_click(cx.listener(|this, _, _, cx| {
                                    this.intelligence.panel.page -= 1;
                                    this.refresh_intelligence(cx)
                                })))
                            })
                            .when(p.hits.len() == 25, |el| {
                                el.child(button("next-hits", "Next").on_click(cx.listener(|this, _, _, cx| {
                                    this.intelligence.panel.page += 1;
                                    this.refresh_intelligence(cx)
                                })))
                            }),
                    );
                if p.hits.is_empty() {
                    content = content.child(div().text_sm().child("No indexed messages match."));
                }
                for (i, h) in p.hits.iter().enumerate() {
                    let expanded = p.expanded == Some(i);
                    content = content.child(
                        div()
                            .id(("hit", i))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, window, cx| this.reveal_hit(i, window, cx)))
                            .child(div().text_xs().text_color(theme::fg_muted()).child(format!(
                                "{} · {} · {} · {} · session {}",
                                h.date, h.account, h.tree, h.speaker, h.session
                            )))
                            .child(div().text_sm().when(!expanded, |el| el.truncate()).child(if expanded {
                                h.body.clone()
                            } else {
                                crate::intelligence::clip(&h.body, 180).to_string()
                            })),
                    );
                }
            } else if p.edit.is_some() {
                let memory = p.tab == "memory";
                content = content.child(field(1, "Title", cx));
                if memory {
                    content = content.child(segs(
                        [
                            "Architecture",
                            "Decisions",
                            "Preferences",
                            "Known Issues",
                            "Solutions",
                            "Project Conventions",
                        ]
                        .into_iter()
                        .enumerate()
                        .map(|(i, name)| {
                            seg(("memory-category", i), name, p.fields[2].text == name).on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.intelligence.panel.fields[2].text = name.into();
                                    cx.notify();
                                },
                            ))
                        }),
                    ));
                } else {
                    content = content.child(field(2, "Description", cx));
                }
                content = content
                    .child(field(
                        3,
                        if memory { "Project note" } else { "Conditions, steps, commands and verification" },
                        cx,
                    ))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                primary("save-entry", "Save for review")
                                    .on_click(cx.listener(|this, _, _, cx| this.save_proposal(cx))),
                            )
                            .child(button("cancel-entry", "Cancel").on_click(cx.listener(|this, _, _, cx| {
                                this.intelligence.panel.edit = None;
                                cx.notify();
                            }))),
                    );
            } else {
                content = content.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(segs(["pending", "approved", "disabled", "archived"].into_iter().enumerate().map(
                            |(i, status)| {
                                seg(
                                    ("entry-status", i),
                                    ["Pending", "Approved", "Disabled", "Versions"][i],
                                    p.status == status,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let p = &mut this.intelligence.panel;
                                    p.status = status;
                                    p.entries.clear();
                                    this.refresh_intelligence(cx);
                                }))
                            },
                        )))
                        .child(
                            outlined("add-entry", "Add")
                                .on_click(cx.listener(|this, _, _, cx| this.edit_entry(Entry::default(), cx))),
                        ),
                );
                if p.entries.is_empty() {
                    content = content.child(div().text_sm().child("No entries in this section."));
                }
                for (i, e) in p.entries.iter().enumerate() {
                    let actions: &[&str] = match e.status.as_str() {
                        "pending" => &["Approve", "Edit", "Reject"],
                        "approved" => &["Edit", "Disable", "Delete"],
                        "disabled" => &["Enable", "Delete"],
                        _ => &[],
                    };
                    content = content.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .border_t_1()
                            .border_color(theme::edge())
                            .pt_3()
                            .child(div().text_sm().child(format!("{} · v{} · #{}", e.title, e.revision, e.id)))
                            .child(div().text_xs().text_color(theme::fg_dim()).child(format!(
                                "{} · {} · {}",
                                e.category,
                                e.source,
                                crate::intelligence::date(e.stamp)
                            )))
                            .child(div().text_sm().child(e.body.clone()))
                            .child(div().flex().gap_2().children(actions.iter().copied().map(|action| {
                                let entry = e.clone();
                                button((action, i), action).on_click(cx.listener(move |this, _, window, cx| {
                                    if action == "Delete" {
                                        this.confirm_delete_entry(entry.clone(), window, cx)
                                    } else if action == "Edit" {
                                        this.edit_entry(entry.clone(), cx)
                                    } else {
                                        this.review_entry(entry.clone(), action, cx)
                                    }
                                }))
                            }))),
                    );
                }
            }
            groups.push(group(heading, None, vec![block(content)]));
        }
        groups
    }
    fn confirm_delete_entry(&self, entry: Entry, window: &mut Window, cx: &mut Context<Self>) {
        let generation = self.intelligence.generation;
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Delete {}?", entry.title),
            Some("This removes all versions and pending revisions."),
            &[PromptButton::Cancel("Cancel".into()), PromptButton::Ok("Delete".into())],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(1) {
                let _ = this.update(cx, |this, cx| {
                    if this.intelligence.generation == generation {
                        this.review_entry(entry, "Delete", cx);
                    }
                });
            }
        })
        .detach();
    }
    fn edit_entry(&mut self, e: Entry, cx: &mut Context<Self>) {
        let p = &mut self.intelligence.panel;
        p.fields[1] = TextField { text: e.title.clone(), ..Default::default() };
        p.fields[2] = TextField {
            text: if p.tab == "memory" && e.category.is_empty() { "Architecture".into() } else { e.category.clone() },
            ..Default::default()
        };
        p.fields[3] = TextField { text: e.body.clone(), ..TextField::multiline() };
        p.edit = Some(e);
        p.selected = 1;
        cx.notify();
    }
    fn save_proposal(&mut self, cx: &mut Context<Self>) {
        let p = &mut self.intelligence.panel;
        let Some(mut e) = p.edit.clone() else { return };
        e.title = p.fields[1].text.clone();
        e.category = p.fields[2].text.clone();
        e.body = p.fields[3].text.clone();
        if e.status == "approved" {
            e.base = Some(e.id);
        }
        self.review_entry(e, "Save", cx);
    }
    fn review_entry(&mut self, e: Entry, action: &str, cx: &mut Context<Self>) {
        let p = &mut self.intelligence.panel;
        let result = Db::open(&p.id).and_then(|mut db| {
            if action == "Save" && e.status != "pending" {
                db.propose(p.tab, e, "User").map(|_| ())
            } else {
                db.review(p.tab, e, action)
            }
        });
        match result {
            Ok(()) => {
                p.edit = None;
                p.message = String::new();
                if action == "Save" {
                    p.status = "pending";
                }
                p.entries.clear();
                self.refresh_intelligence(cx);
            }
            Err(e) => {
                p.message = e.to_string();
                cx.notify();
            }
        }
    }
}
