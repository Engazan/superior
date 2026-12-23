//! Docker Compose projects that run from a folder. Docker keeps the mount
//! points of a running container (`vendor/` of a named volume) with a
//! "deny delete" ACL, so a worktree with running containers cannot be deleted.

use crate::process::background_command;
use std::path::{Path, PathBuf};

/// The docker CLI. An app opened from the Finder has a short PATH, so look in
/// the usual install folders too.
fn docker() -> Option<PathBuf> {
    let home = crate::state::home_dir();
    let on_path = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).map(|d| d.join("docker")).collect::<Vec<_>>())
        .unwrap_or_default();
    on_path
        .into_iter()
        .chain([
            PathBuf::from("/usr/local/bin/docker"),
            PathBuf::from("/opt/homebrew/bin/docker"),
            home.join(".docker/bin/docker"),
            home.join(".orbstack/bin/docker"),
            PathBuf::from("/Applications/Docker.app/Contents/Resources/bin/docker"),
        ])
        .find(|p| p.is_file())
}

/// Names of the Compose projects with running containers started in `dir`.
/// Empty when Docker is not installed or not running.
pub fn compose_projects(dir: &Path) -> Vec<String> {
    let Some(docker) = docker() else { return Vec::new() };
    let mut dirs = vec![dir.to_path_buf()];
    if let Ok(canonical) = dir.canonicalize() {
        if canonical != dir {
            dirs.push(canonical);
        }
    }
    let mut projects = Vec::new();
    for dir in dirs {
        let filter = format!("label=com.docker.compose.project.working_dir={}", dir.display());
        let Ok(out) = background_command(&docker)
            .args(["ps", "--filter", &filter, "--format", "{{.Label \"com.docker.compose.project\"}}"])
            .output()
        else {
            continue;
        };
        if out.status.success() {
            projects.extend(project_names(&String::from_utf8_lossy(&out.stdout)));
        }
    }
    projects.sort();
    projects.dedup();
    projects
}

/// Like `docker compose down`: stop and remove the project's containers and
/// networks; with `volumes`, its volumes too (the database, `vendor/`). Plain
/// docker commands find them by the Compose labels, so the compose plugin and
/// the compose file are not needed.
pub fn compose_down(project: &str, volumes: bool) -> Result<(), String> {
    let docker = docker().ok_or("Docker is not installed.")?;
    let run = |args: &[&str]| -> Result<Vec<String>, String> {
        let out = background_command(&docker).args(args).output().map_err(|e| format!("Cannot run docker: {e}"))?;
        if out.status.success() {
            Ok(project_names(&String::from_utf8_lossy(&out.stdout)))
        } else {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(if err.is_empty() { format!("docker {} failed.", args[0]) } else { err })
        }
    };
    let label = format!("label=com.docker.compose.project={project}");
    let containers = run(&["ps", "-aq", "--filter", &label])?;
    if !containers.is_empty() {
        run(&[&["rm", "-f"][..], &containers.iter().map(String::as_str).collect::<Vec<_>>()].concat())?;
    }
    let networks = run(&["network", "ls", "-q", "--filter", &label])?;
    if !networks.is_empty() {
        run(&[&["network", "rm"][..], &networks.iter().map(String::as_str).collect::<Vec<_>>()].concat())?;
    }
    if volumes {
        let names = run(&["volume", "ls", "-q", "--filter", &label])?;
        if !names.is_empty() {
            run(&[&["volume", "rm"][..], &names.iter().map(String::as_str).collect::<Vec<_>>()].concat())?;
        }
    }
    Ok(())
}

fn project_names(output: &str) -> Vec<String> {
    let mut names: Vec<String> = output.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
    names.sort();
    names.dedup();
    names
}

#[cfg(test)]
mod tests {
    #[test]
    fn one_name_per_project() {
        assert_eq!(super::project_names("wt-1\nwt-1\n\n other \n"), ["other", "wt-1"]);
        assert!(super::project_names("").is_empty());
    }
}
