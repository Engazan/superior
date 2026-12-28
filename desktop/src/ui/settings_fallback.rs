//! Settings → Agents → Usage limit: the rule that moves the work of an
//! agent at its usage limit to the next account of a list.

use super::settings_kit::{group, setting};
use super::widgets::{button, toggle, Tooltip};
use super::Superior;
use crate::icons::provider_icon;
use crate::limit_fallback::LimitFallback;
use crate::state::AgentProfile;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight};

impl Superior {
    fn edit_fallback(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut LimitFallback)) {
        change(&mut self.state.settings.limit_fallback);
        self.apply_settings(cx);
    }

    /// One account of the list: its place, its name, and the order buttons.
    fn fallback_row(&self, ix: usize, count: usize, p: &AgentProfile, cx: &mut Context<Self>) -> AnyElement {
        let (up, down, out) = (p.id.clone(), p.id.clone(), p.id.clone());
        div()
            .flex()
            .items_center()
            .gap_2()
            .px_4()
            .py_2()
            .child(div().flex_none().w(px(18.0)).text_xs().text_color(theme::fg_muted()).child(format!("{}.", ix + 1)))
            .child(provider_icon(p.provider, 14.0))
            .child(div().flex_1().min_w_0().truncate().text_sm().child(p.label()))
            .children(self.usage_badges(&p.id))
            .child(
                button(gpui::ElementId::Name(format!("fallback-up-{}", p.id).into()), "↑")
                    .when(ix == 0, |el| el.opacity(0.4))
                    .tooltip(Tooltip::text("Try this account earlier."))
                    .on_click(cx.listener(move |this, _, _, cx| this.edit_fallback(cx, |r| r.shift(&up, true)))),
            )
            .child(
                button(gpui::ElementId::Name(format!("fallback-down-{}", p.id).into()), "↓")
                    .when(ix + 1 == count, |el| el.opacity(0.4))
                    .tooltip(Tooltip::text("Try this account later."))
                    .on_click(cx.listener(move |this, _, _, cx| this.edit_fallback(cx, |r| r.shift(&down, false)))),
            )
            .child(
                button(gpui::ElementId::Name(format!("fallback-remove-{}", p.id).into()), "Remove")
                    .on_click(cx.listener(move |this, _, _, cx| this.edit_fallback(cx, |r| r.toggle(&out)))),
            )
            .into_any_element()
    }

    /// The ordered list, and a chip for each account that is not in it.
    fn fallback_accounts(&self, cx: &mut Context<Self>) -> AnyElement {
        let rule = &self.state.settings.limit_fallback;
        let listed: Vec<&AgentProfile> =
            rule.accounts.iter().filter_map(|id| self.state.profiles.iter().find(|p| &p.id == id)).collect();
        let others: Vec<&AgentProfile> = self.state.profiles.iter().filter(|p| !rule.accounts.contains(&p.id)).collect();
        let rows: Vec<AnyElement> = listed.iter().enumerate().map(|(ix, p)| self.fallback_row(ix, listed.len(), p, cx)).collect();
        let empty = listed.is_empty().then(|| {
            div().px_4().py_2().text_xs().text_color(theme::fg_muted()).child("No accounts yet. Add them below in the order to try.")
        });
        let chips = others.into_iter().map(|p| {
            let id = p.id.clone();
            div()
                .id(gpui::ElementId::Name(format!("fallback-add-{}", p.id).into()))
                .flex()
                .items_center()
                .gap_1p5()
                .h(px(26.0))
                .px_2p5()
                .rounded_md()
                .border_1()
                .border_color(theme::edge())
                .text_xs()
                .text_color(theme::fg_dim())
                .cursor_pointer()
                .hover(|s| s.border_color(theme::fg_muted()))
                .child(provider_icon(p.provider, 12.0))
                .child(format!("+ {}", p.label()))
                .on_click(cx.listener(move |this, _, _, cx| this.edit_fallback(cx, |r| r.toggle(&id))))
        });
        div()
            .flex()
            .flex_col()
            .py_2()
            .child(div().px_4().pb_1().text_sm().font_weight(FontWeight::MEDIUM).child("Accounts to try, in this order"))
            .children(empty)
            .children(rows)
            .child(div().flex().flex_wrap().gap_1p5().px_4().pt_2().children(chips))
            .into_any_element()
    }

    pub(super) fn render_fallback_settings(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let rule = self.state.settings.limit_fallback.clone();
        let mut rows = vec![setting(
            "Continue on another account at the usage limit",
            "When an agent stops at its usage limit, Superior starts the next account of the list in the same tab. The new agent gets a handoff file: the task, the messages, the plan, the changed files and the git status. Accounts with no usage left are skipped.",
            toggle("fallback-enabled", rule.enabled).on_click(cx.listener(|this, _, _, cx| this.edit_fallback(cx, |r| r.enabled ^= true))),
        )];
        if rule.enabled {
            rows.push(self.fallback_accounts(cx));
            rows.push(setting(
                "Agents that other agents start",
                "Role agents of the Orchestrator and of superior agent start. Their lead gets the result of the new agent.",
                toggle("fallback-roles", rule.role_agents).on_click(cx.listener(|this, _, _, cx| this.edit_fallback(cx, |r| r.role_agents ^= true))),
            ));
            rows.push(setting(
                "All agents",
                "Also the agents you open yourself. Off: only the agents of Projects (and their roles).",
                toggle("fallback-all", rule.all_agents).on_click(cx.listener(|this, _, _, cx| this.edit_fallback(cx, |r| r.all_agents ^= true))),
            ));
            rows.push(setting(
                "Agents keep notes",
                "New agents get a request to write their plan and decisions to a notes file after each step. The handoff adds the notes. This uses more tokens.",
                toggle("fallback-notes", rule.agent_notes).on_click(cx.listener(|this, _, _, cx| this.edit_fallback(cx, |r| r.agent_notes ^= true))),
            ));
        }
        group(
            "Usage limit",
            Some("A conversation cannot move to another account: the new agent continues from the files and the handoff."),
            rows,
        )
    }
}
