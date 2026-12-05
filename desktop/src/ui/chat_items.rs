//! Messages of the chat layer: user bubbles, assistant text with light
//! Markdown, and runs of tool calls in one card that can expand.

use super::Superior;
use crate::chat::{ChatItem, ChatKind};
use crate::output_links::{markdown_link, plain_links, OutputLink};
use crate::state::Target;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, Div, FontWeight, InteractiveText, StyledText, WeakEntity};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Inline {
    Bold,
    Code,
}

/// One line of Markdown as plain text plus `**bold**` and `` `code` `` ranges.
/// Headings become bold lines; `- ` and `* ` list items get a bullet.
fn inline_markdown(
    line: &str,
) -> (
    String,
    Vec<(Range<usize>, Inline)>,
    Vec<(Range<usize>, OutputLink)>,
) {
    let trimmed = line.trim_start();
    let heading = trimmed.starts_with('#') && trimmed.trim_start_matches('#').starts_with(' ');
    let body = if heading {
        trimmed.trim_start_matches('#').trim_start().to_string()
    } else if let Some(item) = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
    {
        format!("{}• {item}", &line[..line.len() - trimmed.len()])
    } else {
        line.to_string()
    };
    let mut text = String::new();
    let mut ranges = Vec::new();
    let mut links = Vec::new();
    let mut rest = body.as_str();
    while !rest.is_empty() {
        let bold = rest.find("**");
        let code = rest.find('`');
        if let Some(at) = rest
            .find('[')
            .filter(|at| bold.into_iter().chain(code).all(|marker| *at < marker))
        {
            text.push_str(&rest[..at]);
            rest = &rest[at..];
            if let Some((label, end, link)) = markdown_link(rest) {
                let start = text.len();
                let label = &rest[label];
                text.push_str(
                    label
                        .strip_prefix('`')
                        .and_then(|label| label.strip_suffix('`'))
                        .unwrap_or(label),
                );
                links.push((start..text.len(), link));
                rest = &rest[end..];
            } else {
                text.push('[');
                rest = &rest[1..];
            }
            continue;
        }
        let (at, marker, kind) = match (bold, code) {
            (Some(b), Some(c)) if c < b => (c, "`", Inline::Code),
            (Some(b), _) => (b, "**", Inline::Bold),
            (None, Some(c)) => (c, "`", Inline::Code),
            (None, None) => break,
        };
        let after = &rest[at + marker.len()..];
        let Some(end) = after.find(marker).filter(|e| *e > 0) else {
            break;
        };
        text.push_str(&rest[..at]);
        let start = text.len();
        text.push_str(&after[..end]);
        ranges.push((start..text.len(), kind));
        if kind == Inline::Code {
            if let Some(link) = OutputLink::parse(&after[..end], false) {
                links.push((start..text.len(), link));
            }
        }
        rest = &after[end + marker.len()..];
    }
    text.push_str(rest);
    if heading && !text.is_empty() {
        ranges.retain(|(_, k)| *k == Inline::Code);
        ranges.insert(0, (0..text.len(), Inline::Bold));
    }
    let plain = plain_links(&text)
        .filter(|(range, _)| {
            !links
                .iter()
                .any(|(other, _)| range.start < other.end && range.end > other.start)
        })
        .collect::<Vec<_>>();
    links.extend(plain);
    (text, ranges, links)
}

fn markdown_line(
    line: &str,
    index: usize,
    target: &Target,
    view: &WeakEntity<Superior>,
) -> AnyElement {
    let (text, ranges, links) = inline_markdown(line);
    // StyledText needs disjoint ranges. Keep both styles where a link is also code or bold.
    let mut boundaries: Vec<_> = ranges
        .iter()
        .map(|(range, _)| range)
        .chain(links.iter().map(|(range, _)| range))
        .flat_map(|range| [range.start, range.end])
        .collect();
    boundaries.sort_unstable();
    boundaries.dedup();
    let styles = boundaries.windows(2).map(|bounds| {
        let start = bounds[0];
        let bold = ranges
            .iter()
            .any(|(range, kind)| *kind == Inline::Bold && range.contains(&start));
        let code = ranges
            .iter()
            .any(|(range, kind)| *kind == Inline::Code && range.contains(&start));
        let link = links.iter().any(|(range, _)| range.contains(&start));
        (
            start..bounds[1],
            gpui::HighlightStyle {
                font_weight: bold.then_some(FontWeight::SEMIBOLD),
                background_color: code.then(theme::hover),
                color: (code || link).then(theme::accent),
                underline: link.then(|| gpui::UnderlineStyle {
                    thickness: px(1.0),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
    });
    let styled = StyledText::new(text).with_highlights(styles);
    if links.is_empty() {
        return styled.into_any_element();
    }
    let (ranges, destinations): (Vec<_>, Vec<_>) = links.into_iter().unzip();
    let target = target.clone();
    let view = view.clone();
    InteractiveText::new(("assistant-line", index), styled)
        .on_click(ranges, move |index, window, cx| {
            let _ = view.update(cx, |this, cx| {
                this.open_output_link(&target, &destinations[index], window, cx)
            });
        })
        .into_any_element()
}

/// Assistant text: fenced code blocks in the monospace font, the rest as lines.
fn assistant_body(text: &str, target: &Target, view: &WeakEntity<Superior>) -> Div {
    let mut out = div().flex().flex_col().gap_0p5();
    let mut code: Option<Vec<String>> = None;
    for (index, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            match code.take() {
                Some(lines) => {
                    out = out.child(
                        div()
                            .my_1()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .bg(theme::bar())
                            .font_family(theme::mono())
                            .text_xs()
                            .children(lines.into_iter().map(|l| {
                                div().child(if l.is_empty() { " ".to_string() } else { l })
                            })),
                    );
                }
                None => code = Some(Vec::new()),
            }
            continue;
        }
        match code.as_mut() {
            Some(lines) => lines.push(line.to_string()),
            None if line.trim().is_empty() => out = out.child(div().h(px(6.0))),
            None => out = out.child(div().child(markdown_line(line, index, target, view))),
        }
    }
    if let Some(lines) = code {
        out = out.child(
            div()
                .font_family(theme::mono())
                .text_xs()
                .children(lines.into_iter().map(|l| div().child(l))),
        );
    }
    out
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

fn user_bubble(item: &ChatItem) -> AnyElement {
    div()
        .flex()
        .justify_end()
        .child(
            div()
                .max_w(relative_width())
                .px_4()
                .py_2p5()
                .rounded_xl()
                .bg(theme::accent_bg())
                .text_color(theme::fg())
                .children(item.text.lines().map(|l| div().child(if l.is_empty() { " ".to_string() } else { l.to_string() }))),
        )
        .into_any_element()
}

fn assistant_text(
    item: &ChatItem,
    index: usize,
    target: &Target,
    view: &WeakEntity<Superior>,
) -> AnyElement {
    div()
        .id(("assistant-message", index))
        .max_w(gpui::relative(0.95))
        .px_1()
        .text_color(theme::fg())
        .child(assistant_body(&item.text, target, view))
        .into_any_element()
}

fn tool_row(item: &ChatItem) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .min_w_0()
        .text_xs()
        .child(div().flex_none().w(px(58.0)).text_color(theme::fg_muted()).font_weight(FontWeight::MEDIUM).child(item.title.clone()))
        .child(div().flex_1().min_w_0().truncate().font_family(theme::mono()).text_color(theme::fg_dim()).child(item.text.clone()))
}

fn relative_width() -> gpui::DefiniteLength {
    gpui::relative(0.8)
}

impl Superior {
    /// Messages, with each run of tool calls in one card that can expand.
    pub(super) fn render_chat_items(&self, target: &Target, id: u64, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(chat) = self.panes.get(target).and_then(|p| p.session(id)).and_then(|s| s.chat.as_ref()) else { return Vec::new() };
        let items = &chat.log.items;
        let mut out = Vec::new();
        let mut ix = 0;
        while ix < items.len() {
            let item = &items[ix];
            match item.kind {
                ChatKind::User => out.push(user_bubble(item)),
                ChatKind::Assistant => out.push(assistant_text(item, ix, target, &cx.weak_entity())),
                ChatKind::Tool => {
                    let start = ix;
                    while ix + 1 < items.len() && items[ix + 1].kind == ChatKind::Tool {
                        ix += 1;
                    }
                    let tools: Vec<&ChatItem> = items[start..=ix].iter().collect();
                    out.push(self.tool_group(target, id, start, &tools, chat.expanded.contains(&start), cx));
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
            .gap_1()
            .px_3()
            .py_2()
            .rounded_lg()
            .border_1()
            .border_color(theme::edge())
            .bg(theme::bar())
            .child(header)
            .child(div().flex().flex_col().gap_0p5().pl_5().children(shown.iter().map(|t| tool_row(t))))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assistant_links_use_the_displayed_label_and_preserve_file_locations() {
        let (text, _, links) = inline_markdown(
            "See [`main.rs`](<src/source file.rs:17>) or **https://example.test/docs**.",
        );
        assert_eq!(text, "See main.rs or https://example.test/docs.");
        assert_eq!(&text[links[0].0.clone()], "main.rs");
        assert_eq!(
            links[0].1,
            OutputLink::File { path: "src/source file.rs".into(), position: Some((16, 0)) },
        );
        assert_eq!(&text[links[1].0.clone()], "https://example.test/docs");
    }

    #[test]
    fn inline_markdown_keeps_text_and_marks_ranges() {
        let (text, ranges, _) = inline_markdown("The app gets a **Restart now** button and `cargo check` runs.");
        assert_eq!(text, "The app gets a Restart now button and cargo check runs.");
        assert_eq!(ranges, vec![(15..26, Inline::Bold), (38..49, Inline::Code)]);
        assert_eq!(inline_markdown("## Plan").0, "Plan");
        assert_eq!(inline_markdown("## Plan").1, vec![(0..4, Inline::Bold)]);
        assert_eq!(inline_markdown("  - item").0, "  • item");
        assert_eq!(inline_markdown("a ** b").0, "a ** b");
        assert_eq!(inline_markdown("2 * 3 = 6").0, "2 * 3 = 6");
    }
}
