//! Files for agents: shell-safe paths for dropped files, and images from the
//! clipboard saved as files (agents take an image path as an attachment).

use gpui::{ClipboardEntry, ClipboardItem, ImageFormat};
use std::path::{Path, PathBuf};

/// One path as a single shell word: plain when safe, else single quoted.
pub fn shell_quote(path: &Path) -> String {
    let s = path.to_string_lossy();
    let safe = !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "/._-+,:@%".contains(c));
    if safe {
        s.into_owned()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

/// Paths separated by spaces, with a trailing space so typing can go on.
pub fn quote_paths(paths: &[PathBuf]) -> String {
    let mut out = paths.iter().map(|p| shell_quote(p)).collect::<Vec<_>>().join(" ");
    if !out.is_empty() {
        out.push(' ');
    }
    out
}

fn extension(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Webp => "webp",
        ImageFormat::Gif => "gif",
        ImageFormat::Svg => "svg",
        ImageFormat::Bmp => "bmp",
        ImageFormat::Tiff => "tiff",
        ImageFormat::Ico => "ico",
        ImageFormat::Pnm => "pnm",
    }
}

/// Folder for pasted images; inside the system temp folder.
fn paste_dir() -> PathBuf {
    std::env::temp_dir().join("superior-paste")
}

/// Save the first image of a clipboard item; `None` when it has no image.
pub fn save_clipboard_image(item: &ClipboardItem) -> Option<PathBuf> {
    let image = item.entries().iter().find_map(|e| match e {
        ClipboardEntry::Image(image) => Some(image),
        _ => None,
    })?;
    let dir = paste_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let short: String = uuid::Uuid::new_v4().simple().to_string().chars().take(8).collect();
    let path = dir.join(format!("pasted-{short}.{}", extension(image.format)));
    std::fs::write(&path, &image.bytes).ok()?;
    Some(path)
}

/// File types an agent can view as an image.
pub fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["png", "jpg", "jpeg", "gif", "webp", "bmp", "tiff", "svg"].contains(&e.to_ascii_lowercase().as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_only_when_needed() {
        assert_eq!(shell_quote(Path::new("/tmp/a.png")), "/tmp/a.png");
        assert_eq!(shell_quote(Path::new("/tmp/my file.png")), "'/tmp/my file.png'");
        assert_eq!(shell_quote(Path::new("/tmp/it's.png")), r"'/tmp/it'\''s.png'");
        assert_eq!(quote_paths(&[PathBuf::from("/a"), PathBuf::from("/b c")]), "/a '/b c' ");
        assert_eq!(quote_paths(&[]), "");
    }

    #[test]
    fn image_types() {
        assert!(is_image(Path::new("/x/Shot.PNG")));
        assert!(!is_image(Path::new("/x/notes.txt")));
    }
}
