//! Markdown of agent replies, as blocks (headings, lists, quotes, code,
//! tables, insight boxes) and inline marks (bold, code, links).

use crate::output_links::{markdown_link, plain_links, OutputLink};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Inline {
    Bold,
    Code,
}

/// One line of text and its marks.
pub(super) type Marked = (String, Vec<(Range<usize>, Inline)>, Vec<(Range<usize>, OutputLink)>);

/// One line of Markdown as plain text plus `**bold**` and `` `code` `` ranges
/// and links (Markdown links, paths in code, plain URLs).
pub(super) fn inline_markdown(line: &str) -> Marked {
    let mut text = String::new();
    let mut ranges = Vec::new();
    let mut links = Vec::new();
    let mut rest = line;
    while !rest.is_empty() {
        let bold = rest.find("**");
        let code = rest.find('`');
        if let Some(at) = rest.find('[').filter(|at| bold.into_iter().chain(code).all(|marker| *at < marker)) {
            text.push_str(&rest[..at]);
            rest = &rest[at..];
            if let Some((label, end, link)) = markdown_link(rest) {
                let start = text.len();
                let label = &rest[label];
                text.push_str(label.strip_prefix('`').and_then(|label| label.strip_suffix('`')).unwrap_or(label));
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
    let plain = plain_links(&text)
        .filter(|(range, _)| !links.iter().any(|(other, _)| range.start < other.end && range.end > other.start))
        .collect::<Vec<_>>();
    links.extend(plain);
    (text, ranges, links)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Block {
    Heading(usize, String),
    Para(String),
    /// A list item: nesting level, marker ("•" or "3."), text.
    Item(usize, String, String),
    Quote(String),
    Rule,
    Code(String, Vec<String>),
    /// Rows of cells; the first row is the header.
    Table(Vec<Vec<String>>),
    /// The "★ Insight" box of the explanatory output style.
    Insight(Vec<Block>),
    Gap,
}

/// The text without backticks, when it is a line drawn with "─".
fn is_rule_line(line: &str) -> bool {
    let t = line.trim().trim_matches('`').trim();
    t.chars().count() >= 3 && (t.chars().all(|c| c == '─') || t == "---" || t == "***" || t == "___")
}

fn insight_start(line: &str) -> bool {
    let t = line.trim().trim_matches('`').trim();
    t.starts_with('★') && t.contains('─')
}

fn table_row(line: &str) -> Option<Vec<String>> {
    let t = line.trim();
    let inner = t.strip_prefix('|')?;
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    Some(inner.split('|').map(|c| c.trim().to_string()).collect())
}

fn is_separator(row: &[String]) -> bool {
    row.iter().all(|c| !c.is_empty() && c.trim_matches(':').chars().all(|ch| ch == '-'))
}

/// "- x", "* x", "+ x", "1. x", "1) x": the marker and the text.
fn list_item(trimmed: &str) -> Option<(String, String)> {
    for bullet in ["- ", "* ", "+ ", "• "] {
        if let Some(text) = trimmed.strip_prefix(bullet) {
            return Some(("•".into(), text.to_string()));
        }
    }
    let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
    let rest = &trimmed[digits..];
    if (1..=3).contains(&digits) && (rest.starts_with(". ") || rest.starts_with(") ")) {
        return Some((format!("{}.", &trimmed[..digits]), rest[2..].to_string()));
    }
    None
}

/// Split a reply into blocks.
pub(super) fn blocks(text: &str) -> Vec<Block> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start();
        if let Some(lang) = trimmed.strip_prefix("```") {
            let mut code = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim_start().starts_with("```") {
                code.push(lines[i].to_string());
                i += 1;
            }
            out.push(Block::Code(lang.trim().to_string(), code));
        } else if insight_start(line) {
            let start = i + 1;
            i = start;
            while i < lines.len() && !is_rule_line(lines[i]) {
                i += 1;
            }
            out.push(Block::Insight(blocks(&lines[start..i.min(lines.len())].join("\n"))));
        } else if let Some(first) = table_row(line).filter(|_| lines.get(i + 1).and_then(|l| table_row(l)).is_some_and(|r| is_separator(&r))) {
            let mut rows = vec![first];
            i += 2;
            while let Some(row) = lines.get(i).and_then(|l| table_row(l)) {
                rows.push(row);
                i += 1;
            }
            out.push(Block::Table(rows));
            continue;
        } else if trimmed.is_empty() {
            if !matches!(out.last(), None | Some(Block::Gap)) {
                out.push(Block::Gap);
            }
        } else if is_rule_line(line) {
            out.push(Block::Rule);
        } else if trimmed.starts_with('#') && trimmed.trim_start_matches('#').starts_with(' ') {
            let level = trimmed.chars().take_while(|c| *c == '#').count();
            out.push(Block::Heading(level, trimmed[level..].trim().to_string()));
        } else if let Some(quote) = trimmed.strip_prefix('>') {
            out.push(Block::Quote(quote.trim_start().to_string()));
        } else if let Some((marker, text)) = list_item(trimmed) {
            let indent = line.len() - trimmed.len();
            out.push(Block::Item(indent / 2, marker, text));
        } else {
            out.push(Block::Para(line.trim_end().to_string()));
        }
        i += 1;
    }
    while matches!(out.last(), Some(Block::Gap)) {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assistant_links_use_the_displayed_label_and_preserve_file_locations() {
        let (text, _, links) = inline_markdown("See [`main.rs`](<src/source file.rs:17>) or **https://example.test/docs**.");
        assert_eq!(text, "See main.rs or https://example.test/docs.");
        assert_eq!(&text[links[0].0.clone()], "main.rs");
        assert_eq!(links[0].1, OutputLink::File { path: "src/source file.rs".into(), position: Some((16, 0)) });
        assert_eq!(&text[links[1].0.clone()], "https://example.test/docs");
    }

    #[test]
    fn inline_markdown_keeps_text_and_marks_ranges() {
        let (text, ranges, _) = inline_markdown("The app gets a **Restart now** button and `cargo check` runs.");
        assert_eq!(text, "The app gets a Restart now button and cargo check runs.");
        assert_eq!(ranges, vec![(15..26, Inline::Bold), (38..49, Inline::Code)]);
        assert_eq!(inline_markdown("a ** b").0, "a ** b");
        assert_eq!(inline_markdown("2 * 3 = 6").0, "2 * 3 = 6");
    }

    #[test]
    fn replies_split_into_blocks() {
        let text = "# Plan\n\nDo it.\n- one\n  - two\n3. three\n> note\n---\n```rust\nfn x() {}\n```\n\n\n| A | B |\n|---|:-:|\n| 1 | 2 |\nend";
        assert_eq!(
            blocks(text),
            vec![
                Block::Heading(1, "Plan".into()),
                Block::Gap,
                Block::Para("Do it.".into()),
                Block::Item(0, "•".into(), "one".into()),
                Block::Item(1, "•".into(), "two".into()),
                Block::Item(0, "3.".into(), "three".into()),
                Block::Quote("note".into()),
                Block::Rule,
                Block::Code("rust".into(), vec!["fn x() {}".into()]),
                Block::Gap,
                Block::Table(vec![vec!["A".into(), "B".into()], vec!["1".into(), "2".into()]]),
                Block::Para("end".into()),
            ]
        );
    }

    #[test]
    fn the_insight_box_holds_its_lines() {
        let text = "Done.\n`★ Insight ─────────────`\n- first\n- second\n`─────────────────`\nAfter.";
        assert_eq!(
            blocks(text),
            vec![
                Block::Para("Done.".into()),
                Block::Insight(vec![Block::Item(0, "•".into(), "first".into()), Block::Item(0, "•".into(), "second".into())]),
                Block::Para("After.".into()),
            ]
        );
    }

    #[test]
    fn an_open_code_fence_runs_to_the_end() {
        assert_eq!(blocks("```\na\nb"), vec![Block::Code(String::new(), vec!["a".into(), "b".into()])]);
    }
}
