//! Chat layer of an agent pane. The chat follows the agent's session log;
//! the composer types into the same terminal, so both layers stay in step
//! and switching between them is instant.

use super::chat_select::{self, SharedSelection};
use super::text_field::TextField;
use super::Superior;
use crate::chat::ChatLog;
use crate::state::Target;
use crate::terminal::Activity;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, FocusHandle, FontWeight, KeyDownEvent, MouseButton, MouseDownEvent, ScrollHandle, Window};
use std::path::PathBuf;

pub struct ChatPane {
    pub log: ChatLog,
    /// Files to send with the next message (dropped or pasted images).
    pub attachments: Vec<PathBuf>,
    pub composer: TextField,
    pub focus: FocusHandle,
    pub scroll: ScrollHandle,
    /// Message to reveal on the first frame after a history search.
    pub reveal: std::rc::Rc<std::cell::Cell<Option<usize>>>,
    /// Tool groups shown in full, by the index of their first item.
    pub expanded: std::collections::HashSet<usize>,
    /// Text selected in the messages.
    pub selection: SharedSelection,
}

impl ChatPane {
    pub fn new(log: ChatLog, cx: &mut Context<Superior>) -> Self {
        Self { log, attachments: Vec::new(), composer: TextField::multiline(), focus: cx.focus_handle(), scroll: ScrollHandle::new(), reveal: Default::default(), expanded: Default::default(), selection: Default::default() }
    }

    fn near_bottom(&self) -> bool {
        let max = self.scroll.max_offset().y;
        max - (-self.scroll.offset().y) < px(80.0)
    }
}

impl Superior {
    /// Read new log lines of every chat; keep open chats scrolled to the end.
    pub(super) fn poll_chats(&mut self, cx: &mut Context<Self>) {
        let taken: Vec<PathBuf> = self
            .panes
            .values()
            .flat_map(|p| p.sessions.iter().filter_map(|s| s.chat.as_ref().and_then(|c| c.log.path.clone())))
            .collect();
        let mut changed = false;
        let mut sources = Vec::new();
        for (target, panes) in &mut self.panes {
            let since = self.state.settings.intelligence.get(&target.workspace).and_then(|s| s.since);
            for session in &mut panes.sessions {
                if session.offline {
                    continue;
                }
                let showing = session.show_chat;
                let Some(chat) = session.chat.as_mut() else { continue };
                let follow = chat.near_bottom();
                if chat.log.poll(&taken) {
                    if let (Some(since), Some(path), Some(provider)) = (since, &chat.log.path, session.provider) {
                        let account = session.account.as_ref().map(ToString::to_string).unwrap_or_default();
                        sources.push((target.clone(), since, path.clone(), provider, account));
                    }
                    changed |= showing;
                    if showing && follow {
                        chat.scroll.scroll_to_bottom();
                    }
                }
            }
        }
        for (target, since, path, provider, account) in sources {
            let tree = self.tree_label(&target);
            let tree_id = target.worktree.unwrap_or_default();
            let source = crate::intelligence::history::Source { path, provider, account, tree, tree_id };
            self.index_source(&target.workspace, since, source, cx);
        }
        if changed {
            cx.notify();
        }
    }

    /// Switch a pane between its terminal and its chat.
    pub(super) fn toggle_chat(&mut self, target: &Target, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.panes.get_mut(target).and_then(|p| p.sessions.iter_mut().find(|s| s.id == id)) else { return };
        if session.chat.is_none() {
            return;
        }
        session.show_chat ^= true;
        if let Some(chat) = session.chat.as_ref().filter(|_| session.show_chat) {
            chat.scroll.scroll_to_bottom();
            window.focus(&chat.focus, cx);
        } else {
            crate::terminal::focus(&session.term, window, cx);
        }
        self.mark_focused(id, cx);
        self.save_terminals();
        cx.notify();
    }

    fn send_chat(&mut self, target: &Target, id: u64, cx: &mut Context<Self>) {
        let Some(session) = self.panes.get_mut(target).and_then(|p| p.sessions.iter_mut().find(|s| s.id == id)) else { return };
        if session.activity(cx) == Activity::Waiting {
            return;
        }
        let Some(chat) = session.chat.as_mut() else { return };
        let text = chat.composer.text.trim().to_string();
        if text.is_empty() && chat.attachments.is_empty() {
            return;
        }
        chat.composer.text.clear();
        let files = std::mem::take(&mut chat.attachments);
        chat.scroll.scroll_to_bottom();
        let uuid = session.uuid.clone();
        let term = session.term.clone();
        let text = self.project_prompt(&uuid, text);
        term.update(cx, |term, cx| term.submit(&files, &text, cx));
        cx.notify();
    }

    fn attach_files(&mut self, target: &Target, id: u64, paths: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        let Some(chat) = self.panes.get_mut(target).and_then(|p| p.sessions.iter_mut().find(|s| s.id == id)).and_then(|s| s.chat.as_mut()) else { return };
        for path in paths {
            if !chat.attachments.contains(path) {
                chat.attachments.push(path.clone());
            }
        }
        window.focus(&chat.focus, cx);
        cx.notify();
    }

    fn remove_attachment(&mut self, target: &Target, id: u64, ix: usize, cx: &mut Context<Self>) {
        if let Some(chat) = self.panes.get_mut(target).and_then(|p| p.sessions.iter_mut().find(|s| s.id == id)).and_then(|s| s.chat.as_mut()) {
            if ix < chat.attachments.len() {
                chat.attachments.remove(ix);
            }
        }
        cx.notify();
    }

    fn chat_key(&mut self, target: &Target, id: u64, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if k.key == "enter" && !k.modifiers.shift && !k.modifiers.alt {
            cx.stop_propagation();
            return self.send_chat(target, id, cx);
        }
        let Some(session) = self.panes.get_mut(target).and_then(|p| p.sessions.iter_mut().find(|s| s.id == id)) else { return };
        if k.key == "escape" {
            session.term.update(cx, |term, _| term.interrupt());
            cx.stop_propagation();
            return;
        }
        let Some(chat) = session.chat.as_mut() else { return };
        // Cmd+V with an image (no text): attach it as a file.
        if (k.modifiers.platform || k.modifiers.control) && k.key == "v" {
            if let Some(item) = cx.read_from_clipboard().filter(|i| i.text().is_none_or(|t| t.is_empty())) {
                if let Some(path) = crate::attachments::save_clipboard_image(&item) {
                    chat.attachments.push(path);
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
            }
        }
        // Cmd+C copies the text selected in the messages, unless the composer has a selection.
        let command = k.modifiers.platform || (k.modifiers.control && !cfg!(target_os = "macos"));
        if command && k.key == "c" && chat.composer.selection().is_none() && chat.selection.borrow().copy(cx) {
            cx.stop_propagation();
            return;
        }
        // Shift+Enter adds a line; the field treats Enter as a new line.
        if chat.composer.key(k, cx) {
            cx.stop_propagation();
            cx.notify();
        }
    }

    pub(super) fn render_chat(&mut self, target: &Target, id: u64, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let session = self.panes.get(target)?.session(id)?;
        let chat = session.chat.as_ref()?;
        let activity = session.activity(cx);
        let focused = chat.focus.is_focused(window);
        let empty = chat.log.items.is_empty();
        let waiting = chat.log.path.is_none();
        let (key_target, send_target, focus_handle) = (target.clone(), target.clone(), chat.focus.clone());
        let (selection, select_focus) = (chat.selection.clone(), chat.focus.clone());
        let tracked = chat.selection.clone();
        let (scrolled_up, scroll) = (!chat.near_bottom(), chat.scroll.clone());
        let messages = div()
            .id(("chat-messages", id))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&chat.scroll)
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .items_center()
                    .px_5()
                    .py_5()
                    .cursor_text()
                    .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, window, cx| {
                        if selection.borrow_mut().mouse_down(e) {
                            window.focus(&select_focus, cx);
                            window.refresh();
                        }
                    })
                    .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .w_full()
                    .max_w(px(880.0))
                    .when(empty, |el| {
                        el.child(div().py_8().flex().justify_center().text_color(theme::fg_muted()).child(if waiting {
                            "Waiting for the agent's session. Send the first message."
                        } else {
                            "No messages yet."
                        }))
                    })
                    .children(self.render_chat_items(target, id, cx))
                    .when(activity == Activity::Working, |el| {
                        el.child(
                            div().flex().child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .px_2p5()
                                    .py_1()
                                    .rounded_full()
                                    .bg(theme::hover())
                                    .text_xs()
                                    .text_color(theme::fg_dim())
                                    .child(div().size(px(6.0)).rounded_full().bg(theme::status()))
                                    .child("Working…  Esc stops it"),
                            ),
                        )
                    })
                    .when(activity == Activity::Waiting, |el| el.child(div().text_xs().text_color(theme::warn()).child("Switch to the terminal to answer the agent."))),
                    )
                    .child(chat_select::tracker(tracked)),
            );
        let can_send = activity != Activity::Waiting
            && (!chat.composer.text.trim().is_empty() || !chat.attachments.is_empty());
        let chips = chat.attachments.iter().enumerate().map(|(ix, path)| {
            let remove_target = target.clone();
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_1p5()
                .pl_1()
                .pr_1()
                .py_1()
                .rounded_lg()
                .border_1()
                .border_color(theme::edge())
                .bg(theme::bar())
                .text_xs()
                .child(if crate::attachments::is_image(path) {
                    gpui::img(path.clone()).size(px(28.0)).rounded_md().object_fit(gpui::ObjectFit::Cover).into_any_element()
                } else {
                    div().size(px(28.0)).flex().items_center().justify_center().rounded_md().bg(theme::hover()).child("📄").into_any_element()
                })
                .child(div().max_w(px(160.0)).truncate().child(name))
                .child(
                    div()
                        .id(("chat-attachment-remove", ix))
                        .px_1()
                        .rounded_sm()
                        .cursor_pointer()
                        .text_color(theme::fg_muted())
                        .hover(|s| s.bg(theme::hover()).text_color(theme::fg()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.remove_attachment(&remove_target, id, ix, cx);
                        }))
                        .child("×"),
                )
        });
        let has_chips = !chat.attachments.is_empty();
        let composer = div()
            .id(("chat-composer", id))
            .flex_none()
            .px_3()
            .pt_2()
            .pb_3()
            .track_focus(&chat.focus)
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| this.chat_key(&key_target, id, event, cx)))
            .on_click(cx.listener(move |_, _, window, cx| {
                window.focus(&focus_handle, cx);
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .px_3()
                    .pt_2p5()
                    .pb_2()
                    .rounded_xl()
                    .bg(theme::panel())
                    .border_1()
                    .border_color(if focused { theme::accent() } else { theme::edge() })
                    .shadow_sm()
                    .cursor_text()
                    .when(has_chips, |el| el.child(div().flex().flex_wrap().gap_1p5().children(chips)))
                    .child(
                        div()
                            .id(("chat-input", id))
                            .max_h(px(220.0))
                            .overflow_y_scroll()
                            .child(chat.composer.render_lines("Message the agent…", focused)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .text_color(theme::fg_muted())
                                    .child("Enter sends · Shift+Enter new line · drop or paste files and images · Esc stops"),
                            )
                            .child(
                                div()
                                    .id(("chat-send", id))
                                    .flex_none()
                                    .px_3()
                                    .py_1()
                                    .rounded_lg()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .when(can_send, |el| {
                                        el.cursor_pointer().bg(theme::accent()).text_color(gpui::white()).hover(|s| s.opacity(0.9))
                                    })
                                    .when(!can_send, |el| el.bg(theme::hover()).text_color(theme::fg_muted()))
                                    .on_click(cx.listener(move |this, _, _, cx| this.send_chat(&send_target, id, cx)))
                                    .child("Send"),
                            ),
                    ),
            );
        let drop_target = target.clone();
        Some(
            div()
                .id(("chat-pane", id))
                .flex()
                .flex_col()
                .size_full()
                .bg(theme::c(theme::term_bg()))
                .drag_over::<gpui::ExternalPaths>(|s, _, _, _| s.bg(theme::accent_bg()))
                .on_drop(cx.listener(move |this, paths: &gpui::ExternalPaths, window, cx| {
                    this.attach_files(&drop_target, id, paths.paths(), window, cx);
                }))
                .child(
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .child(messages)
                        .when(scrolled_up, |el| el.child(latest_button(id, scroll, cx))),
                )
                .child(composer)
                .into_any_element(),
        )
    }
}

/// Shown when the chat is scrolled up: scrolls to the newest message.
fn latest_button(id: u64, scroll: ScrollHandle, cx: &mut Context<Superior>) -> AnyElement {
    div()
        .absolute()
        .bottom_3()
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(
            div()
                .id(("chat-latest", id))
                .flex()
                .items_center()
                .gap_1p5()
                .pl_2()
                .pr_3()
                .py_1()
                .rounded_full()
                .border_1()
                .border_color(theme::edge())
                .bg(theme::panel())
                .shadow_md()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::fg_dim())
                .cursor_pointer()
                .hover(|s| s.text_color(theme::fg()).bg(theme::hover()))
                .tooltip(super::widgets::Tooltip::text("Scroll to the newest message"))
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.stop_propagation();
                    scroll.scroll_to_bottom();
                    cx.notify();
                }))
                .child(crate::icons::icon("arrow-down", 14.0, theme::fg_dim()))
                .child("Latest"),
        )
        .into_any_element()
}
