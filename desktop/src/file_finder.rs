//! Find a file by name (Shift Shift, Cmd+P): the list of a workspace's
//! files, fuzzy matching in the style of Zed's file finder, `path:line`
//! queries, and the Shift Shift detector. No UI here.

use std::path::Path;
use std::time::{Duration, Instant};

/// Most files in an index.
pub const MAX_FILES: usize = 200_000;
/// Longest query and path that the matcher reads (keeps it fast).
const MAX_QUERY: usize = 64;
const MAX_PATH: usize = 512;
/// Folders that are never listed without git.
const SKIP_DIRS: [&str; 4] = [".git", "node_modules", "target", "dist"];

/// Files of `root`, relative with `/`. Git repositories list tracked and
/// untracked files that `.gitignore` does not exclude. The flag is true when
/// the list stops at `MAX_FILES`.
pub fn list_files(root: &Path) -> Result<(Vec<String>, bool), String> {
    let git = crate::git::run(root, &["ls-files", "-z", "--cached", "--others", "--exclude-standard", "--deduplicate"]);
    let mut files: Vec<String> = match git {
        Ok(raw) => raw.split('\0').filter(|p| !p.is_empty()).map(str::to_string).collect(),
        Err(_) => walk(root),
    };
    let truncated = files.len() > MAX_FILES;
    files.truncate(MAX_FILES);
    Ok((files, truncated))
}

/// Every file under `root` without following folder links; skips hidden and
/// build folders.
fn walk(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                if !name.starts_with('.') && !SKIP_DIRS.contains(&name.as_ref()) {
                    stack.push(entry.path());
                }
            } else if let Ok(rel) = entry.path().strip_prefix(root) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
                if out.len() > MAX_FILES {
                    return out;
                }
            }
        }
    }
    out.sort();
    out
}

/// `src/main.rs:42:5` → ("src/main.rs", Some((42, 5))); a column is optional.
pub fn parse_query(text: &str) -> (String, Option<(u32, u32)>) {
    let text = text.trim();
    let mut parts = text.rsplitn(3, ':');
    let last = parts.next().unwrap_or("");
    let middle = parts.next();
    let rest = parts.next();
    let num = |s: &str| s.parse::<u32>().ok().filter(|n| *n > 0);
    match (rest, middle.and_then(num), num(last)) {
        (Some(path), Some(line), Some(col)) if !path.is_empty() => (path.to_string(), Some((line, col))),
        _ => match (middle, num(last)) {
            (Some(path), Some(line)) if !path.is_empty() => {
                // "a:b:42": only the last part is a line.
                let path = match rest {
                    Some(rest) => format!("{rest}:{path}"),
                    None => path.to_string(),
                };
                (path, Some((line, 1)))
            }
            _ => (text.to_string(), None),
        },
    }
}

const MATCH: i32 = 16;
const CONSECUTIVE: i32 = 12;
const GAP: i32 = 1;
const BOUNDARY: i32 = 10;
const CAMEL: i32 = 8;
const IN_NAME: i32 = 6;
const NAME_START: i32 = 12;

/// Bonus for a match at `j`: start of a word, of a camelCase hump, of the
/// file name, or anywhere in the file name.
fn bonus(chars: &[char], j: usize, name_start: usize) -> i32 {
    let mut b = 0;
    let prev = j.checked_sub(1).map(|k| chars[k]);
    match prev {
        None => b += BOUNDARY,
        Some('/' | '_' | '-' | '.' | ' ') => b += BOUNDARY,
        Some(p) if p.is_lowercase() && chars[j].is_uppercase() => b += CAMEL,
        _ => {}
    }
    if j >= name_start {
        b += IN_NAME;
    }
    if j == name_start {
        b += NAME_START;
    }
    b
}

/// Score of the best way to find `query` (lowercase, no spaces) in `path`,
/// and the char positions of that match. `None` when a char is missing.
pub fn score(query: &[char], path: &str) -> Option<(i32, Vec<usize>)> {
    let chars: Vec<char> = path.chars().take(MAX_PATH).collect();
    let lower: Vec<char> = chars.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
    let (m, n) = (query.len().min(MAX_QUERY), chars.len());
    if m == 0 {
        return Some((0, Vec::new()));
    }
    // Quick test: every query char in order.
    let mut at = 0;
    for q in &query[..m] {
        at = at + lower[at..].iter().position(|c| c == q)? + 1;
    }
    let name_start = path.rfind('/').map_or(0, |i| path[..i].chars().count() + 1);
    const NONE: i32 = i32::MIN / 2;
    // best[i][j]: best score with query[i] matched at path[j]; from[i][j]: where query[i-1] was.
    let mut best = vec![vec![NONE; n]; m];
    let mut from = vec![vec![usize::MAX; n]; m];
    for i in 0..m {
        // Best of the row above up to j-1, less a gap penalty per skipped char.
        let (mut run, mut run_at) = (NONE, usize::MAX);
        for j in 0..n {
            if i > 0 && j > 0 {
                let prev = best[i - 1][j - 1];
                if prev > run - GAP {
                    (run, run_at) = (prev, j - 1);
                } else {
                    run -= GAP;
                }
            }
            if lower[j] != query[i] {
                continue;
            }
            let b = bonus(&chars, j, name_start);
            if i == 0 {
                // Matches near the start of the file name read best.
                best[0][j] = MATCH + b - (j.saturating_sub(name_start) as i32).min(8);
                continue;
            }
            let mut value = if run > NONE { run + MATCH + b } else { NONE };
            let mut origin = run_at;
            if j > 0 && best[i - 1][j - 1] > NONE {
                let next = best[i - 1][j - 1] + MATCH + b + CONSECUTIVE;
                if next >= value {
                    (value, origin) = (next, j - 1);
                }
            }
            best[i][j] = value;
            from[i][j] = origin;
        }
    }
    let (end, total) = best[m - 1].iter().enumerate().max_by_key(|(_, s)| **s).map(|(j, s)| (j, *s))?;
    if total <= NONE {
        return None;
    }
    let mut positions = vec![0; m];
    let mut j = end;
    for i in (0..m).rev() {
        positions[i] = j;
        if i > 0 {
            j = from[i][j];
        }
    }
    // Shorter paths win a tie.
    Some((total - (n as i32) / 8, positions))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub path: String,
    /// Char positions in `path` that matched the query.
    pub positions: Vec<usize>,
}

/// The best `limit` files for `query`. An empty query lists the recent
/// files first (most recent first), then the rest by name.
pub fn search(files: &[String], query: &str, recent: &[String], limit: usize) -> Vec<Hit> {
    let q: Vec<char> = query.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).take(MAX_QUERY).collect();
    if q.is_empty() {
        let mut out: Vec<Hit> = recent.iter().filter(|r| files.contains(r)).map(|p| Hit { path: p.clone(), positions: Vec::new() }).collect();
        out.extend(files.iter().filter(|f| !recent.contains(f)).take(limit.saturating_sub(out.len())).map(|p| Hit { path: p.clone(), positions: Vec::new() }));
        out.truncate(limit);
        return out;
    }
    let mut scored: Vec<(i32, &String, Vec<usize>)> = files.iter().filter_map(|f| score(&q, f).map(|(s, pos)| (s, f, pos))).collect();
    // A recent file wins a close match.
    for (s, f, _) in &mut scored {
        if let Some(ix) = recent.iter().position(|r| r == *f) {
            *s += 8 - ix.min(8) as i32;
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.len().cmp(&b.1.len())).then(a.1.cmp(b.1)));
    scored.into_iter().take(limit).map(|(_, f, positions)| Hit { path: f.clone(), positions }).collect()
}

/// Detects Shift pressed and released twice, quickly, with nothing between.
#[derive(Default)]
pub struct DoubleShift {
    down_at: Option<Instant>,
    /// Another key went down while Shift was held.
    used: bool,
    last_tap: Option<Instant>,
}

/// Longest tap and longest pause between the two taps.
const TAP: Duration = Duration::from_millis(400);

impl DoubleShift {
    /// The modifier keys changed. Returns true on the second quick tap.
    pub fn modifiers(&mut self, shift: bool, others: bool, now: Instant) -> bool {
        if others {
            *self = Self::default();
            return false;
        }
        match (shift, self.down_at) {
            (true, None) => {
                self.down_at = Some(now);
                self.used = false;
                false
            }
            (false, Some(down)) => {
                self.down_at = None;
                if self.used || now.duration_since(down) > TAP {
                    self.last_tap = None;
                    return false;
                }
                if self.last_tap.is_some_and(|t| now.duration_since(t) <= TAP) {
                    self.last_tap = None;
                    return true;
                }
                self.last_tap = Some(now);
                false
            }
            _ => false,
        }
    }

    /// A key went down (Shift+A while typing): that is no tap.
    pub fn key(&mut self) {
        self.used = true;
        self.last_tap = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(s: &str) -> Vec<char> {
        s.chars().flat_map(char::to_lowercase).collect()
    }

    fn top(files: &[&str], query: &str) -> Vec<String> {
        let files: Vec<String> = files.iter().map(|s| s.to_string()).collect();
        search(&files, query, &[], 10).into_iter().map(|h| h.path).collect()
    }

    #[test]
    fn file_names_beat_folders_and_word_starts_beat_middles() {
        let files = ["src/ui/main_area.rs", "src/main.rs", "docs/domain/app.md", "src/ui/mod.rs"];
        assert_eq!(top(&files, "main")[0], "src/main.rs");
        assert_eq!(top(&files, "mod")[0], "src/ui/mod.rs");
        assert_eq!(top(&["src/main_area.rs", "src/ui/terminal_main_view.rs"], "mav")[0], "src/ui/terminal_main_view.rs");
        assert_eq!(top(&["src/a/fileFinder.rs", "src/aff/x.rs"], "ff")[0], "src/a/fileFinder.rs");
    }

    #[test]
    fn a_slash_query_matches_folders_too() {
        let files = ["desktop/src/ui/mod.rs", "mobile/src/ui/kit.tsx", "desktop/src/main.rs"];
        assert_eq!(top(&files, "mob/kit"), ["mobile/src/ui/kit.tsx"]);
        assert_eq!(top(&files, "dsuimod")[0], "desktop/src/ui/mod.rs");
        assert!(top(&files, "zzz").is_empty());
    }

    #[test]
    fn positions_mark_the_matched_chars() {
        let (_, pos) = score(&q("mr"), "src/main.rs").unwrap();
        let chars: Vec<char> = "src/main.rs".chars().collect();
        assert_eq!(pos.iter().map(|&i| chars[i]).collect::<String>(), "mr");
        assert_eq!(pos[0], 4, "the m of main, not of nothing earlier");
        assert!(score(&q("rm"), "src/main.rs").is_some());
        assert!(score(&q("xyz"), "src/main.rs").is_none());
    }

    #[test]
    fn empty_query_lists_recent_files_first() {
        let files: Vec<String> = ["a.rs", "b.rs", "c.rs"].iter().map(|s| s.to_string()).collect();
        let recent = vec!["c.rs".to_string(), "gone.rs".to_string(), "a.rs".to_string()];
        let hits: Vec<String> = search(&files, "  ", &recent, 10).into_iter().map(|h| h.path).collect();
        assert_eq!(hits, ["c.rs", "a.rs", "b.rs"]);
        assert_eq!(search(&files, "", &recent, 1).len(), 1);
    }

    #[test]
    fn queries_can_name_a_line() {
        assert_eq!(parse_query("src/main.rs:42:5"), ("src/main.rs".into(), Some((42, 5))));
        assert_eq!(parse_query(" main.rs:7 "), ("main.rs".into(), Some((7, 1))));
        assert_eq!(parse_query("main.rs"), ("main.rs".into(), None));
        assert_eq!(parse_query("main.rs:"), ("main.rs:".into(), None));
        assert_eq!(parse_query(":12"), (":12".into(), None));
        assert_eq!(parse_query("C:x:3"), ("C:x".into(), Some((3, 1))));
    }

    #[test]
    fn shift_twice_opens_and_typing_does_not() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut d = DoubleShift::default();
        assert!(!d.modifiers(true, false, ms(0)));
        assert!(!d.modifiers(false, false, ms(80)));
        assert!(!d.modifiers(true, false, ms(200)));
        assert!(d.modifiers(false, false, ms(260)), "second quick tap");

        let mut d = DoubleShift::default();
        d.modifiers(true, false, ms(0));
        d.key(); // Shift+A
        d.modifiers(false, false, ms(80));
        d.modifiers(true, false, ms(150));
        assert!(!d.modifiers(false, false, ms(200)), "typing is no tap");

        let mut d = DoubleShift::default();
        d.modifiers(true, false, ms(0));
        d.modifiers(false, false, ms(50));
        d.modifiers(true, false, ms(900));
        assert!(!d.modifiers(false, false, ms(950)), "too slow");

        let mut d = DoubleShift::default();
        d.modifiers(true, false, ms(0));
        d.modifiers(false, false, ms(50));
        d.modifiers(true, true, ms(100)); // Shift+Cmd
        d.modifiers(false, false, ms(150));
        assert!(!d.modifiers(false, false, ms(160)));
    }

    #[test]
    fn lists_git_files_without_ignored_ones() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path();
        let run = |args: &[&str]| crate::git::run(p, args).unwrap();
        run(&["init", "-q"]);
        std::fs::write(p.join(".gitignore"), "build/\n").unwrap();
        std::fs::create_dir_all(p.join("build")).unwrap();
        std::fs::create_dir_all(p.join("src")).unwrap();
        std::fs::write(p.join("build/out.o"), "").unwrap();
        std::fs::write(p.join("src/a.rs"), "").unwrap();
        run(&["add", "src/a.rs"]);
        std::fs::write(p.join("src/new.rs"), "").unwrap();
        let (mut files, cut) = list_files(p).unwrap();
        files.sort();
        assert_eq!(files, [".gitignore", "src/a.rs", "src/new.rs"]);
        assert!(!cut);
    }

    #[test]
    fn lists_plain_folders_without_hidden_and_build_folders() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path();
        for dir in ["src", ".hidden", "node_modules/x"] {
            std::fs::create_dir_all(p.join(dir)).unwrap();
        }
        std::fs::write(p.join("src/a.rs"), "").unwrap();
        std::fs::write(p.join(".hidden/b"), "").unwrap();
        std::fs::write(p.join("node_modules/x/c.js"), "").unwrap();
        std::fs::write(p.join("README"), "").unwrap();
        assert_eq!(walk(p), ["README", "src/a.rs"]);
    }

    #[test]
    #[ignore = "timing; run with --release --ignored"]
    fn searches_many_files_fast() {
        let files: Vec<String> = (0..100_000).map(|i| format!("crate{}/src/module_{}/file_{i}.rs", i % 97, i % 31)).collect();
        let start = Instant::now();
        let hits = search(&files, "mod5fil9", &[], 100);
        eprintln!("100 000 paths: {:?}, {} hits", start.elapsed(), hits.len());
        assert!(!hits.is_empty());
    }
}
