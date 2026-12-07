//! The `superior` command on PATH: in Superior panes, and (Unix) as a
//! link in `~/.local/bin` for any terminal.

use std::path::PathBuf;

/// The program to run as `superior`. An AppImage runs from a temporary
/// mount, so the AppImage file itself is used.
pub fn program() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE").filter(|p| !p.is_empty()).map(PathBuf::from).or_else(|| std::env::current_exe().ok())
}

/// PATH for a new pane: the program's folder first, when it is a stable
/// folder that PATH does not already have.
pub fn pane_path() -> Option<String> {
    if std::env::var_os("APPIMAGE").is_some() {
        return None;
    }
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let current = std::env::var_os("PATH").unwrap_or_default();
    let mut paths: Vec<PathBuf> = std::env::split_paths(&current).collect();
    if paths.contains(&dir) {
        return None;
    }
    paths.insert(0, dir);
    std::env::join_paths(paths).ok()?.into_string().ok()
}

/// Where the link goes.
pub fn link_path() -> PathBuf {
    crate::state::home_dir().join(".local").join("bin").join("superior")
}

/// The link exists and points to this app.
pub fn installed() -> bool {
    match (std::fs::read_link(link_path()), program()) {
        (Ok(target), Some(program)) => target == program,
        _ => false,
    }
}

/// Make `~/.local/bin/superior` point to this app. An old link is
/// replaced; a real file of that name is kept.
#[cfg(unix)]
pub fn install() -> Result<PathBuf, String> {
    let program = program().ok_or("Cannot find the Superior program.")?;
    let link = link_path();
    std::fs::create_dir_all(link.parent().expect("link has a folder")).map_err(|e| e.to_string())?;
    match std::fs::symlink_metadata(&link) {
        Ok(meta) if meta.file_type().is_symlink() => std::fs::remove_file(&link).map_err(|e| e.to_string())?,
        Ok(_) => return Err(format!("{} exists and is not a link. Remove it first.", link.display())),
        Err(_) => {}
    }
    std::os::unix::fs::symlink(&program, &link).map_err(|e| e.to_string())?;
    Ok(link)
}

#[cfg(test)]
mod tests {
    #[test]
    fn pane_path_starts_with_the_program_folder() {
        let dir = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
        if let Some(path) = super::pane_path() {
            assert_eq!(std::env::split_paths(&path).next(), Some(dir));
        }
    }
}
