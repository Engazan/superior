//! Account-local command guides. Only replace files with an intact installation stamp.
use crate::state::AgentProfile;
use anyhow::{ensure, Result};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

macro_rules! guides {
    ($($name:literal),*) => {&[$(($name, include_str!(concat!("skills/", $name, "/SKILL.md")))),*]};
}
pub const GUIDES: &[(&str, &str)] = guides!(
    "superior",
    "superior-agents",
    "superior-orchestrator",
    "superior-handoff",
    "superior-memory",
    "superior-history",
    "superior-context",
    "superior-skills"
);

// Exact unmarked guides shipped by earlier versions of the CLI.
const LEGACY: &[&str] = &[
    "0179c0b3aa07e7d5d7fc69405b83584fb3ac7d506cdc361cf758b2659c3da206",
    "3e86b042e952ea41a4590287f2ef64e06769615324404111e0f21eeb9089aa24",
    "d599e62956ae308da36475b9216b4a67ae4f4ef68fcd47c3bbb761d88b862319",
    "792ccee02e4af465455debd8901ae8d3a12544431b5e169d57d0b588af7753ab",
    "ac283eee1be5eb09e51a922b836570b244e86d812f3f0d769e8d4321a94511b1",
    "6c79e19b8f8dff009dba1a129c13930afcaded16fa94014d88bed00f02f369a9",
    "6730b59e083e0fde7cf3e3bde8935929c01394eff20ef5f37a456a0d8ee6915b",
];
const VERSION: &str = env!("CARGO_PKG_VERSION");

fn stamp(body: &str, version: &str) -> String {
    format!("{body}<!-- superior {version} {:x} -->\n", Sha256::digest(body))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Status {
    Missing,
    Installed,
    Outdated,
    Protected,
}

fn inspect(dir: &Path, name: &str, body: &str) -> Result<Status> {
    if !dir.try_exists()? && !dir.is_symlink() {
        return Ok(Status::Missing);
    }
    if !dir.symlink_metadata()?.is_dir() {
        return Ok(Status::Protected);
    }
    let file = dir.join("SKILL.md");
    let meta = match file.symlink_metadata() {
        Ok(m) => m,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Status::Missing),
        Err(e) => return Err(e.into()),
    };
    if !meta.is_file() || meta.len() > 1024 * 1024 {
        return Ok(Status::Protected);
    }
    let bytes = fs::read(file)?;
    if name == "superior" && LEGACY.contains(&format!("{:x}", Sha256::digest(&bytes)).as_str()) {
        return Ok(Status::Outdated);
    }
    let Ok(text) = std::str::from_utf8(&bytes) else { return Ok(Status::Protected) };
    if let Some((old, tail)) = text.rsplit_once("<!-- superior ") {
        if let Some((version, _)) = tail.split_once(' ') {
            if let Ok(v) = semver::Version::parse(version) {
                if text == stamp(old, version) && old.starts_with(&format!("---\nname: {name}\n")) {
                    if old == body {
                        return Ok(Status::Installed);
                    }
                    if v <= semver::Version::parse(VERSION)? {
                        return Ok(Status::Outdated);
                    }
                }
            }
        }
    }
    Ok(Status::Protected)
}

#[derive(Default, Debug)]
pub struct Inventory {
    pub missing: usize,
    pub installed: usize,
    pub outdated: usize,
    pub protected: Vec<&'static str>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Install,
    Update,
    Uninstall,
}

/// Resolve existing aliases and retain the final component of a new directory.
fn resolve(path: &Path) -> Result<PathBuf> {
    ensure!(path.is_absolute(), "Use an absolute account path");
    if path.is_symlink() || path.try_exists()? {
        ensure!(path.is_dir(), "Account folder unavailable");
        return Ok(path.canonicalize()?);
    }
    let parent = path.parent().ok_or_else(|| anyhow::anyhow!("Account folder unavailable"))?;
    Ok(resolve(parent)?.join(path.file_name().ok_or_else(|| anyhow::anyhow!("Invalid folder"))?))
}

#[derive(Debug)]
pub struct Location {
    pub labels: Vec<String>,
    pub path: PathBuf,
    pub inventory: Result<Inventory>,
}

pub fn locations(profiles: &[AgentProfile]) -> Vec<Location> {
    let mut list: Vec<Location> = vec![];
    for p in profiles {
        let path = p.data_dir().join("skills");
        let label = p.label();
        let resolved = if !p.builtin && !p.dir.is_dir() {
            Err(anyhow::anyhow!("Account folder unavailable"))
        } else {
            resolve(&path)
        };
        match resolved {
            Ok(path) => {
                if let Some(existing) = list.iter_mut().find(|l| l.path == path) {
                    existing.labels.push(label);
                } else {
                    list.push(Location { labels: vec![label], inventory: scan(&path), path });
                }
            }
            Err(e) => list.push(Location { labels: vec![label], path, inventory: Err(e) }),
        }
    }
    list
}

fn scan(path: &Path) -> Result<Inventory> {
    let mut inv = Inventory::default();
    for &(name, body) in GUIDES {
        match inspect(&path.join(name), name, body)? {
            Status::Missing => inv.missing += 1,
            Status::Installed => inv.installed += 1,
            Status::Outdated => inv.outdated += 1,
            Status::Protected => inv.protected.push(name),
        }
    }
    Ok(inv)
}

pub fn apply(path: &Path, action: Action) -> Result<usize> {
    ensure!(resolve(path)? == path, "Folder changed. Refresh the account list.");
    // An upgrade of the original single-file guide needs all its new siblings.
    if action == Action::Update && scan(path)?.outdated == 0 {
        return Ok(0);
    }
    let mut count = 0;
    for &(name, body) in GUIDES {
        let dir = path.join(name);
        let file = dir.join("SKILL.md");
        let status = inspect(&dir, name, body)?;
        match (action, status) {
            (Action::Uninstall, Status::Installed | Status::Outdated) => {
                fs::remove_file(file)?;
                // Never remove other content in this directory.
                let _ = fs::remove_dir(dir);
            }
            (Action::Install | Action::Update, Status::Missing | Status::Outdated) => {
                fs::create_dir_all(&dir)?;
                ensure!(resolve(&dir)? == dir, "Folder changed during installation");
                let mut temp = tempfile::NamedTempFile::new_in(&dir)?;
                temp.write_all(stamp(body, VERSION).as_bytes())?;
                if status == Status::Missing {
                    temp.persist_noclobber(file)?;
                } else {
                    ensure!(inspect(&dir, name, body)? == Status::Outdated, "Guide changed during installation");
                    temp.persist(file)?;
                }
            }
            _ => continue,
        }
        count += 1;
    }
    Ok(count)
}

pub fn install_cli(data: &Path) -> Result<PathBuf> {
    let path = resolve(&data.join("skills"))?;
    let inv = scan(&path)?;
    ensure!(
        inv.protected.is_empty(),
        "Local files in {}. Installation skipped for this account ({})",
        path.display(),
        inv.protected.join(", ")
    );
    apply(&path, Action::Install)?;
    Ok(path.join("superior/SKILL.md"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{agents::Provider, state::Settings};

    fn account(provider: Provider, dir: PathBuf) -> AgentProfile {
        AgentProfile {
            id: "id".into(),
            name: "work".into(),
            provider,
            dir,
            builtin: false,
            show_usage: false,
            model: None,
        }
    }

    #[test]
    fn accounts_use_distinct_locations_even_with_identical_names() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        let mut profiles = vec![];
        for (i, p) in [Provider::Codex, Provider::Codex, Provider::Claude, Provider::Claude, Provider::Gemini]
            .into_iter()
            .enumerate()
        {
            let dir = root.join(i.to_string());
            fs::create_dir(&dir)?;
            profiles.push(account(p, dir));
        }
        profiles.push(account(Provider::Codex, root.join("absent")));
        let rows = locations(&profiles);
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[4].path, root.join("4/.gemini/skills"));
        assert!(rows[5].inventory.is_err());
        assert_eq!(apply(&rows[1].path, Action::Install)?, 8);
        for (i, row) in rows.iter().enumerate() {
            assert_eq!(row.path.exists(), i == 1)
        }
        assert_eq!(apply(&rows[1].path, Action::Install)?, 0);
        Ok(())
    }

    #[test]
    fn update_and_uninstall_preserve_local_content() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().canonicalize()?.join("skills");
        let defaults: Settings = serde_json::from_str("{}")?;
        assert!(!defaults.auto_update_skills);
        assert_eq!(apply(&path, Action::Update)?, 0);
        assert!(!path.exists());
        fs::create_dir_all(path.join("superior"))?;
        let file = path.join("superior/SKILL.md");
        fs::write(&file, stamp("---\nname: superior\n---\nOld\n", "0.1.0"))?;
        assert_eq!(apply(&path, Action::Update)?, 8);
        assert_eq!(scan(&path)?.installed, 8);
        let edited = fs::read_to_string(&file)?.replace("# Superior", "# Edited");
        fs::write(&file, &edited)?;
        let other = path.join("superior-context/local.txt");
        fs::write(&other, "mine")?;
        let newer = path.join("superior-agents/SKILL.md");
        fs::write(&newer, stamp("---\nname: superior-agents\n---\nFuture\n", "999.0.0"))?;
        assert_eq!(scan(&path)?.protected, ["superior", "superior-agents"]);
        assert_eq!(apply(&path, Action::Install)?, 0);
        assert_eq!(apply(&path, Action::Update)?, 0);
        assert_eq!(apply(&path, Action::Uninstall)?, 6);
        assert_eq!(fs::read_to_string(file)?, edited);
        assert_eq!(fs::read_to_string(other)?, "mine");
        assert!(newer.exists());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn aliases_share_one_row_and_nested_links_are_protected() -> Result<()> {
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        fs::create_dir(root.join("shared"))?;
        let mut profiles = vec![];
        for provider in [Provider::Codex, Provider::Claude] {
            let dir = root.join(provider.key());
            fs::create_dir(&dir)?;
            symlink(root.join("shared"), dir.join("skills"))?;
            profiles.push(account(provider, dir));
        }
        let rows = locations(&profiles);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].labels.len(), 2);
        let path = &rows[0].path;
        symlink(&root, path.join("superior"))?;
        fs::create_dir(path.join("superior-memory"))?;
        symlink(root.join("missing"), path.join("superior-memory/SKILL.md"))?;
        assert_eq!(apply(path, Action::Install)?, 6);
        assert_eq!(apply(path, Action::Uninstall)?, 6);
        assert!(!root.join("SKILL.md").exists());
        assert!(path.join("superior-memory/SKILL.md").is_symlink());
        Ok(())
    }
}
