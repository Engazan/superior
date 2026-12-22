//! Data for the Git view: working-tree changes, history, commit details,
//! diffs (parsed into rows for unified and split views) and committing.

use crate::git::run as git;
use std::path::Path;
use std::time::SystemTime;

#[derive(Clone, Debug, PartialEq)]
pub struct FileChange {
    pub path: String,
    /// One of M, A, D, R, C, U (conflict) or ? (untracked).
    pub status: char,
    pub additions: Option<u32>,
    pub deletions: Option<u32>,
    /// The old path of a rename or copy.
    pub from: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Commit {
    pub sha: String,
    pub title: String,
    pub author: String,
    /// Unix seconds.
    pub time: i64,
    /// Parent shas, first parent first. Filled by `log` only.
    pub parents: Vec<String>,
    /// Tag names on this commit. Filled by `log` only.
    pub tags: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CommitDetail {
    pub commit: Commit,
    pub body: String,
    pub files: Vec<FileChange>,
}

impl CommitDetail {
    pub fn totals(&self) -> (u32, u32) {
        self.files.iter().fold((0, 0), |(a, d), f| (a + f.additions.unwrap_or(0), d + f.deletions.unwrap_or(0)))
    }
}

/// Parse `git status --porcelain=v1 -z`.
pub fn parse_status(raw: &str) -> Vec<FileChange> {
    let mut out = Vec::new();
    let mut parts = raw.split('\0').filter(|p| !p.is_empty());
    while let Some(entry) = parts.next() {
        if entry.len() < 4 {
            continue;
        }
        let (x, y) = (entry.as_bytes()[0] as char, entry.as_bytes()[1] as char);
        let path = entry[3..].to_string();
        let status = match (x, y) {
            ('?', '?') => '?',
            ('U', _) | (_, 'U') | ('A', 'A') | ('D', 'D') => 'U',
            ('R', _) | (_, 'R') => 'R',
            ('C', _) => 'C',
            ('A', _) => 'A',
            ('D', _) | (_, 'D') => 'D',
            _ => 'M',
        };
        // The original path follows a rename or copy.
        let from = if x == 'R' || x == 'C' { parts.next().map(str::to_string) } else { None };
        out.push(FileChange { path, status, additions: None, deletions: None, from });
    }
    out
}

pub fn status(repo: &Path) -> Result<Vec<FileChange>, String> {
    git(repo, &["--no-optional-locks", "status", "--porcelain=v1", "-z", "--untracked-files=all"])
        .map(|raw| parse_status(&raw))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileCounts {
    pub changed: usize,
    pub deleted: usize,
}

pub fn file_counts(repo: &Path) -> Result<FileCounts, String> {
    let files = status(repo)?;
    let deleted = files.iter().filter(|file| file.status == 'D').count();
    Ok(FileCounts { changed: files.len() - deleted, deleted })
}

const SEP: char = '\u{1f}';
const END: char = '\u{1e}';

fn parse_commit(fields: &[&str]) -> Option<Commit> {
    Some(Commit {
        sha: fields.first()?.to_string(),
        author: fields.get(1)?.to_string(),
        time: fields.get(2)?.parse().unwrap_or(0),
        title: fields.get(3)?.to_string(),
        parents: Vec::new(),
        tags: Vec::new(),
    })
}

/// The newest commits of HEAD, children before parents. Worktrees share one
/// repository, so only HEAD tells their histories apart.
pub fn log(repo: &Path, limit: usize) -> Result<Vec<Commit>, String> {
    let format = format!("--format=%H{SEP}%an{SEP}%at{SEP}%s{SEP}%P{SEP}%D{END}");
    let raw = git(
        repo,
        &["log", "--date-order", "--decorate=short", "HEAD", &format, &format!("-n{limit}")],
    )?;
    Ok(raw
        .split(END)
        .filter_map(|rec| {
            let fields: Vec<&str> = rec.trim_start_matches('\n').split(SEP).collect();
            let mut commit = parse_commit(&fields)?;
            commit.parents = fields.get(4).map(|p| p.split_whitespace().map(String::from).collect()).unwrap_or_default();
            commit.tags = fields.get(5).map(|d| parse_tags(d)).unwrap_or_default();
            Some(commit)
        })
        .collect())
}

/// Tag names from a `%D` ref list, such as "HEAD -> main, tag: v1.0".
pub fn parse_tags(refs: &str) -> Vec<String> {
    refs.split(", ")
        .filter_map(|r| r.trim().strip_prefix("tag: "))
        .map(|t| t.trim_start_matches("refs/tags/").to_string())
        .collect()
}

/// Parse `--numstat` lines into per-file counts ("-" for binary).
pub fn parse_numstat(raw: &str) -> Vec<FileChange> {
    raw.lines()
        .filter_map(|line| {
            let mut it = line.splitn(3, '\t');
            let (a, d, path) = (it.next()?, it.next()?, it.next()?);
            // Renames show as "old => new" or "dir/{old => new}"; keep the new path.
            let path = match path.split_once(" => ") {
                Some((left, right)) => match (left.split_once('{'), right.split_once('}')) {
                    (Some((pre, _)), Some((new, post))) => format!("{pre}{new}{post}"),
                    _ => right.to_string(),
                },
                None => path.to_string(),
            };
            Some(FileChange { path, status: 'M', additions: a.parse().ok(), deletions: d.parse().ok(), from: None })
        })
        .collect()
}

fn has_parent(repo: &Path, sha: &str) -> bool {
    git(repo, &["rev-parse", "--verify", "--quiet", &format!("{sha}^")]).is_ok()
}

/// Arguments that select a commit's own changes (first parent; root: vs empty tree).
fn commit_range(repo: &Path, sha: &str) -> Vec<String> {
    if has_parent(repo, sha) {
        vec![format!("{sha}^"), sha.to_string()]
    } else {
        vec!["--root".into(), sha.to_string()]
    }
}

pub fn commit_detail(repo: &Path, sha: &str) -> Result<CommitDetail, String> {
    let format = format!("--format=%H{SEP}%an{SEP}%at{SEP}%s{SEP}%b{END}");
    let raw = git(repo, &["show", "--no-patch", &format, sha])?;
    let rec = raw.split(END).next().unwrap_or("");
    let fields: Vec<&str> = rec.split(SEP).collect();
    let commit = parse_commit(&fields).ok_or("Cannot read the commit.")?;
    let body = fields.get(4).map(|b| b.trim().to_string()).unwrap_or_default();
    // First parent for merges, so a merge lists what it brought in.
    let range = commit_range(repo, sha);
    let range: Vec<&str> = range.iter().map(String::as_str).collect();
    let tree = |kind: &str| {
        let mut args = vec!["diff-tree", "-r", "-M", "--no-commit-id", kind];
        args.extend(&range);
        git(repo, &args)
    };
    let stat = tree("--numstat")?;
    let names = tree("--name-status").unwrap_or_default();
    let mut files = parse_numstat(&stat);
    for (file, line) in files.iter_mut().zip(names.lines()) {
        file.status = line.chars().next().unwrap_or('M');
    }
    Ok(CommitDetail { commit, body, files })
}

pub fn commit_diff(repo: &Path, sha: &str, file: &str, ignore_ws: bool) -> Result<String, String> {
    let range = commit_range(repo, sha);
    let mut args = vec!["diff-tree", "-p", "-M", "--no-color", "--no-commit-id"];
    if ignore_ws {
        args.push("-w");
    }
    args.extend(range.iter().map(String::as_str));
    args.extend(["--", file]);
    git(repo, &args)
}

/// Diff of one working-tree change against HEAD (untracked files: whole file).
pub fn worktree_diff(repo: &Path, change: &FileChange, ignore_ws: bool) -> Result<String, String> {
    if change.status == '?' {
        let full = repo.join(&change.path);
        let text = std::fs::read_to_string(&full).map_err(|_| "Binary or unreadable file.".to_string())?;
        let lines: Vec<String> = text.lines().map(|l| format!("+{l}")).collect();
        return Ok(format!("@@ -0,0 +1,{} @@ new file\n{}\n", lines.len(), lines.join("\n")));
    }
    let mut args = vec!["diff", "--no-color", "HEAD"];
    if ignore_ws {
        args.push("-w");
    }
    args.extend(["--", change.path.as_str()]);
    git(repo, &args).or_else(|_| git(repo, &["diff", "--no-color", "--cached", "--", &change.path]))
}

/// Put one file back as it is in HEAD: also the index. A file that is not
/// in HEAD (new or untracked) is deleted; a rename gets its old name back.
pub fn discard(repo: &Path, change: &FileChange) -> Result<(), String> {
    let in_head = |path: &str| git(repo, &["cat-file", "-e", &format!("HEAD:{path}")]).is_ok();
    let mut paths = vec![change.path.as_str()];
    paths.extend(change.from.as_deref());
    for path in paths {
        if in_head(path) {
            git(repo, &["restore", "--source=HEAD", "--staged", "--worktree", "--", path])?;
        } else {
            git(repo, &["rm", "-r", "-q", "--cached", "--ignore-unmatch", "--", path])?;
            let full = repo.join(path);
            if full.is_file() || full.is_symlink() {
                std::fs::remove_file(&full).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

/// Every change back to HEAD, untracked files deleted (ignored files stay).
pub fn discard_all(repo: &Path) -> Result<(), String> {
    git(repo, &["reset", "-q", "--hard", "HEAD"])?;
    git(repo, &["clean", "-f", "-d", "-q"]).map(|_| ())
}

/// Stash every change, untracked files too.
pub fn stash_all(repo: &Path, message: &str) -> Result<(), String> {
    git(repo, &["stash", "push", "--include-untracked", "-m", message]).map(|_| ())
}

/// Stage everything and commit.
pub fn commit_all(repo: &Path, title: &str, body: &str) -> Result<(), String> {
    git(repo, &["add", "-A"])?;
    let mut args = vec!["commit", "-m", title];
    if !body.trim().is_empty() {
        args.extend(["-m", body.trim()]);
    }
    git(repo, &args).map(|_| ())
}

/// When `git fetch` last ran (mtime of FETCH_HEAD).
pub fn last_fetch(repo: &Path) -> Option<SystemTime> {
    let dir = git(repo, &["rev-parse", "--git-common-dir"]).ok()?;
    let dir = repo.join(dir.trim());
    std::fs::metadata(dir.join("FETCH_HEAD")).ok()?.modified().ok()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Hunk,
    Context,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DiffLine {
    pub kind: LineKind,
    pub old: Option<u32>,
    pub new: Option<u32>,
    pub text: String,
}

/// Parse a unified diff into numbered lines; file headers are dropped.
pub fn parse_diff(raw: &str) -> Vec<DiffLine> {
    let (mut out, mut old, mut new) = (Vec::new(), 0u32, 0u32);
    let mut in_hunk = false;
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("@@") {
            let nums: Vec<&str> = rest.split_whitespace().take(2).collect();
            let start = |s: &str| s[1..].split(',').next().and_then(|n| n.parse::<u32>().ok()).unwrap_or(0);
            if let [o, n] = nums[..] {
                old = start(o);
                new = start(n);
            }
            in_hunk = true;
            out.push(DiffLine { kind: LineKind::Hunk, old: None, new: None, text: line.to_string() });
            continue;
        }
        if !in_hunk || line.starts_with('\\') {
            continue;
        }
        let (kind, text) = match line.chars().next() {
            Some('+') => (LineKind::Added, &line[1..]),
            Some('-') => (LineKind::Removed, &line[1..]),
            Some(' ') => (LineKind::Context, &line[1..]),
            None => (LineKind::Context, ""),
            _ => {
                in_hunk = false; // next file's header
                continue;
            }
        };
        let text = text.replace('\t', "    ");
        match kind {
            LineKind::Added => {
                out.push(DiffLine { kind, old: None, new: Some(new), text });
                new += 1;
            }
            LineKind::Removed => {
                out.push(DiffLine { kind, old: Some(old), new: None, text });
                old += 1;
            }
            _ => {
                out.push(DiffLine { kind, old: Some(old), new: Some(new), text });
                old += 1;
                new += 1;
            }
        }
    }
    out
}

/// One row of the side-by-side view.
#[derive(Clone, Debug, PartialEq)]
pub struct SplitRow {
    pub left: Option<DiffLine>,
    pub right: Option<DiffLine>,
}

/// Pair removed and added runs so a change sits on one row.
pub fn split_rows(lines: &[DiffLine]) -> Vec<SplitRow> {
    let mut rows = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = &lines[i];
        match line.kind {
            LineKind::Hunk | LineKind::Context => {
                rows.push(SplitRow { left: Some(line.clone()), right: Some(line.clone()) });
                i += 1;
            }
            _ => {
                let removed: Vec<_> = lines[i..].iter().take_while(|l| l.kind == LineKind::Removed).cloned().collect();
                let after = i + removed.len();
                let added: Vec<_> = lines[after..].iter().take_while(|l| l.kind == LineKind::Added).cloned().collect();
                for k in 0..removed.len().max(added.len()) {
                    rows.push(SplitRow { left: removed.get(k).cloned(), right: added.get(k).cloned() });
                }
                i = after + added.len();
            }
        }
    }
    rows
}

/// "34 minutes ago", "yesterday", "3 days ago".
pub fn relative_time(unix: i64, now: i64) -> String {
    let s = (now - unix).max(0);
    match s {
        0..=59 => "just now".into(),
        60..=3599 => plural(s / 60, "minute"),
        3600..=86_399 => plural(s / 3600, "hour"),
        86_400..=172_799 => "yesterday".into(),
        172_800..=2_591_999 => plural(s / 86_400, "day"),
        _ => plural(s / 2_592_000, "month"),
    }
}

fn plural(n: i64, unit: &str) -> String {
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_from_refs() {
        assert_eq!(parse_tags("HEAD -> main, tag: v0.48.0, origin/main, tag: refs/tags/v1"), vec!["v0.48.0", "v1"]);
        assert!(parse_tags("").is_empty());
    }

    #[test]
    fn status_codes() {
        let raw = " M a.rs\0?? new.txt\0R  b.rs\0old.rs\0D  gone.rs\0UU c.rs\0";
        let s = parse_status(raw);
        assert_eq!(s.iter().map(|f| (f.status, f.path.as_str())).collect::<Vec<_>>(), vec![
            ('M', "a.rs"), ('?', "new.txt"), ('R', "b.rs"), ('D', "gone.rs"), ('U', "c.rs")
        ]);        assert_eq!(s[2].from.as_deref(), Some("old.rs"));
    }

    #[test]
    fn discard_and_stash() {
        let root = std::env::temp_dir().join(format!("superior-gitdata-discard-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let run = |args: &[&str]| git(&root, args).unwrap();
        run(&["init", "-q", "-b", "main"]);
        run(&["config", "user.name", "T"]);
        run(&["config", "user.email", "t@t"]);
        // Windows runners turn LF into CRLF on checkout; the test compares bytes.
        run(&["config", "core.autocrlf", "false"]);
        std::fs::write(root.join("a.txt"), "one\n").unwrap();
        std::fs::write(root.join("r.txt"), "rename me\n").unwrap();
        commit_all(&root, "first", "").unwrap();
        let find = |path: &str| status(&root).unwrap().into_iter().find(|c| c.path == path).unwrap();

        // A changed tracked file, staged and not.
        std::fs::write(root.join("a.txt"), "two\n").unwrap();
        run(&["add", "a.txt"]);
        std::fs::write(root.join("a.txt"), "three\n").unwrap();
        discard(&root, &find("a.txt")).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "one\n");

        // New files: untracked and staged.
        std::fs::write(root.join("u.txt"), "x").unwrap();
        discard(&root, &find("u.txt")).unwrap();
        assert!(!root.join("u.txt").exists());
        std::fs::write(root.join("n.txt"), "x").unwrap();
        run(&["add", "n.txt"]);
        discard(&root, &find("n.txt")).unwrap();
        assert!(!root.join("n.txt").exists());

        // A rename gets its old name back.
        run(&["mv", "r.txt", "s.txt"]);
        let renamed = find("s.txt");
        assert_eq!((renamed.status, renamed.from.as_deref()), ('R', Some("r.txt")));
        discard(&root, &renamed).unwrap();
        assert!(root.join("r.txt").exists() && !root.join("s.txt").exists());
        assert!(status(&root).unwrap().is_empty());

        // Stash and discard everything.
        std::fs::write(root.join("a.txt"), "changed\n").unwrap();
        std::fs::write(root.join("new.txt"), "new\n").unwrap();
        stash_all(&root, "test").unwrap();
        assert!(status(&root).unwrap().is_empty());
        assert!(run(&["stash", "list"]).contains("test"));
        std::fs::write(root.join("a.txt"), "changed\n").unwrap();
        std::fs::create_dir_all(root.join("dir")).unwrap();
        std::fs::write(root.join("dir/x.txt"), "x").unwrap();
        discard_all(&root).unwrap();
        assert!(status(&root).unwrap().is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn numstat_renames_and_binary() {
        let f = parse_numstat("3\t1\tsrc/{a => b}.rs\n-\t-\timg.png\n2\t0\told.txt => new.txt\n");
        assert_eq!(f[0].path, "src/b.rs");
        assert_eq!(f[1].additions, None);
        assert_eq!(f[2].path, "new.txt");
    }

    #[test]
    fn diff_lines_and_split() {
        let raw = "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -10,3 +10,4 @@ fn x\n ctx\n-old\n+new\n+more\n ctx2\n";
        let lines = parse_diff(raw);
        assert_eq!(lines.len(), 6);
        assert_eq!((lines[1].old, lines[1].new), (Some(10), Some(10)));
        assert_eq!(lines[2].old, Some(11));
        assert_eq!(lines[4].new, Some(12));
        let rows = split_rows(&lines);
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[2].left.as_ref().unwrap().text, "old");
        assert_eq!(rows[2].right.as_ref().unwrap().text, "new");
        assert!(rows[3].left.is_none());
    }

    #[test]
    fn relative_times() {
        assert_eq!(relative_time(0, 30), "just now");
        assert_eq!(relative_time(0, 34 * 60), "34 minutes ago");
        assert_eq!(relative_time(0, 90_000), "yesterday");
        assert_eq!(relative_time(0, 3 * 86_400), "3 days ago");
    }

    #[test]
    fn real_repo_roundtrip() {
        let root = std::env::temp_dir().join(format!("superior-gitdata-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let run = |args: &[&str]| git(&root, args).unwrap();
        run(&["init", "-q", "-b", "main"]);
        run(&["config", "user.name", "T"]);
        run(&["config", "user.email", "t@t"]);
        std::fs::write(root.join("a.txt"), "one\n").unwrap();
        commit_all(&root, "first", "").unwrap();
        std::fs::write(root.join("a.txt"), "one\ntwo\n").unwrap();
        let changes = status(&root).unwrap();
        assert_eq!(changes[0].status, 'M');
        assert!(worktree_diff(&root, &changes[0], true).unwrap().contains("+two"));
        commit_all(&root, "second", "body text").unwrap();
        let commits = log(&root, 10).unwrap();
        assert_eq!(commits.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["second", "first"]);
        let detail = commit_detail(&root, &commits[0].sha).unwrap();
        assert_eq!(detail.body, "body text");
        assert_eq!(detail.totals(), (1, 0));
        let root_detail = commit_detail(&root, &commits[1].sha).unwrap();
        assert_eq!(root_detail.files.len(), 1);
        assert!(commit_diff(&root, &commits[1].sha, "a.txt", true).unwrap().contains("+one"));
        assert_eq!(file_counts(&root).unwrap(), FileCounts { changed: 0, deleted: 0 });

        std::fs::remove_file(root.join("a.txt")).unwrap();
        std::fs::write(root.join("b.txt"), "staged\n").unwrap();
        run(&["add", "b.txt"]);
        std::fs::write(root.join("b.txt"), "staged and changed\n").unwrap();
        std::fs::write(root.join("c.txt"), "untracked\n").unwrap();
        assert_eq!(file_counts(&root).unwrap(), FileCounts { changed: 2, deleted: 1 });

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn each_worktree_has_its_own_history() {
        let base = std::env::temp_dir().join(format!("superior-gitdata-wt-{}", std::process::id()));
        let (root, tree) = (base.join("main"), base.join("feature"));
        std::fs::create_dir_all(&root).unwrap();
        let run = |dir: &Path, args: &[&str]| git(dir, args).unwrap();
        run(&root, &["init", "-q", "-b", "main"]);
        run(&root, &["config", "user.name", "T"]);
        run(&root, &["config", "user.email", "t@t"]);
        std::fs::write(root.join("a.txt"), "one\n").unwrap();
        commit_all(&root, "base", "").unwrap();
        run(&root, &["worktree", "add", "-q", "-b", "feature", tree.to_str().unwrap()]);
        std::fs::write(tree.join("b.txt"), "two\n").unwrap();
        commit_all(&tree, "on feature", "").unwrap();
        std::fs::write(root.join("a.txt"), "one\nmain\n").unwrap();
        commit_all(&root, "on main", "").unwrap();
        let titles = |dir: &Path| log(dir, 10).unwrap().into_iter().map(|c| c.title).collect::<Vec<_>>();
        assert_eq!(titles(&root), ["on main", "base"]);
        assert_eq!(titles(&tree), ["on feature", "base"]);
        std::fs::remove_dir_all(base).unwrap();
    }
}
