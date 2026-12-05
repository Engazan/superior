use std::{
    ops::Range,
    path::{Path, PathBuf},
};
use url::Url;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OutputLink {
    Web(Url),
    File {
        path: PathBuf,
        position: Option<(u32, u32)>,
    },
}

impl OutputLink {
    pub(crate) fn parse(text: &str, explicit: bool) -> Option<Self> {
        if text.chars().any(char::is_control) {
            return None;
        }
        if let Ok(url) = Url::parse(text) {
            match url.scheme() {
                "http" | "https" => return Some(Self::Web(url)),
                "file"
                    if url
                        .host_str()
                        .is_none_or(|host| host.eq_ignore_ascii_case("localhost")) =>
                {
                    let position = url.fragment().and_then(line_fragment);
                    return Some(Self::File {
                        path: url.to_file_path().ok()?,
                        position,
                    });
                }
                _ => {}
            }
        }
        let (path, position) = file_location(text);
        // A Windows drive prefix is the only colon allowed in a file path.
        let without_drive = if path.as_bytes().get(1) == Some(&b':')
            && path.as_bytes()[0].is_ascii_alphabetic()
            && path[2..].starts_with(['/', '\\'])
        {
            &path[2..]
        } else {
            path
        };
        if without_drive.contains([':', '<', '>', '|', '"', '\0'])
            || path.starts_with("//")
            || path.starts_with("\\\\")
        {
            return None;
        }
        let path = PathBuf::from(path);
        let name = path.file_name()?.to_str()?;
        let looks_like_file = path.components().count() > 1
            || name.starts_with('.')
            || path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| !ext.is_empty() && ext.chars().any(char::is_alphabetic));
        (explicit || looks_like_file).then_some(Self::File { path, position })
    }
}

fn line_fragment(fragment: &str) -> Option<(u32, u32)> {
    let line = fragment
        .strip_prefix('L')?
        .split('-')
        .next()?
        .parse::<u32>()
        .ok()?;
    Some((line.checked_sub(1)?, 0))
}

fn file_location(text: &str) -> (&str, Option<(u32, u32)>) {
    if let Some((path, position)) = text
        .rsplit_once('#')
        .and_then(|(path, fragment)| Some((path, line_fragment(fragment)?)))
    {
        return (path, Some(position));
    }
    let number = |value: &str| value.parse::<u32>().ok().and_then(|n| n.checked_sub(1));
    if let Some((path, last)) = text.rsplit_once(':') {
        if let Some(last) = number(last) {
            if let Some((path, line)) = path
                .rsplit_once(':')
                .and_then(|(path, line)| Some((path, number(line)?)))
            {
                return (path, Some((line, last)));
            }
            return (path, Some((last, 0)));
        }
    }
    (text, None)
}

pub(crate) fn workspace_relative(root: &Path, path: &Path) -> Option<PathBuf> {
    use std::path::Component;

    let path = if path.is_absolute() {
        path.strip_prefix(root)
            .ok()
            .map(Path::to_path_buf)
            .or_else(|| {
                path.strip_prefix(root.canonicalize().ok()?)
                    .ok()
                    .map(Path::to_path_buf)
            })?
    } else {
        path.to_path_buf()
    };
    let mut relative = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(name) => relative.push(name),
            Component::CurDir => {}
            Component::ParentDir if relative.pop() => {}
            _ => return None,
        }
    }
    (!relative.as_os_str().is_empty()).then_some(relative)
}

/// A Markdown link starting at the first byte of `text`.
pub(crate) fn markdown_link(text: &str) -> Option<(Range<usize>, usize, OutputLink)> {
    let rest = text.strip_prefix('[')?;
    let label_end = rest.find("](")? + 1;
    let destination = &text[label_end + 2..];
    let (value, end) = if let Some(destination) = destination.strip_prefix('<') {
        let end = destination.find(">)")?;
        (&destination[..end], end + 3)
    } else {
        let mut depth = 0;
        let end = destination
            .char_indices()
            .find_map(|(index, ch)| match ch {
                '(' => {
                    depth += 1;
                    None
                }
                ')' if depth == 0 => Some(index),
                ')' => {
                    depth -= 1;
                    None
                }
                _ => None,
            })?;
        (&destination[..end], end + 1)
    };
    let link = OutputLink::parse(value.trim(), true)?;
    Some((1..label_end, label_end + 2 + end, link))
}

pub(crate) fn plain_links(text: &str) -> impl Iterator<Item = (Range<usize>, OutputLink)> + '_ {
    let mut offset = 0;
    text.split_inclusive(char::is_whitespace)
        .filter_map(move |word| {
            let start = offset;
            offset += word.len();
            let trimmed = word.trim_start_matches(['(', '[', '<', '"', '\'', '`']);
            let start = start + word.len() - trimmed.len();
            let mut token = trimmed
                .trim_end_matches(|ch: char| ch.is_whitespace() || ".,;!?]>\"'`".contains(ch));
            while token.ends_with(')') && token.matches(')').count() > token.matches('(').count() {
                token = &token[..token.len() - 1];
            }
            let link = OutputLink::parse(token, false)?;
            Some((start..start + token.len(), link))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_keep_line_and_column_suffixes() {
        assert_eq!(
            OutputLink::parse("src/main.rs:25:7", false),
            Some(OutputLink::File {
                path: "src/main.rs".into(),
                position: Some((24, 6))
            })
        );
        assert_eq!(
            OutputLink::parse(r"C:\work\main.rs:25", false),
            Some(OutputLink::File {
                path: r"C:\work\main.rs".into(),
                position: Some((24, 0))
            })
        );
        let path = std::env::temp_dir().join("source file.rs");
        let mut uri = Url::from_file_path(&path).unwrap();
        uri.set_fragment(Some("L4-L8"));
        assert_eq!(
            OutputLink::parse(uri.as_str(), true),
            Some(OutputLink::File {
                path,
                position: Some((3, 0))
            })
        );
    }

    #[test]
    fn plain_links_leave_surrounding_punctuation_outside_the_hit_area() {
        let text = "Žltý (https://example.test/a_(b)), or `src/main.rs:5`.";
        let spans: Vec<_> = plain_links(text).map(|(range, _)| &text[range]).collect();
        assert_eq!(spans, ["https://example.test/a_(b)", "src/main.rs:5"]);
    }

    #[test]
    fn links_cannot_use_custom_schemes_or_escape_the_workspace() {
        for value in [
            "javascript:alert(1)",
            "vscode://file/src/main.rs",
            "file://server/path",
            r"\\server\share\file.rs",
        ] {
            assert_eq!(OutputLink::parse(value, true), None);
        }
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        assert_eq!(workspace_relative(root, Path::new("../main.rs")), None);
        assert_eq!(workspace_relative(root, &root.join("../main.rs")), None);
        assert_eq!(
            workspace_relative(root, &root.join("src/main.rs")),
            Some("src/main.rs".into())
        );
        assert_eq!(
            workspace_relative(root, Path::new("./src/../main.rs")),
            Some("main.rs".into())
        );
    }
}
