use crate::project_files::checked_path;
use gpui::ImageFormat;
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
};

const MAX_TEXT: usize = 1024 * 1024;
const MAX_IMAGE: usize = 12 * 1024 * 1024;

pub enum FileContent {
    Text { content: String, snapshot: Snapshot },
    Image(ImageFormat, Vec<u8>),
    Unsupported(&'static str),
}

pub struct Snapshot {
    pub bytes: Vec<u8>,
    bom: bool,
    crlf: bool,
}

impl Snapshot {
    pub fn crlf(&self) -> bool {
        self.crlf
    }

    pub fn bom(&self) -> bool {
        self.bom
    }

    pub fn encode(&self, content: &str) -> Vec<u8> {
        let mut bytes = if self.bom {
            vec![0xEF, 0xBB, 0xBF]
        } else {
            Vec::new()
        };
        if self.crlf {
            bytes.extend_from_slice(
                content
                    .replace("\r\n", "\n")
                    .replace('\n', "\r\n")
                    .as_bytes(),
            );
        } else {
            bytes.extend_from_slice(content.as_bytes());
        }
        bytes
    }
}

fn file(path: &Path) -> io::Result<File> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(io::Error::other(
            "Only regular files can be opened in the editor.",
        ));
    }
    File::open(path)
}

pub fn load(root: &Path, relative: &Path) -> io::Result<FileContent> {
    let path = checked_path(root, relative)?;
    let format = match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => Some(ImageFormat::Png),
        Some("jpg" | "jpeg") => Some(ImageFormat::Jpeg),
        Some("webp") => Some(ImageFormat::Webp),
        Some("bmp") => Some(ImageFormat::Bmp),
        _ => None,
    };
    let limit = if format.is_some() {
        MAX_IMAGE
    } else {
        MAX_TEXT
    };
    let mut bytes = Vec::new();
    file(&path)?
        .take((limit + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Ok(FileContent::Unsupported(
            "This file is too large to open here.",
        ));
    }
    if let Some(format) = format {
        return Ok(FileContent::Image(format, bytes));
    }
    let stripped = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    let Ok(text) = std::str::from_utf8(stripped) else {
        return Ok(FileContent::Unsupported(
            "This file is not UTF-8 text or a supported image.",
        ));
    };
    if text.contains('\0') {
        return Ok(FileContent::Unsupported(
            "This binary file has no built-in preview.",
        ));
    }
    let bom = stripped.len() != bytes.len();
    let crlf = text.contains("\r\n")
        && text.bytes().filter(|&b| b == b'\n').count() == text.matches("\r\n").count();
    let content = if crlf {
        text.replace("\r\n", "\n")
    } else {
        text.to_owned()
    };
    Ok(FileContent::Text {
        content,
        snapshot: Snapshot { bytes, bom, crlf },
    })
}

pub fn save(root: &Path, relative: &Path, expected: &[u8], bytes: &[u8]) -> io::Result<()> {
    if bytes.len() > MAX_TEXT {
        return Err(io::Error::other(
            "This edit exceeds the 1 MiB editor limit.",
        ));
    }
    let path = checked_path(root, relative)?;
    let permissions = fs::symlink_metadata(&path)?.permissions();
    if permissions.readonly() {
        return Err(io::Error::other("This file is read-only."));
    }
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Missing parent folder."))?;
    let mut incoming = tempfile::NamedTempFile::new_in(parent)?;
    incoming.write_all(bytes)?;
    incoming.as_file().set_permissions(permissions)?;
    incoming.as_file().sync_all()?;

    let mut current = Vec::new();
    file(&path)?
        .take((expected.len() + 1) as u64)
        .read_to_end(&mut current)?;
    if current != expected {
        return Err(io::Error::other(
            "The file changed on disk. Copy your edits before reloading.",
        ));
    }
    incoming.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_utf8_with_its_original_bom_and_line_endings() {
        let dir = tempfile::tempdir().unwrap();
        let name = Path::new("notes.txt");
        fs::write(dir.path().join(name), b"\xef\xbb\xbfHello\r\n").unwrap();
        let FileContent::Text { content, snapshot } = load(dir.path(), name).unwrap() else {
            panic!("text expected")
        };
        assert_eq!(content, "Hello\n");
        save(
            dir.path(),
            name,
            &snapshot.bytes,
            &snapshot.encode("Edited\n"),
        )
        .unwrap();
        assert_eq!(
            fs::read(dir.path().join(name)).unwrap(),
            b"\xef\xbb\xbfEdited\r\n"
        );
    }

    #[test]
    fn save_preserves_changes_made_outside_the_editor() {
        let dir = tempfile::tempdir().unwrap();
        let name = Path::new("notes.txt");
        fs::write(dir.path().join(name), "changed by an agent").unwrap();
        assert!(save(dir.path(), name, b"old content", b"edited").is_err());
        assert_eq!(
            fs::read_to_string(dir.path().join(name)).unwrap(),
            "changed by an agent"
        );
    }

    #[test]
    fn binary_and_oversized_files_are_not_editable() {
        let dir = tempfile::tempdir().unwrap();
        for (name, bytes) in [
            ("binary", vec![0, 1, 2]),
            ("large", vec![b'x'; MAX_TEXT + 1]),
        ] {
            fs::write(dir.path().join(name), bytes).unwrap();
            assert!(matches!(
                load(dir.path(), Path::new(name)).unwrap(),
                FileContent::Unsupported(_)
            ));
        }
    }
}
