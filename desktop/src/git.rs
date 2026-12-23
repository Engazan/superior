//! Git helpers: current branch and worktree list / add / remove.
//! Worktrees live under `<config>/superior-rust/worktrees/<repo>/`, like the
//! Electron app keeps them out of the user's project tree.

use crate::process::background_command;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Current branch from `.git/HEAD`; follows the `gitdir:` file of a worktree.
pub fn read_branch(path: &Path) -> Option<String> {
    let mut git = path.join(".git");
    if git.is_file() {
        let pointer = std::fs::read_to_string(&git).ok()?;
        let dir = PathBuf::from(pointer.trim().strip_prefix("gitdir:")?.trim());
        git = if dir.is_absolute() { dir } else { path.join(dir) };
    }
    let head = std::fs::read_to_string(git.join("HEAD")).ok()?;
    let head = head.trim();
    Some(match head.strip_prefix("ref: refs/heads/") {
        Some(branch) => branch.to_string(),
        None => head.chars().take(8).collect(),
    })
}

pub(crate) fn run(repo: &Path, args: &[&str]) -> Result<String, String> {
    git(repo, args)
}

fn git(repo: &Path, args: &[&str]) -> Result<String, String> {
    let out = background_command("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .map_err(|e| format!("Cannot run git: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() { "git failed.".into() } else { err })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WorktreeEntry {
    pub path: PathBuf,
    pub branch: Option<String>,
}

/// Parse `git worktree list --porcelain`.
pub fn parse_worktree_list(raw: &str) -> Vec<WorktreeEntry> {
    let mut out: Vec<WorktreeEntry> = Vec::new();
    for line in raw.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            out.push(WorktreeEntry { path: PathBuf::from(path), branch: None });
        } else if let (Some(branch), Some(cur)) = (line.strip_prefix("branch "), out.last_mut()) {
            cur.branch = Some(branch.trim_start_matches("refs/heads/").to_string());
        }
    }
    out
}

/// Linked worktrees of `repo` (the main checkout is excluded).
pub fn list_worktrees(repo: &Path) -> Result<Vec<WorktreeEntry>, String> {
    let raw = git(repo, &["worktree", "list", "--porcelain"])?;
    let main = repo.canonicalize().unwrap_or_else(|_| repo.to_path_buf());
    Ok(parse_worktree_list(&raw)
        .into_iter()
        .filter(|w| w.path.canonicalize().unwrap_or_else(|_| w.path.clone()) != main)
        .collect())
}

/// Folders that Superior made for worktrees of `repo` that git no longer
/// knows: a removal that git started but could not finish. They hold no git
/// data, only files, so the sidebar shows them to be removed.
pub fn leftover_worktrees(repo: &Path, known: &[WorktreeEntry]) -> Vec<WorktreeEntry> {
    leftovers_in(&worktrees_root(repo), known)
}

fn leftovers_in(root: &Path, known: &[WorktreeEntry]) -> Vec<WorktreeEntry> {
    let canon = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let known: Vec<PathBuf> = known.iter().map(|w| canon(&w.path)).collect();
    let Ok(dir) = std::fs::read_dir(root) else { return Vec::new() };
    let mut out: Vec<WorktreeEntry> = dir
        .flatten()
        .map(|e| e.path())
        .filter(|path| path.is_dir() && !known.contains(&canon(path)))
        .filter(|path| {
            // A worktree's `.git` file names its folder in the repository; git
            // deleted that folder when it unregistered the worktree.
            std::fs::read_to_string(path.join(".git"))
                .ok()
                .and_then(|text| text.strip_prefix("gitdir:").map(|d| PathBuf::from(d.trim())))
                .is_some_and(|gitdir| !gitdir.exists())
        })
        .map(|path| {
            let folder = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let name = folder.rsplit_once('-').filter(|(_, id)| id.len() == 8).map_or(folder.as_str(), |(n, _)| n);
            WorktreeEntry { branch: Some(format!("{name} (leftover)")), path }
        })
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// A git ref name the user can type; rejects what `git check-ref-format` would.
pub fn valid_branch(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && !name.starts_with(['-', '/', '.'])
        && !name.ends_with(['/', '.'])
        && !name.ends_with(".lock")
        && !name.contains("..")
        && !name.contains("//")
        && !name.contains("@{")
        && name.chars().all(|c| !c.is_control() && !" ~^:?*[\\".contains(c))
}

fn slug(branch: &str) -> String {
    let s: String = branch
        .chars()
        .map(|c| if c == '/' || c == '\\' { '-' } else { c })
        .filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c))
        .take(40)
        .collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { "branch".into() } else { s }
}

fn worktrees_root(repo: &Path) -> PathBuf {
    let canonical = repo.canonicalize().unwrap_or_else(|_| repo.to_path_buf());
    let hash = Sha256::digest(canonical.to_string_lossy().as_bytes());
    let id: String = hash.iter().take(6).map(|b| format!("{b:02x}")).collect();
    dirs::config_dir()
        .unwrap_or_else(crate::state::home_dir)
        .join("superior-rust")
        .join("worktrees")
        .join(id)
}

#[derive(Clone, Debug)]
pub enum WorktreeBranch {
    New {
        name: String,
        base: Option<BranchInfo>,
    },
    Existing(BranchInfo),
}

impl WorktreeBranch {
    pub fn local_name(&self) -> &str {
        match self {
            Self::New { name, .. } => name,
            Self::Existing(branch) => branch.local_name(),
        }
    }
}

/// Create a linked worktree without replacing or sharing an existing checkout.
pub fn add_worktree(repo: &Path, branch: &WorktreeBranch) -> Result<PathBuf, String> {
    let name = branch.local_name();
    if matches!(branch, WorktreeBranch::New { .. }) && !valid_branch(name) {
        return Err(format!("Invalid branch name: {name}"));
    }
    git(repo, &["rev-parse", "--is-inside-work-tree"])
        .map_err(|_| "This folder is not a git repository.".to_string())?;
    let root = worktrees_root(repo);
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let path = root.join(format!("{}-{}", slug(name), &suffix[..8]));
    let path_str = path.to_string_lossy().into_owned();
    let local_ref = format!("refs/heads/{name}");
    match branch {
        WorktreeBranch::New { base, .. } => {
            let mut args = vec![
                "worktree",
                "add",
                "--no-track",
                "--no-guess-remote",
                "-b",
                name,
                "--",
                &path_str,
            ];
            let base_commit = base
                .as_ref()
                .map(|branch| {
                    git(
                        repo,
                        &["show-ref", "--hash", "--verify", &branch.reference()],
                    )
                    .map_err(|error| {
                        format!("Cannot use {} as the base branch: {error}", branch.name)
                    })
                })
                .transpose()?;
            args.extend(base_commit.as_deref().map(str::trim));
            git(repo, &args)?;
        }
        WorktreeBranch::Existing(branch) if branch.remote => {
            let remote_ref = branch.reference();
            git(
                repo,
                &[
                    "worktree",
                    "add",
                    "--track",
                    "-b",
                    name,
                    "--",
                    &path_str,
                    &remote_ref,
                ],
            )?;
        }
        WorktreeBranch::Existing(_) => {
            git(repo, &["show-ref", "--verify", "--quiet", &local_ref])
                .map_err(|_| format!("The local branch {name} no longer exists."))?;
            git(
                repo,
                &[
                    "worktree",
                    "add",
                    "--no-guess-remote",
                    "--",
                    &path_str,
                    name,
                ],
            )?;
            // A branch can disappear between checking the ref and running worktree add.
            if !git(&path, &["symbolic-ref", "--quiet", "HEAD"])
                .is_ok_and(|head| head.trim_end() == local_ref)
            {
                let error = format!("Git did not check out the local branch {name}.");
                return match remove_worktree(repo, &path, false) {
                    Ok(()) => Err(error),
                    Err(_) => Err(format!("{error} Check the worktree at {}.", path.display())),
                };
            }
        }
    }
    Ok(path.canonicalize().unwrap_or(path))
}

/// Remove a worktree. Git refuses when it has uncommitted changes.
/// Why `git worktree remove` failed.
#[derive(Debug, PartialEq)]
pub enum RemoveWorktreeError {
    /// The worktree has modified or untracked files; `force` deletes them.
    Changes,
    /// Docker Compose projects run containers from the worktree. Docker
    /// locks their mount points, so they must stop first.
    Containers(Vec<String>),
    Failed(String),
}

/// `git worktree remove`. Without `force`, git keeps a worktree with
/// modified or untracked files. A folder that is already gone is pruned.
pub fn remove_worktree(repo: &Path, path: &Path, force: bool) -> Result<(), RemoveWorktreeError> {
    if !path.exists() {
        return git(repo, &["worktree", "prune"]).map(drop).map_err(RemoveWorktreeError::Failed);
    }
    let running = crate::docker::compose_projects(path);
    if !running.is_empty() {
        return Err(RemoveWorktreeError::Containers(running));
    }
    let path = path.to_string_lossy();
    let mut args = vec!["worktree", "remove"];
    if force {
        args.push("--force");
    }
    args.push(&path);
    if let Err(err) = git(repo, &args) {
        if !force && err.contains("modified or untracked files") {
            return Err(RemoveWorktreeError::Changes);
        }
        // Git unregisters the worktree before it deletes the folder. A
        // read-only folder inside (`vendor/`, `node_modules/`) stops the
        // delete and leaves the rest. Git already accepted the removal, so
        // finish it.
        let path = Path::new(path.as_ref());
        if is_registered(repo, path) {
            return Err(RemoveWorktreeError::Failed(err));
        }
        delete_tree(path).map_err(|e| RemoveWorktreeError::Failed(delete_error(path, &e)))?;
    }
    let _ = git(repo, &["worktree", "prune"]);
    Ok(())
}

/// `true` when `git worktree list` still names `path`, or when git cannot tell.
fn is_registered(repo: &Path, path: &Path) -> bool {
    let canonical = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let path = canonical(path);
    match list_worktrees(repo) {
        Ok(list) => list.iter().any(|w| canonical(&w.path) == path),
        Err(_) => true,
    }
}

/// "Operation not permitted: ~/…/feature-1": the reason without its
/// "(os error 1)", and the folder with `~` for the home folder.
fn delete_error(path: &Path, e: &std::io::Error) -> String {
    let reason = e.to_string();
    let reason = reason.split(" (os error").next().unwrap_or(&reason);
    let home = crate::state::home_dir();
    let folder = path.strip_prefix(&home).map_or_else(|_| path.display().to_string(), |p| format!("~/{}", p.display()));
    format!("{reason}: {folder}")
}

/// Delete a folder and all it holds, read-only folders too.
fn delete_tree(path: &Path) -> std::io::Result<()> {
    fn make_writable(dir: &Path) -> std::io::Result<()> {
        let meta = std::fs::symlink_metadata(dir)?;
        if !meta.is_dir() {
            return Ok(());
        }
        let mut perms = meta.permissions();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if perms.mode() & 0o700 != 0o700 {
                perms.set_mode(perms.mode() | 0o700);
                std::fs::set_permissions(dir, perms)?;
            }
        }
        #[cfg(not(unix))]
        if perms.readonly() {
            perms.set_readonly(false);
            std::fs::set_permissions(dir, perms)?;
        }
        for entry in std::fs::read_dir(dir)? {
            make_writable(&entry?.path())?;
        }
        Ok(())
    }
    make_writable(path)?;
    match std::fs::remove_dir_all(path) {
        // A "deny delete" ACL, left on a mount point by Docker, stops the delete.
        #[cfg(target_os = "macos")]
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            let _ = background_command("chmod").args(["-R", "-N"]).arg(path).status();
            std::fs::remove_dir_all(path)
        }
        result => result,
    }
}

/// Branch and sync state of a checkout, for the top bar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SyncStatus {
    pub branch: Option<String>,
    pub has_remote: bool,
    pub has_upstream: bool,
    pub ahead: u32,
    pub behind: u32,
}

/// What the sync button offers next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncAction {
    Fetch,
    Pull,
    Push,
}

impl SyncStatus {
    pub fn action(&self) -> Option<SyncAction> {
        if !self.has_remote || self.branch.is_none() {
            return None;
        }
        Some(if self.behind > 0 {
            SyncAction::Pull
        } else if self.ahead > 0 || !self.has_upstream {
            SyncAction::Push
        } else {
            SyncAction::Fetch
        })
    }
}

/// `None` when `path` is not inside a git repository.
pub fn sync_status(path: &Path) -> Option<SyncStatus> {
    git(path, &["rev-parse", "--is-inside-work-tree"]).ok()?;
    let branch = git(path, &["symbolic-ref", "--quiet", "--short", "HEAD"]).ok().map(|b| b.trim().to_string());
    let has_remote = git(path, &["remote"]).is_ok_and(|r| !r.trim().is_empty());
    let counts = git(path, &["rev-list", "--left-right", "--count", "HEAD...@{upstream}"]).ok();
    let (ahead, behind) = counts
        .as_deref()
        .and_then(|c| {
            let mut it = c.split_whitespace().map(|n| n.parse::<u32>().unwrap_or(0));
            Some((it.next()?, it.next()?))
        })
        .unwrap_or((0, 0));
    Some(SyncStatus { branch, has_remote, has_upstream: counts.is_some(), ahead, behind })
}

pub fn init(path: &Path) -> Result<(), String> {
    git(path, &["init"]).map(|_| ())
}

pub fn fetch(path: &Path) -> Result<(), String> {
    git(path, &["fetch", "--prune"]).map(|_| ())
}

pub fn pull(path: &Path) -> Result<(), String> {
    git(path, &["pull", "--ff-only"]).map(|_| ())
}

/// Push; a branch without upstream is published to the first remote.
pub fn push(path: &Path, status: &SyncStatus) -> Result<(), String> {
    if status.has_upstream {
        return git(path, &["push"]).map(|_| ());
    }
    let remote = git(path, &["remote"])?.lines().next().unwrap_or("origin").trim().to_string();
    let branch = status.branch.clone().ok_or("Detached HEAD cannot be pushed.")?;
    git(path, &["push", "-u", &remote, &branch]).map(|_| ())
}

#[derive(Clone, Debug, PartialEq)]
pub struct BranchInfo {
    pub name: String,
    pub current: bool,
    pub remote: bool,
    pub checked_out: bool,
}

impl BranchInfo {
    pub(crate) fn local_name(&self) -> &str {
        if self.remote {
            self.name
                .split_once('/')
                .map_or(&self.name, |(_, name)| name)
        } else {
            &self.name
        }
    }

    fn reference(&self) -> String {
        let namespace = if self.remote { "remotes" } else { "heads" };
        format!("refs/{namespace}/{}", self.name)
    }
}

/// Local branches, then remote branches that have no local counterpart.
pub fn list_branches(path: &Path) -> Result<Vec<BranchInfo>, String> {
    let mut branches = list_branch_bases(path)?;
    let local: std::collections::HashSet<_> = branches
        .iter()
        .filter(|branch| !branch.remote)
        .map(|branch| branch.name.clone())
        .collect();
    branches.retain(|branch| !branch.remote || !local.contains(branch.local_name()));
    Ok(branches)
}

/// All local and remote-tracking branches, including remotes with a local counterpart.
pub fn list_branch_bases(path: &Path) -> Result<Vec<BranchInfo>, String> {
    let local = git(
        path,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname:lstrip=2)%09%(HEAD)%09%(if)%(worktreepath)%(then)1%(end)",
            "refs/heads",
        ],
    )?;
    let mut out: Vec<BranchInfo> = local
        .lines()
        .filter_map(|l| {
            let (name, fields) = l.split_once('\t')?;
            let (head, checked_out) = fields.split_once('\t')?;
            Some(BranchInfo {
                name: name.to_string(),
                current: head == "*",
                remote: false,
                checked_out: head == "*" || checked_out == "1",
            })
        })
        .collect();
    let remote = git(
        path,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname:lstrip=2)",
            "refs/remotes",
        ],
    )?;
    for name in remote
        .lines()
        .filter(|n| !n.ends_with("/HEAD") && n.contains('/'))
    {
        out.push(BranchInfo {
            name: name.to_string(),
            current: false,
            remote: true,
            checked_out: false,
        });
    }
    Ok(out)
}

/// Switch to a local branch, or create a tracking branch for `remote/name`.
pub fn switch(path: &Path, branch: &BranchInfo) -> Result<(), String> {
    if branch.remote {
        git(
            path,
            &["switch", "-c", branch.local_name(), "--track", &branch.name],
        )
        .map(|_| ())
    } else {
        git(path, &["switch", &branch.name]).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_leftover_worktree_folders() {
        let root = std::env::temp_dir().join(format!("superior-leftovers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let make = |name: &str, gitdir: &Path| {
            let dir = root.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(".git"), format!("gitdir: {}\n", gitdir.display())).unwrap();
            dir
        };
        let live_gitdir = root.join("repo-git");
        std::fs::create_dir_all(&live_gitdir).unwrap();
        make("feat-a-1234abcd", &root.join("gone"));
        let known = make("feat-b-5678abcd", &root.join("gone-too"));
        make("feat-c-9999abcd", &live_gitdir);
        std::fs::create_dir_all(root.join("plain")).unwrap();
        let known = [WorktreeEntry { path: known, branch: None }];
        let found = leftovers_in(&root, &known);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].branch.as_deref(), Some("feat-a (leftover)"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_delete_error_is_short() {
        let home = crate::state::home_dir();
        // Same text on every OS: Windows has no "Operation not permitted" for code 1.
        let e = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "Operation not permitted (os error 1)");
        assert_eq!(delete_error(&home.join("wt/a"), &e), "Operation not permitted: ~/wt/a");
        assert_eq!(delete_error(Path::new("/srv/wt"), &e), "Operation not permitted: /srv/wt");
    }

    #[test]
    fn parses_porcelain() {
        let raw = "worktree /repo\nHEAD abc\nbranch refs/heads/main\n\nworktree /wt/x\nHEAD def\nbranch refs/heads/feat/x\n\nworktree /wt/d\nHEAD 123\ndetached\n";
        let list = parse_worktree_list(raw);
        assert_eq!(list.len(), 3);
        assert_eq!(list[1].branch.as_deref(), Some("feat/x"));
        assert_eq!(list[2].branch, None);
    }

    #[test]
    fn branch_names() {
        assert!(valid_branch("feat/new-thing"));
        assert!(!valid_branch("-x"));
        assert!(!valid_branch("a..b"));
        assert!(!valid_branch("has space"));
        assert!(!valid_branch("x.lock"));
        assert_eq!(slug("feat/x y"), "feat-xy");
    }

    #[test]
    fn reads_branch_and_worktree_pointer() {
        let root = std::env::temp_dir().join(format!("superior-branch-{}", std::process::id()));
        let git = root.join("repo/.git");
        std::fs::create_dir_all(&git).unwrap();
        std::fs::write(git.join("HEAD"), "ref: refs/heads/feat/x\n").unwrap();
        assert_eq!(read_branch(&root.join("repo")).as_deref(), Some("feat/x"));
        let wt = root.join("wt");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", git.display())).unwrap();
        assert_eq!(read_branch(&wt).as_deref(), Some("feat/x"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sync_actions() {
        let base = SyncStatus { branch: Some("main".into()), has_remote: true, has_upstream: true, ahead: 0, behind: 0 };
        assert_eq!(base.action(), Some(SyncAction::Fetch));
        assert_eq!(SyncStatus { behind: 2, ahead: 1, ..base.clone() }.action(), Some(SyncAction::Pull));
        assert_eq!(SyncStatus { ahead: 1, ..base.clone() }.action(), Some(SyncAction::Push));
        assert_eq!(SyncStatus { has_upstream: false, ..base.clone() }.action(), Some(SyncAction::Push));
        assert_eq!(SyncStatus { has_remote: false, ..base }.action(), None);
    }

    #[test]
    fn worktree_add_and_remove() {
        let root = std::env::temp_dir().join(format!("superior-wt-{}", std::process::id()));
        let repo = root.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let run = |args: &[&str]| assert!(background_command("git").arg("-C").arg(&repo).args(args).output().unwrap().status.success());
        run(&["init", "-q", "-b", "main"]);
        run(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "init"]);
        let status = sync_status(&repo).unwrap();
        assert_eq!(status.branch.as_deref(), Some("main"));
        assert!(!status.has_remote);
        let branches = list_branches(&repo).unwrap();
        assert_eq!(branches, vec![BranchInfo {
            name: "main".into(), current: true, remote: false, checked_out: true,
        }]);
        let new_branch = WorktreeBranch::New { name: "feat/test".into(), base: None };
        let wt = add_worktree(&repo, &new_branch).unwrap();
        assert_eq!(read_branch(&wt).as_deref(), Some("feat/test"));
        assert_eq!(git(&wt, &["rev-parse", "HEAD"]), git(&repo, &["rev-parse", "HEAD"]));
        assert_eq!(list_worktrees(&repo).unwrap().len(), 1);
        assert!(add_worktree(&repo, &new_branch).is_err());
        let existing = |name| WorktreeBranch::Existing(list_branches(&repo).unwrap()
            .into_iter().find(|branch| branch.name == name).unwrap());
        let occupied = existing("feat/test");
        assert!(matches!(&occupied, WorktreeBranch::Existing(branch) if branch.checked_out));
        assert!(add_worktree(&repo, &occupied).is_err());
        std::fs::write(wt.join("draft.txt"), "untracked").unwrap();
        assert_eq!(remove_worktree(&repo, &wt, false), Err(RemoveWorktreeError::Changes));
        assert!(wt.join("draft.txt").exists());
        remove_worktree(&repo, &wt, true).unwrap();
        assert!(list_worktrees(&repo).unwrap().is_empty());

        let existing_branch = existing("feat/test");
        assert!(matches!(&existing_branch, WorktreeBranch::Existing(branch) if !branch.checked_out));
        // A tag with the same name must not hide the local branch.
        run(&["tag", "feat/test"]);
        let existing_branch = existing("feat/test");
        let reopened = add_worktree(&repo, &existing_branch).unwrap();
        assert_eq!(read_branch(&reopened).as_deref(), Some("feat/test"));
        remove_worktree(&repo, &reopened, false).unwrap();
        run(&["branch", "-d", "feat/test"]);
        assert!(add_worktree(&repo, &existing_branch).is_err());

        run(&["remote", "add", "origin", "."]);
        run(&["update-ref", "refs/remotes/origin/feat/remote", "HEAD"]);
        run(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        run(&["branch", "release-base"]);
        run(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "advance main"]);
        run(&["tag", "release-base"]);

        assert!(!list_branches(&repo).unwrap().iter().any(|branch| branch.name == "origin/main"));
        let bases = list_branch_bases(&repo).unwrap();
        for (base, reference, name) in [
            ("release-base", "refs/heads/release-base", "feat/local-base"),
            ("origin/main", "refs/remotes/origin/main", "feat/remote-base"),
        ] {
            let selected = bases.iter().find(|branch| branch.name == base).unwrap();
            let branch = WorktreeBranch::New { name: name.into(), base: Some(selected.clone()) };
            let checkout = add_worktree(&repo, &branch).unwrap();
            assert_eq!(read_branch(&checkout).as_deref(), Some(name));
            let head = git(&checkout, &["rev-parse", "HEAD"]).unwrap();
            assert_eq!(head, git(&repo, &["show-ref", "--hash", "--verify", reference]).unwrap());
            assert_ne!(head, git(&repo, &["rev-parse", "HEAD"]).unwrap());
            assert!(git(&checkout, &["rev-parse", "--verify", "@{upstream}"]).is_err());
            remove_worktree(&repo, &checkout, false).unwrap();
        }
        let removed = bases.iter().find(|branch| branch.name == "origin/main").unwrap();
        run(&["update-ref", "-d", "refs/remotes/origin/main"]);
        assert!(add_worktree(&repo, &WorktreeBranch::New {
            name: "feat/missing-base".into(),
            base: Some(removed.clone()),
        }).is_err());

        let tracked = add_worktree(&repo, &existing("origin/feat/remote")).unwrap();
        assert_eq!(read_branch(&tracked).as_deref(), Some("feat/remote"));
        assert_eq!(git(&tracked, &["rev-parse", "--symbolic-full-name", "@{upstream}"]).unwrap().trim(),
            "refs/remotes/origin/feat/remote");
        remove_worktree(&repo, &tracked, false).unwrap();

        // A read-only folder inside stops `git worktree remove` halfway.
        let locked = add_worktree(&repo, &WorktreeBranch::New { name: "feat/locked".into(), base: None }).unwrap();
        let vendor = locked.join("vendor/pkg");
        std::fs::create_dir_all(&vendor).unwrap();
        std::fs::write(vendor.join("lib.txt"), "x").unwrap();
        let mut readonly = std::fs::metadata(&vendor).unwrap().permissions();
        readonly.set_readonly(true);
        std::fs::set_permissions(&vendor, readonly).unwrap();
        remove_worktree(&repo, &locked, true).unwrap();
        assert!(!locked.exists());
        assert!(list_worktrees(&repo).unwrap().is_empty());

        // A worktree folder that was deleted by hand is only pruned.
        let gone = add_worktree(&repo, &WorktreeBranch::New { name: "feat/gone".into(), base: None }).unwrap();
        std::fs::remove_dir_all(&gone).unwrap();
        remove_worktree(&repo, &gone, false).unwrap();
        assert!(list_worktrees(&repo).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(wt.parent().unwrap());
        std::fs::remove_dir_all(root).unwrap();
    }
}
