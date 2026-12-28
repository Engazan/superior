//! Command palette (Cmd+K): every command, open terminal, workspace,
//! worktree, new terminal choice and settings page in one searchable list.
//! Type to filter; ↑/↓ move, Enter runs, Esc closes.

use super::settings::SettingsSection;
use super::text_field::TextField;
use super::Superior;
use crate::agents::Launch;
use crate::shortcuts::{self, COMMANDS, TERMINAL_INPUT_COMMANDS};
use crate::state::Target;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, FocusHandle, FontWeight, KeyDownEvent, MouseButton, ScrollHandle, Window};

/// Most rows the list shows.
const MAX_ROWS: usize = 200;

pub struct Palette {
    pub selected: usize,
    pub focus: FocusHandle,
    pub query: TextField,
    pub scroll: ScrollHandle,
}

#[derive(Clone)]
enum Run {
    Command(&'static str),
    Target(Target),
    Terminal(Target, u64),
    Launch(Launch),
    SearchHistory(String),
    Settings(SettingsSection),
}

struct Item {
    title: String,
    detail: String,
    /// Kind of row, shown on the right ("Workspace", "Terminal"…).
    kind: &'static str,
    key: String,
    run: Run,
}

/// How well `query` fits a row: lower is better; `None` hides the row.
/// Every word of the query must be in the row; a title that starts with
/// the query comes first.
pub(super) fn rank(query: &str, title: &str, rest: &str) -> Option<u8> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Some(2);
    }
    let title = title.to_lowercase();
    let all = format!("{title} {}", rest.to_lowercase());
    if !query.split_whitespace().all(|word| all.contains(word)) {
        return None;
    }
    Some(if title.starts_with(&query) {
        0
    } else if title.contains(&query) {
        1
    } else {
        2
    })
}

/// Commands that only make sense with the keys (they act on a terminal's input).
fn listed(id: &str) -> bool {
    !TERMINAL_INPUT_COMMANDS.contains(&id) && id != "command-palette" && !id.starts_with("tab-")
}

impl Superior {
    fn palette_items(&self, cx: &gpui::App) -> Vec<Item> {
        let mut out = Vec::new();
        for c in COMMANDS.iter().filter(|c| listed(c.id)) {
            out.push(Item { title: c.label.to_string(), detail: String::new(), kind: c.group, key: self.key_hint(c.id), run: Run::Command(c.id) });
        }
        for (target, panes) in &self.panes {
            let place = self.place_name(target);
            for s in &panes.sessions {
                let raw = s.term.read(cx).title.clone();
                let (title, _) = s.titles(&raw);
                out.push(Item { title: title.to_string(), detail: place.clone(), kind: "Terminal", key: String::new(), run: Run::Terminal(target.clone(), s.id) });
            }
        }
        for ws in self.state.visible_workspaces() {
            let path = super::sidebar::tilde(&ws.path);
            out.push(Item { title: ws.name.clone(), detail: path, kind: "Workspace", key: String::new(), run: Run::Target(Target { workspace: ws.id.clone(), worktree: None }) });
            for wt in &ws.worktrees {
                let target = Target { workspace: ws.id.clone(), worktree: Some(wt.id.clone()) };
                out.push(Item { title: wt.branch.clone(), detail: ws.name.clone(), kind: "Worktree", key: String::new(), run: Run::Target(target) });
            }
        }
        if self.state.active_target().is_some() {
            for choice in self.choices() {
                out.push(Item { title: format!("New {}", choice.title), detail: choice.detail, kind: "New terminal", key: String::new(), run: Run::Launch(choice.launch) });
            }
        }
        for ws in self.state.visible_workspaces() {
            if self.intelligence_options(&ws.id).since.is_some() {
                out.push(Item { title: format!("Session Search: {}", ws.name), detail: "Search indexed conversations".into(), kind: "History", key: String::new(), run: Run::SearchHistory(ws.id) });
            }
        }
        for section in SettingsSection::ALL {
            out.push(Item { title: format!("Settings: {}", section.label()), detail: section.note().to_string(), kind: "Settings", key: String::new(), run: Run::Settings(section) });
        }
        out
    }

    /// "web / feat-login": the workspace and its worktree branch.
    fn place_name(&self, target: &Target) -> String {
        let Some(ws) = self.state.workspace(&target.workspace) else { return String::new() };
        match &target.worktree {
            None => ws.name.clone(),
            Some(id) => ws.worktrees.iter().find(|w| &w.id == id).map_or(ws.name.clone(), |w| format!("{} / {}", ws.name, w.branch)),
        }
    }

    fn filtered_palette(&self, cx: &gpui::App) -> Vec<Item> {
        let query = self.palette.as_ref().map(|p| p.query.text.clone()).unwrap_or_default();
        let mut items: Vec<(u8, usize, Item)> = self
            .palette_items(cx)
            .into_iter()
            .enumerate()
            .filter_map(|(ix, item)| rank(&query, &item.title, &format!("{} {}", item.detail, item.kind)).map(|r| (r, ix, item)))
            .collect();
        // Best match first; the list order stays within one rank.
        items.sort_by_key(|(r, ix, _)| (*r, *ix));
        items.into_iter().take(MAX_ROWS).map(|(_, _, item)| item).collect()
    }

    pub fn toggle_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.is_some() {
            return self.close_palette(window, cx);
        }
        self.launcher = None;
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.palette = Some(Palette { selected: 0, focus, query: TextField::default(), scroll: ScrollHandle::new() });
        cx.notify();
    }

    pub fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    fn run_palette(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.filtered_palette(cx).into_iter().nth(index) else { return };
        self.close_palette(window, cx);
        match item.run {
            // The same action as the command's keys, sent to the focused element.
            Run::Command(id) => {
                if let Some(action) = shortcuts::action(id) {
                    window.defer(cx, move |window, cx| window.dispatch_action(action, cx));
                }
            }
            Run::Target(target) => self.select_target(&target, window, cx),
            Run::Terminal(target, id) => self.focus_pane(&target, id, window, cx),
            Run::Launch(launch) => self.launch(launch, window, cx),
            Run::SearchHistory(id) => {
                self.open_intelligence(&id, "history", cx);
                self.show_settings(SettingsSection::Intelligence, window, cx);
            }
            Run::Settings(section) => self.show_settings(section, window, cx),
        }
        cx.notify();
    }

    fn palette_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.filtered_palette(cx).len();
        let Some(palette) = self.palette.as_mut() else { return };
        let k = &event.keystroke;
        match k.key.as_str() {
            "escape" if !palette.query.text.is_empty() => {
                palette.query.text.clear();
                palette.selected = 0;
            }
            "escape" => return self.close_palette(window, cx),
            "up" if count > 0 => palette.selected = (palette.selected + count - 1) % count,
            "down" | "tab" if count > 0 => palette.selected = (palette.selected + 1) % count,
            "enter" => {
                let ix = palette.selected;
                return self.run_palette(ix, window, cx);
            }
            _ => {
                if !palette.query.key(k, cx) {
                    return;
                }
                palette.selected = 0;
            }
        }
        palette.scroll.scroll_to_item(palette.selected);
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn render_palette(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let items = self.filtered_palette(cx);
        let palette = self.palette.as_ref()?;
        let selected = palette.selected.min(items.len().saturating_sub(1));
        let rows: Vec<AnyElement> = items
            .iter()
            .enumerate()
            .map(|(ix, item)| {
                let is_selected = ix == selected;
                div()
                    .id(("palette-row", ix))
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .px_3()
                    .py_1p5()
                    .rounded_md()
                    .cursor_pointer()
                    .when(is_selected, |el| el.bg(theme::accent_bg()))
                    .when(!is_selected, |el| el.hover(|s| s.bg(theme::hover())))
                    .on_click(cx.listener(move |this, _, window, cx| this.run_palette(ix, window, cx)))
                    .child(div().flex_none().max_w(px(300.0)).truncate().font_weight(FontWeight::MEDIUM).child(item.title.clone()))
                    .child(div().flex_1().min_w_0().truncate().text_xs().text_color(theme::fg_muted()).child(item.detail.clone()))
                    .when(!item.key.is_empty(), |el| {
                        el.child(div().flex_none().px_1p5().rounded_sm().border_1().border_color(theme::edge()).text_xs().font_family(theme::mono()).text_color(theme::fg_dim()).child(item.key.clone()))
                    })
                    .child(div().flex_none().w(px(92.0)).text_right().text_xs().text_color(theme::fg_muted()).child(item.kind))
                    .into_any_element()
            })
            .collect();
        let empty = items.is_empty();
        let panel = div()
            .id("palette")
            .w(px(640.0))
            .max_h(px(520.0))
            .flex()
            .flex_col()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::edge())
            .rounded_xl()
            .shadow_lg()
            .overflow_hidden()
            .track_focus(&palette.focus)
            .on_key_down(cx.listener(Self::palette_key))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .px_4()
                    .py_3()
                    .border_b_1()
                    .border_color(theme::edge())
                    .child(palette.query.render_field("Search commands, terminals, workspaces, settings…", true)),
            )
            .child(
                div()
                    .id("palette-list")
                    .track_scroll(&palette.scroll)
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .p_1()
                    .overflow_y_scroll()
                    .children(rows)
                    .when(empty, |el| el.child(div().p_4().text_color(theme::fg_muted()).child("Nothing matches."))),
            )
            .child(
                div()
                    .flex()
                    .gap_3()
                    .px_4()
                    .py_2()
                    .border_t_1()
                    .border_color(theme::edge())
                    .bg(theme::bar())
                    .text_xs()
                    .text_color(theme::fg_muted())
                    .child("↑↓ move")
                    .child("Enter run")
                    .child("Esc close"),
            );
        Some(
            div()
                .id("palette-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .justify_center()
                .pt(px(96.0))
                .bg(theme::backdrop())
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.close_palette(window, cx)))
                .child(panel)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_title_starts_first_and_needs_every_word() {
        assert_eq!(rank("", "New tab", ""), Some(2));
        assert_eq!(rank("new", "New tab", "Tabs"), Some(0));
        assert_eq!(rank("tab", "New tab", "Tabs"), Some(1));
        assert_eq!(rank("tabs new", "New tab", "Tabs"), Some(2));
        assert_eq!(rank("git push", "Push", "Git"), Some(2));
        assert_eq!(rank("pull", "Push", "Git"), None);
        assert_eq!(rank("  PUSH ", "Push", "Git"), Some(0));
    }

    #[test]
    fn terminal_input_commands_are_not_listed() {
        assert!(!listed("copy") && !listed("paste") && !listed("command-palette") && !listed("tab-3"));
        assert!(listed("new-worktree") && listed("mode-git"));
    }
}
