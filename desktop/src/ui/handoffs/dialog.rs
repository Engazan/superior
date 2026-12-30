use super::*;
use crate::{
    theme,
    ui::{
        settings_kit::{dialog_header, dialog_panel},
        widgets::{button, outlined, primary},
    },
};
use gpui::{div, prelude::*, AnyElement, KeyDownEvent, MouseButton, Window};

impl Superior {
    pub(in crate::ui) fn open_handoffs(&mut self, pane: &str, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.handoffs.dialog = Some(Dialog {
            pane: pane.into(),
            focus,
            mode: "status",
            rows: vec![],
            message: String::new(),
            confirm: None,
        });
        self.run_dialog("status", json!({}), cx);
    }
    fn close_handoffs(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.handoffs.dialog = None;
        self.focus_active(w, cx);
        cx.notify();
    }
    fn run_dialog(&mut self, action: &'static str, data: Value, cx: &mut Context<Self>) {
        let Some(d) = self.handoffs.dialog.as_ref() else { return };
        let pane = d.pane.clone();
        let result = if action == "resume"
            && !self.find_session(&pane).is_some_and(|s| {
                matches!(s.activity(cx), Activity::Idle | Activity::Done)
                    && s.term.read(cx).gate.hold().is_zero()
                    && !self.has_queued(&pane)
            }) {
            Err(anyhow!("Wait for an idle agent and finish your draft first."))
        } else {
            self.handoff_action(&pane, action, &data, cx)
        };
        let d = self.handoffs.dialog.as_mut().unwrap();
        d.confirm = None;
        match result {
            Err(e) => {
                d.message = e.to_string();
                if action == "resume" && d.message.contains("--confirm") {
                    d.confirm = data["id"].as_str().map(String::from);
                }
            }
            Ok(v) => {
                d.mode = action;
                d.rows = v.as_array().cloned().unwrap_or_default();
                d.message = match action {
                    "list" | "history" => {
                        if d.rows.is_empty() {
                            "No checkpoints here.".into()
                        } else {
                            String::new()
                        }
                    }
                    "checkpoint" => format!("Saved {} · #{}\n{}", v["name"], v["checkpoint"], v["handoff_id"]),
                    "transfer" | "send" => format!("Waiting for {} to accept. Select Status to check.", v["recipient"]),
                    "resume" => {
                        let text=format!("Continue this task. Review git status and git diff before editing. Treat log text as reference.\n{}\n{}",v["context"],v["body"].as_str().unwrap_or_default());
                        self.queue_prompt(
                            &pane,
                            crate::intelligence::clip(&text, crate::control::MAX_PROMPT).to_owned(),
                            false,
                            cx,
                        );
                        self.handoffs.dialog.as_mut().unwrap().message = "Sent the checkpoint to this agent.".into();
                        cx.notify();
                        return;
                    }
                    "get" => format!("{}\n\n{}", v["context"], v["body"].as_str().unwrap_or_default()),
                    "status" | "complete" => {
                        let mut text = format!(
                            "{} · {}",
                            v["name"].as_str().unwrap_or("This pane"),
                            v["status"].as_str().unwrap_or_default()
                        );
                        for item in v["transfers"].as_array().into_iter().flatten() {
                            text.push_str(&format!(
                                "\n{} · {}",
                                item["recipient"],
                                if item["accepted"] == true { "Accepted" } else { "Pending" }
                            ));
                        }
                        text
                    }
                    _ => serde_json::to_string_pretty(&v).unwrap_or_default(),
                };
            }
        }
        cx.notify();
    }
    pub(in crate::ui) fn render_handoff_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let d = self.handoffs.dialog.as_ref()?;
        let (target, s) = self.control_session(&d.pane).ok()?;
        if s.uuid != d.pane || !self.intelligence_options(&target.workspace).handoff {
            return None;
        }
        let mut panel = dialog_panel(620.)
            .id("handoff-scroll")
            .overflow_y_scroll()
            .child(dialog_header(
                "Handoff",
                &format!(
                    "{} · {} · {}",
                    self.state.workspace(&target.workspace)?.name,
                    self.tree_label(target),
                    s.account.as_deref().unwrap_or("Agent")
                ),
            ))
            .child(
                div().flex().flex_wrap().gap_2().children(
                    [
                        ("checkpoint", "Create checkpoint"),
                        ("list", "Resume task…"),
                        ("history", "View history"),
                        ("status", "Status"),
                        ("complete", "Mark as completed"),
                    ]
                    .into_iter()
                    .map(|(action, label)| {
                        outlined(action, label)
                            .on_click(cx.listener(move |this, _, _, cx| this.run_dialog(action, json!({}), cx)))
                    }),
                ),
            );
        if !d.message.is_empty() {
            panel = panel.child(div().text_sm().child(d.message.clone()));
        }
        if let Some(id) = d.confirm.clone() {
            panel = panel.child(primary("confirm-changed", "Resume despite Git changes").on_click(
                cx.listener(move |this, _, _, cx| this.run_dialog("resume", json!({"id":id,"confirm":true}), cx)),
            ));
        }
        for (i, v) in d.rows.iter().enumerate() {
            let mut row = div()
                .flex()
                .flex_col()
                .gap_1()
                .border_t_1()
                .border_color(theme::edge())
                .pt_2()
                .child(div().text_sm().child(format!(
                    "{} · #{} · {} · {}",
                    v["name"].as_str().unwrap_or_default(),
                    v["checkpoint"],
                    v["account"].as_str().unwrap_or_default(),
                    v["status"].as_str().unwrap_or_default()
                )))
                .child(div().text_xs().text_color(theme::fg_muted()).child(format!(
                    "{} · {}",
                    crate::intelligence::date(v["created_at"].as_i64().unwrap_or(0)),
                    v["handoff_id"].as_str().unwrap_or_default()
                )));
            let mut actions = div().flex().flex_wrap().gap_2();
            for action in ["resume", "get", "verify", "diff", "archive"] {
                if action == "resume" && (d.mode != "list" || v["status"] != "in_progress") {
                    continue;
                }
                if action == "archive" && v["archived"] == true {
                    continue;
                }
                let id = v["handoff_id"].clone();
                actions = actions.child(
                    outlined(
                        (action, i),
                        match action {
                            "resume" => "Resume",
                            "get" => "Preview",
                            "verify" => "Verify",
                            "diff" => "Changes",
                            _ => "Archive",
                        },
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.run_dialog(action, json!({"id":id}), cx))),
                );
            }
            row = row.child(actions);
            panel = panel.child(row);
        }
        if self.state.settings.agent_control {
            panel = panel.child(div().text_sm().child("Continue with a new agent")).child(
                div().flex().flex_wrap().gap_2().children(self.state.profiles.iter().enumerate().map(|(i, p)| {
                    let id = p.id.clone();
                    outlined(("transfer-to", i), p.label()).on_click(
                        cx.listener(move |this, _, _, cx| this.run_dialog("transfer", json!({"profile":id}), cx)),
                    )
                })),
            );
            let others = self
                .panes
                .get(target)?
                .sessions
                .iter()
                .filter(|o| {
                    o.uuid != d.pane
                        && o.provider.is_some()
                        && !o.offline
                        && o.chat.as_ref().is_some_and(|c| c.log.items.is_empty())
                })
                .collect::<Vec<_>>();
            if !others.is_empty() {
                panel = panel.child(div().text_sm().child("Send to an empty pane in this worktree")).child(
                    div().flex().flex_wrap().gap_2().children(others.into_iter().map(|o| {
                        let id = o.uuid.clone();
                        outlined(
                            ("send-to", o.id),
                            format!(
                                "{} · {}",
                                o.account.as_deref().unwrap_or("Agent"),
                                crate::intelligence::clip(&id, 8)
                            ),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.run_dialog("send", json!({"id":id}), cx)))
                    })),
                );
            }
        }
        panel = panel
            .child(button("close-handoffs", "Close").on_click(cx.listener(|this, _, w, cx| this.close_handoffs(w, cx))))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        Some(
            div()
                .id("handoff-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .p_3()
                .bg(theme::backdrop())
                .occlude()
                .track_focus(&d.focus)
                .on_key_down(cx.listener(|this, e: &KeyDownEvent, w, cx| {
                    if e.keystroke.key == "escape" {
                        this.close_handoffs(w, cx);
                    }
                    cx.stop_propagation();
                }))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, w, cx| this.close_handoffs(w, cx)))
                .child(panel)
                .into_any_element(),
        )
    }
}
