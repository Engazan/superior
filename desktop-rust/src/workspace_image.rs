//! Workspace images: a copy of the chosen file in the app folder, or two
//! initials when there is no image.

use crate::state::app_dir;
use std::fs;
use std::path::{Path, PathBuf};

pub const EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "svg"];

/// Two letters for a name: the first letters of the first two words, or
/// the first two letters of a single word.
pub fn initials(name: &str) -> String {
    let words = words(name);
    let letters: String = match words.as_slice() {
        [] => String::new(),
        [one] => one.chars().take(2).collect(),
        [first, second, ..] => first.chars().take(1).chain(second.chars().take(1)).collect(),
    };
    letters.to_uppercase()
}

/// Split on separators and on camelCase humps ("BlackOrbit" → Black, Orbit).
fn words(name: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut prev_lower = false;
    for c in name.chars() {
        if !c.is_alphanumeric() {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            prev_lower = false;
            continue;
        }
        if c.is_uppercase() && prev_lower {
            words.push(std::mem::take(&mut current));
        }
        prev_lower = c.is_lowercase();
        current.push(c);
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

/// Copy `source` into the app folder. A new name each time makes the
/// image cache show the new picture.
pub fn store(workspace: &str, source: &Path) -> Result<PathBuf, String> {
    let ext = source
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .filter(|e| EXTENSIONS.contains(&e.as_str()))
        .ok_or_else(|| format!("Use an image file ({}).", EXTENSIONS.join(", ")))?;
    let dir = app_dir().join("images");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let short: String = uuid::Uuid::new_v4().simple().to_string().chars().take(8).collect();
    let target = dir.join(format!("{workspace}-{short}.{ext}"));
    fs::copy(source, &target).map_err(|e| format!("Cannot copy the image: {e}"))?;
    Ok(target)
}

/// Delete an image copy; only files inside the app's image folder.
pub fn discard(path: &Path) {
    if path.starts_with(app_dir().join("images")) {
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_from_words_or_one_word() {
        assert_eq!(initials("desktop-rust"), "DR");
        assert_eq!(initials("superior"), "SU");
        assert_eq!(initials("My cool app"), "MC");
        assert_eq!(initials("x"), "X");
        assert_eq!(initials("BlackOrbitOnline"), "BO");
        assert_eq!(initials("--"), "");
    }

    #[test]
    fn store_rejects_non_images() {
        assert!(store("ws", Path::new("/tmp/notes.txt")).is_err());
    }
}
