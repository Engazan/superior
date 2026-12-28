//! Messages of the chat layer: user bubbles, assistant replies as Markdown
//! blocks, and runs of tool calls in one card that can expand. All text
//! lines take part in the chat selection.

use super::chat_markdown::{blocks, inline_markdown, Block};
use super::chat_select::{marked_runs, Fonts, Selection, Tone};
use super::Superior;
use crate::chat::{ChatItem, ChatKind};
use crate::output_links::OutputLink;
use crate::state::Target;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, ClipboardItem, Context, Div, FontWeight, InteractiveText, WeakEntity};
use gpui_component::ActiveTheme;
use std::ops::Range;

/// What the Markdown of one frame renders with.
struct Md<'a> {
    sel: &'a mut Selection,
    fonts: &'a Fonts,
    target: &'a Target,
    view: &'a WeakEntity<Superior>,
}

impl Md<'_> {
    /// One line of inline Markdown; links open on click.
    fn inline(&mut self, line: &str, tone: Tone) -> AnyElement {
        let (text, marks, links) = inline_markdown(line);
        let ranges: Vec<Range<usize>> = links.iter().map(|(r, _)| r.clone()).collect();
        let runs = marked_runs(&text, &marks, &ranges, tone, self.fonts);
        let (index, styled) = self.sel.line(text, runs);
        if links.is_empty() {
            return styled.into_any_element();
        }
        let destinations: Vec<OutputLink> = links.into_iter().map(|(_, link)| link).collect();
        let (target, view) = (self.target.clone(), self.view.clone());
        InteractiveText::new(("chat-line", index), styled)
            .on_click(ranges, move |ix, window, cx| {
                let _ = view.update(cx, |this, cx| this.open_output_link(&target, &destinations[ix], window, cx));
            })
            .into_any_element()
    }

    /// One line as it is, without Markdown.
    fn plain(&mut self, text: &str, tone: Tone) -> AnyElement {
        let runs = marked_runs(text, &[], &[], tone, self.fonts);
        self.sel.line(text.to_string(), runs).1.into_any_element()
    }

    fn blocks(&mut self, list: &[Block]) -> Vec<AnyElement> {
        list.iter().map(|b| self.block(b)).collect()
    }

    fn block(&mut self, block: &Block) -> AnyElement {
        let plain = Tone::plain();
        match block {
            Block::Heading(level, text) => div()
                .pt(px(if *level <= 2 { 8.0 } else { 4.0 }))
                .when(*level == 1, |el| el.text_lg())
                .when(*level == 2, |el| el.text_base())
                .child(self.inline(text, Tone { bold: true, ..plain }))
                .into_any_element(),
            Block::Para(text) => div().child(self.inline(text, plain)).into_any_element(),
            Block::Item(level, marker, text) => div()
                .flex()
                .gap_2()
                .pl(px(*level as f32 * 18.0))
                .child(div().flex_none().min_w(px(14.0)).text_color(theme::fg_muted()).child(marker.clone()))
                .child(div().flex_1().min_w_0().child(self.inline(text, plain)))
                .into_any_element(),
            Block::Quote(text) => div()
                .border_l_2()
                .border_color(theme::edge())
                .pl_3()
                .child(self.inline(text, Tone { color: theme::fg_dim(), ..plain }))
                .into_any_element(),
            Block::Rule => div().my_1().h(px(1.0)).bg(theme::edge()).into_any_element(),
            Block::Gap => div().h(px(2.0)).into_any_element(),
            Block::Code(lang, lines) => self.code(lang, lines),
            Block::Table(rows) => self.table(rows),
            Block::Insight(inner) => div()
                .flex()
                .flex_col()
                .gap_1()
                .px_3p5()
                .py_2p5()
                .rounded_lg()
                .bg(theme::accent_bg())
                .border_l_2()
                .border_color(theme::accent())
                .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(theme::accent()).child("★ Insight"))
                .children(self.blocks(inner))
                .into_any_element(),
        }
    }

    /// A code block in a card with its language and a Copy button.
    fn code(&mut self, lang: &str, lines: &[String]) -> AnyElement {
        let key = self.sel.next_line();
        let all = lines.join("\n");
        let tone = Tone { mono: true, ..Tone::plain() };
        let body: Vec<AnyElement> = lines
            .iter()
            .map(|l| div().whitespace_nowrap().child(self.plain(if l.is_empty() { " " } else { l }, tone)).into_any_element())
            .collect();
        div()
            .flex()
            .flex_col()
            .rounded_lg()
            .border_1()
            .border_color(theme::edge())
            .bg(theme::bar())
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_1()
                    .border_b_1()
                    .border_color(theme::edge())
                    .text_xs()
                    .text_color(theme::fg_muted())
                    .child(if lang.is_empty() { "code".to_string() } else { lang.to_string() })
                    .child(
                        div()
                            .id(("chat-code-copy", key))
                            .px_1p5()
                            .rounded_sm()
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::hover()).text_color(theme::fg()))
                            .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(all.clone())))
                            .child("Copy"),
                    ),
            )
            .child(div().id(("chat-code", key)).px_3().py_2().text_xs().overflow_x_scroll().children(body))
            .into_any_element()
    }

    /// A table with a header row and a border around each cell.
    fn table(&mut self, rows: &[Vec<String>]) -> AnyElement {
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        let mut out = div().flex().flex_col().rounded_lg().border_1().border_color(theme::edge()).overflow_hidden();
        for (i, row) in rows.iter().enumerate() {
            let tone = Tone { bold: i == 0, ..Tone::plain() };
            let cells: Vec<AnyElement> = (0..columns)
                .map(|c| {
                    let text = row.get(c).map_or("", String::as_str);
                    div()
                        .flex_1()
                        .min_w_0()
                        .px_2p5()
                        .py_1p5()
                        .when(c > 0, |el| el.border_l_1().border_color(theme::edge()))
                        .child(self.inline(text, tone))
                        .into_any_element()
                })
                .collect();
            out = out.child(
                div()
                    .flex()
                    .when(i > 0, |el| el.border_t_1().border_color(theme::edge()))
                    .when(i == 0, |el| el.bg(theme::bar()))
                    .children(cells),
            );
        }
        out.into_any_element()
    }
}

/// Tool rows a collapsed group shows: the latest ones.
const GROUP_TAIL: usize = 3;

/// "Ran 9 commands · edited 2 files": the actions of a group, by verb.
fn group_summary(tools: &[&ChatItem]) -> String {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for t in tools {
        match counts.iter_mut().find(|(verb, _)| *verb == t.title) {
            Some((_, n)) => *n += 1,
            None => counts.push((t.title.as_str(), 1)),
        }
    }
    let plural = |n: usize, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
    counts
        .into_iter()
        .enumerate()
        .map(|(ix, (verb, n))| {
            let what = match verb {
                "Ran" => plural(n, "command", "commands"),
                "Edited" | "Created" | "Deleted" | "Wrote" | "Read" => plural(n, "file", "files"),
                _ if n == 1 => String::new(),
                _ => format!("{n}×"),
            };
            let verb = if ix == 0 { verb.to_string() } else { verb.to_lowercase() };
            format!("{verb} {what}").trim().to_string()
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

fn user_bubble(item: &ChatItem, md: &mut Md) -> AnyElement {
    let lines: Vec<AnyElement> =
        item.text.lines().map(|l| md.plain(if l.is_empty() { " " } else { l }, Tone::plain())).collect();
    div()
        .flex()
        .justify_end()
        .child(div().max_w(gpui::relative(0.8)).px_4().py_2p5().rounded_2xl().bg(theme::accent_bg()).children(lines))
        .into_any_element()
}

fn assistant_text(item: &ChatItem, md: &mut Md) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .w_full()
        .line_height(gpui::relative(1.55))
        .text_color(theme::fg())
        .children(md.blocks(&blocks(&item.text)))
        .into_any_element()
}

/// The time of a reply: "14:05" today, "Dec 23, 14:05" on another day.
fn clock(ms: i64, now: i64) -> Option<String> {
    let zone = jiff::tz::TimeZone::system();
    let at = jiff::Timestamp::from_millisecond(ms).ok()?.to_zoned_datetime(zone.clone());
    let today = jiff::Timestamp::from_millisecond(now).ok()?.to_zoned_datetime(zone);
    let format = if at.date() == today.date() { "%H:%M" } else { "%b %-d, %H:%M" };
    Some(at.strftime(format).to_string())
}

/// The line above an agent's reply: its icon and name, and the time.
fn agent_header(agent: Option<(crate::agents::Provider, String)>, time: Option<i64>) -> AnyElement {
    let (icon, name) = match agent {
        Some((provider, name)) => (Some(crate::icons::provider_icon(provider, 14.0)), name),
        None => (None, "Agent".to_string()),
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .pt_1()
        .text_sm()
        .children(icon)
        .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).text_color(theme::fg_dim()).child(name))
        .children(time.and_then(|t| clock(t, crate::usage::now_ms())).map(|t| div().flex_none().text_xs().text_color(theme::fg_muted()).child(t)))
        .into_any_element()
}

fn tool_row(item: &ChatItem) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .min_w_0()
        .text_xs()
        .child(div().flex_none().w(px(54.0)).text_color(theme::fg_muted()).child(item.title.clone()))
        .child(div().flex_1().min_w_0().truncate().font_family(theme::mono()).text_color(theme::fg_dim()).child(item.text.clone()))
}

impl Superior {
    /// Messages, with each run of tool calls in one card that can expand.
    pub(super) fn render_chat_items(&self, target: &Target, id: u64, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(session) = self.panes.get(target).and_then(|p| p.session(id)) else { return Vec::new() };
        let Some(chat) = session.chat.as_ref() else { return Vec::new() };
        let agent = match &session.launch {
            crate::agents::Launch::Agent(profile) => Some((profile.provider, profile.label())),
            _ => None,
        };
        let fonts = Fonts { base: gpui::font(cx.theme().font_family.clone()), mono: gpui::font(theme::mono()) };
        let view = cx.weak_entity();
        let mut sel = chat.selection.borrow_mut();
        sel.begin();
        let mut md = Md { sel: &mut sel, fonts: &fonts, target, view: &view };
        let items = &chat.log.items;
        let mut out = Vec::new();
        let mut ix = 0;
        while ix < items.len() {
            let item = &items[ix];
            // A reply starts after the user's message; its time is when it ended.
            if item.kind != ChatKind::User && (ix == 0 || items[ix - 1].kind == ChatKind::User) {
                let end = items[ix..].iter().position(|i| i.kind == ChatKind::User).map_or(items.len(), |n| ix + n);
                let time = items[ix..end].iter().rev().find_map(|i| i.time);
                out.push(agent_header(agent.clone(), time));
            }
            match item.kind {
                ChatKind::User => out.push(user_bubble(item, &mut md)),
                ChatKind::Assistant => out.push(assistant_text(item, &mut md)),
                ChatKind::Tool => {
                    let start = ix;
                    while ix + 1 < items.len() && items[ix + 1].kind == ChatKind::Tool {
                        ix += 1;
                    }
                    let tools: Vec<&ChatItem> = items[start..=ix].iter().collect();
                    out.push(self.tool_group(target, id, start, &tools, chat.expanded.contains(&start), cx));
                }
            }
            if chat.reveal.get() == Some(ix) {
                let scroll = chat.scroll.clone();
                let reveal = chat.reveal.clone();
                if let Some(message) = out.pop() {
                    out.push(div().w_full().child(message).on_children_prepainted(move |bounds, window, _| {
                        if let Some(row) = bounds.first().filter(|_| reveal.take().is_some()) {
                            let mut offset = scroll.offset();
                            offset.y += scroll.bounds().origin.y - row.origin.y + px(24.0);
                            scroll.set_offset(offset);
                            window.refresh();
                        }
                    }).into_any_element());
                }
            }
            ix += 1;
        }
        out
    }

    fn tool_group(&self, target: &Target, id: u64, start: usize, tools: &[&ChatItem], expanded: bool, cx: &mut Context<Self>) -> AnyElement {
        let hidden = tools.len().saturating_sub(GROUP_TAIL);
        let shown: &[&ChatItem] = if expanded { tools } else { &tools[hidden..] };
        let toggle_target = target.clone();
        let header = div()
            .id(("chat-tools", start))
            .flex()
            .items_center()
            .gap_2()
            .text_xs()
            .text_color(theme::fg_dim())
            .when(hidden > 0, |el| {
                el.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                    let chat = this.panes.get_mut(&toggle_target).and_then(|p| p.sessions.iter_mut().find(|s| s.id == id)).and_then(|s| s.chat.as_mut());
                    if let Some(chat) = chat {
                        if !chat.expanded.remove(&start) {
                            chat.expanded.insert(start);
                        }
                        cx.notify();
                    }
                }))
            })
            .child(crate::icons::terminal_icon(12.0))
            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(group_summary(tools)))
            .when(hidden > 0, |el| {
                el.child(div().flex_none().text_color(theme::accent()).child(if expanded { "Show less".to_string() } else { format!("Show all {}", tools.len()) }))
            });
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .px_3()
            .py_2()
            .rounded_lg()
            .border_1()
            .border_color(theme::edge())
            .bg(theme::panel())
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .ml(px(5.0))
                    .pl_3()
                    .border_l_1()
                    .border_color(theme::edge())
                    .children(shown.iter().map(|t| tool_row(t))),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::clock;

    #[test]
    fn reply_times_show_the_day_only_when_it_is_not_today() {
        let now = jiff::Timestamp::now().as_millisecond();
        let today = clock(now, now).unwrap();
        assert_eq!(today.len(), 5, "{today}");
        assert_eq!(&today[2..3], ":");
        let earlier = clock(now - 3 * 86_400_000, now).unwrap();
        assert!(earlier.contains(", ") && earlier.len() > 8, "{earlier}");
        assert_eq!(clock(i64::MAX, now), None);
    }
}
