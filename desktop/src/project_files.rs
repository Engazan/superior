use crate::gitdata;
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    fs::{self, File, OpenOptions},
    io,
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub directory: bool,
    pub link: bool,
    pub file: bool,
}

impl Entry {
    pub fn name(&self) -> &OsStr {
        self.path.file_name().unwrap_or_default()
    }

    pub fn folder(&self) -> &Path {
        if self.directory {
            &self.path
        } else {
            self.path.parent().unwrap_or(Path::new(""))
        }
    }
}

fn metadata_name(name: &OsStr) -> bool {
    name.eq_ignore_ascii_case(".git")
}

pub(crate) fn checked_path(root: &Path, path: &Path) -> io::Result<PathBuf> {
    let root = root.canonicalize()?;
    let mut resolved = root.clone();
    for component in path.components() {
        let Component::Normal(name) = component else {
            return Err(io::Error::other("Choose a path inside the workspace."));
        };
        if metadata_name(name) {
            return Err(io::Error::other("Git metadata is managed by Git."));
        }
        // Never follow directory symlinks. The workspace root itself can be an
        // alias chosen by the user.
        if fs::symlink_metadata(&resolved)?.file_type().is_symlink() {
            return Err(io::Error::other(
                "A symbolic link cannot be used as a folder.",
            ));
        }
        resolved.push(name);
    }
    if path.as_os_str().is_empty() {
        return Ok(root);
    }
    let parent = resolved
        .parent()
        .ok_or_else(|| io::Error::other("Missing parent folder."))?
        .canonicalize()?;
    if !parent.starts_with(root) {
        return Err(io::Error::other("Choose a path inside the workspace."));
    }
    Ok(parent.join(resolved.file_name().unwrap_or_default()))
}

pub fn read_dir(root: &Path, relative: &Path) -> io::Result<Vec<Entry>> {
    let directory = checked_path(root, relative)?;
    if fs::symlink_metadata(&directory)?.file_type().is_symlink()
        || !directory.canonicalize()?.starts_with(root.canonicalize()?)
    {
        return Err(io::Error::other(
            "A symbolic link cannot be used as a folder.",
        ));
    }
    let mut entries = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let name = entry.file_name();
        if metadata_name(&name) {
            continue;
        }
        let kind = entry.file_type()?;
        entries.push(Entry {
            path: relative.join(name),
            directory: kind.is_dir(),
            link: kind.is_symlink(),
            file: kind.is_file(),
        });
    }
    entries.sort_by_cached_key(|entry| {
        (
            !entry.directory,
            entry.name().to_string_lossy().to_lowercase(),
            entry.name().to_owned(),
        )
    });
    Ok(entries)
}

fn valid_name(name: &str) -> io::Result<&OsStr> {
    let path = Path::new(name);
    if name.trim().is_empty()
        || name.contains(['/', '\\', ':', '\0'])
        || name.chars().any(char::is_control)
        || !matches!(
            path.components().collect::<Vec<_>>().as_slice(),
            [Component::Normal(_)]
        )
        || metadata_name(path.as_os_str())
    {
        return Err(io::Error::other("Enter a single file or folder name."));
    }
    // Windows strips trailing dots and spaces and treats these names as devices.
    #[cfg(windows)]
    {
        let stem = name
            .split('.')
            .next()
            .unwrap_or("")
            .trim_end()
            .to_ascii_uppercase();
        if name.ends_with(['.', ' '])
            || name.contains(['<', '>', '"', '|', '?', '*'])
            || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem.chars().count() == 4
                && stem.ends_with([
                    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³',
                ])
        {
            return Err(io::Error::other("This name is reserved on Windows."));
        }
    }
    Ok(path.as_os_str())
}

pub enum Action {
    Create {
        folder: PathBuf,
        name: String,
        directory: bool,
    },
    Rename {
        source: PathBuf,
        name: String,
    },
    Move {
        source: PathBuf,
        folder: PathBuf,
    },
    Duplicate {
        source: PathBuf,
    },
}

impl Action {
    pub fn run(self, root: &Path) -> io::Result<PathBuf> {
        match self {
            Self::Create {
                folder,
                name,
                directory,
            } => {
                let relative = folder.join(valid_name(&name)?);
                let path = checked_path(root, &relative)?;
                if directory {
                    fs::create_dir(path)?;
                } else {
                    OpenOptions::new().write(true).create_new(true).open(path)?;
                }
                Ok(relative)
            }
            Self::Rename { source, name } => {
                let destination = source.with_file_name(valid_name(&name)?);
                relocate(root, &source, destination)
            }
            Self::Move { source, folder } => {
                let name = source
                    .file_name()
                    .ok_or_else(|| io::Error::other("Choose a file or folder."))?;
                let destination = folder.join(name);
                relocate(root, &source, destination)
            }
            Self::Duplicate { source } => duplicate(root, &source),
        }
    }
}

fn relocate(root: &Path, source: &Path, destination: PathBuf) -> io::Result<PathBuf> {
    if source.as_os_str().is_empty() {
        return Err(io::Error::other("Choose a file or folder."));
    }
    let from = checked_path(root, source)?;
    if source != destination {
        if destination.starts_with(source) {
            return Err(io::Error::other("A folder cannot be moved inside itself."));
        }
        let to = checked_path(root, &destination)?;
        rename_without_replacing(&from, &to)?;
    }
    Ok(destination)
}

fn duplicate(root: &Path, source: &Path) -> io::Result<PathBuf> {
    let from = checked_path(root, source)?;
    if !fs::symlink_metadata(&from)?.is_file() {
        return Err(io::Error::other("Select a regular file to duplicate."));
    }
    let mut input = File::open(&from)?;
    let permissions = input.metadata()?.permissions();
    for index in 1..=1000 {
        let mut name = OsString::from(source.file_stem().unwrap_or_default());
        name.push(" copy");
        if index > 1 {
            name.push(format!(" {index}"));
        }
        if let Some(ext) = source.extension() {
            name.push(".");
            name.push(ext);
        }
        let relative = source.with_file_name(name);
        let path = checked_path(root, &relative)?;
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut output) => {
                let result = io::copy(&mut input, &mut output)
                    .and_then(|_| output.set_permissions(permissions));
                drop(output);
                if let Err(error) = result {
                    let _ = fs::remove_file(path);
                    return Err(error);
                }
                return Ok(relative);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::other("Could not find a free name for the copy."))
}

#[cfg(unix)]
fn rename_without_replacing(from: &Path, to: &Path) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};

    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    // Use the OS no-replace operation so a destination created concurrently
    // cannot be overwritten.
    #[cfg(target_os = "macos")]
    let status = unsafe {
        libc::renameatx_np(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_EXCL,
        )
    };
    #[cfg(target_os = "linux")]
    let status = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if status == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(windows)]
fn rename_without_replacing(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileW(from: *const u16, to: *const u16) -> i32;
    }

    let from: Vec<_> = from.as_os_str().encode_wide().chain([0]).collect();
    let to: Vec<_> = to.as_os_str().encode_wide().chain([0]).collect();
    if unsafe { MoveFileW(from.as_ptr(), to.as_ptr()) } != 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

pub fn git_marks(root: &Path) -> HashMap<PathBuf, char> {
    let Ok(prefix) = crate::git::run(root, &["rev-parse", "--show-prefix"]) else {
        return HashMap::new();
    };
    let prefix = Path::new(prefix.trim_end_matches(['\r', '\n']));
    let Ok(changes) = gitdata::status(root) else {
        return HashMap::new();
    };
    let mut marks = HashMap::new();
    for change in changes {
        let Ok(path) = Path::new(&change.path).strip_prefix(prefix) else {
            continue;
        };
        marks.insert(path.to_owned(), change.status);
        for parent in path
            .ancestors()
            .skip(1)
            .take_while(|path| !path.as_os_str().is_empty())
        {
            marks
                .entry(parent.to_owned())
                .and_modify(|status| {
                    if *status != change.status {
                        *status = 'M';
                    }
                })
                .or_insert(change.status);
        }
    }
    marks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_folders_first_and_skips_git_metadata() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join(".git")).unwrap();
        fs::create_dir(root.path().join("src")).unwrap();
        fs::write(root.path().join("a.txt"), "hello").unwrap();
        let entries = read_dir(root.path(), Path::new("")).unwrap();
        assert_eq!(
            entries.iter().map(Entry::name).collect::<Vec<_>>(),
            ["src", "a.txt"]
        );
    }

    #[test]
    fn git_marks_use_paths_relative_to_the_explorer_root() {
        let root = tempfile::tempdir().unwrap();
        crate::git::run(root.path(), &["init", "-q"]).unwrap();
        let project = root.path().join("project");
        fs::create_dir_all(project.join("src")).unwrap();
        fs::write(project.join("src/main.rs"), "").unwrap();
        fs::write(root.path().join("outside.txt"), "").unwrap();

        let marks = git_marks(&project);
        assert_eq!(marks.get(Path::new("src/main.rs")), Some(&'?'));
        assert_eq!(marks.get(Path::new("src")), Some(&'?'));
        assert!(!marks.contains_key(Path::new("outside.txt")));
    }

    #[test]
    fn file_actions_do_not_replace_existing_items() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("a.txt"), "new").unwrap();
        fs::write(root.path().join("b.txt"), "old").unwrap();
        assert!(Action::Create {
            folder: PathBuf::new(),
            name: "b.txt".into(),
            directory: false
        }
        .run(root.path())
        .is_err());
        assert!(Action::Rename {
            source: "a.txt".into(),
            name: "b.txt".into()
        }
        .run(root.path())
        .is_err());
        assert_eq!(
            fs::read_to_string(root.path().join("b.txt")).unwrap(),
            "old"
        );
        assert_eq!(
            Action::Duplicate {
                source: "a.txt".into()
            }
            .run(root.path())
            .unwrap(),
            Path::new("a copy.txt")
        );
        fs::create_dir(root.path().join("folder")).unwrap();
        assert_eq!(
            Action::Move {
                source: "a.txt".into(),
                folder: "folder".into()
            }
            .run(root.path())
            .unwrap(),
            Path::new("folder/a.txt")
        );
    }

    #[cfg(unix)]
    #[test]
    fn rejects_parent_paths_and_directory_symlinks() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), root.path().join("link")).unwrap();
        assert!(read_dir(root.path(), Path::new("..")).is_err());
        assert!(read_dir(root.path(), Path::new("link")).is_err());
        assert!(Action::Create {
            folder: "link".into(),
            name: "escaped".into(),
            directory: false
        }
        .run(root.path())
        .is_err());
        assert!(!outside.path().join("escaped").exists());
    }
}
