//! Images a phone attaches to a prompt. They come in base64 parts with
//! `upload.put`, are saved to a temp folder, and `terminal.submit` pastes
//! their paths, so the agent reads them as attachments.

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Longest base64 part (the relay takes 180 000 characters per packet).
pub const MAX_PART: usize = 120_000;
/// Largest image.
pub const MAX_BYTES: usize = 10 * 1024 * 1024;
/// Most images in one prompt.
pub const MAX_FILES: usize = 5;
/// Unfinished or unused uploads a phone may have.
const MAX_OPEN: usize = 10;
/// Files older than this are deleted when the app starts.
const KEEP_SECS: u64 = 24 * 3600;

/// Folder for phone images; inside the system temp folder.
pub fn upload_dir() -> PathBuf {
    std::env::temp_dir().join("superior-phone")
}

fn extension(mime: &str) -> Option<&'static str> {
    match mime {
        "image/png" => Some("png"),
        "image/jpeg" => Some("jpg"),
        "image/webp" => Some("webp"),
        "image/gif" => Some("gif"),
        _ => None,
    }
}

fn valid_id(id: &str) -> bool {
    uuid::Uuid::parse_str(id).is_ok()
}

struct Upload {
    path: PathBuf,
    next: u64,
    bytes: usize,
    done: bool,
    order: u64,
}

/// Uploads per (device, upload id).
#[derive(Default)]
pub struct Uploads {
    open: HashMap<(String, String), Upload>,
    counter: u64,
}

impl Uploads {
    /// Add one part. Parts come in order; `last` closes the file.
    pub fn put(&mut self, dir: &Path, device: &str, msg: &Value) -> Result<Value, String> {
        let id = msg["uploadId"].as_str().filter(|id| valid_id(id)).ok_or("invalid_upload")?;
        let part = msg["part"].as_u64().ok_or("invalid_upload")?;
        let data = msg["data"].as_str().filter(|d| d.len() <= MAX_PART).ok_or("invalid_upload")?;
        let bytes = STANDARD.decode(data).map_err(|_| "invalid_upload")?;
        let key = (device.to_string(), id.to_string());
        if part == 0 {
            if self.open.contains_key(&key) {
                return Err("invalid_upload".into());
            }
            let ext = msg["mime"].as_str().and_then(extension).ok_or("unsupported_image")?;
            self.forget_oldest(device);
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            self.counter += 1;
            let upload = Upload { path: dir.join(format!("phone-{id}.{ext}")), next: 0, bytes: 0, done: false, order: self.counter };
            self.open.insert(key.clone(), upload);
        }
        let upload = self.open.get_mut(&key).filter(|u| !u.done && u.next == part).ok_or("invalid_upload")?;
        upload.bytes += bytes.len();
        if upload.bytes > MAX_BYTES {
            let path = upload.path.clone();
            self.open.remove(&key);
            let _ = std::fs::remove_file(path);
            return Err("image_too_large".into());
        }
        let mut options = std::fs::OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let written = options.open(&upload.path).and_then(|mut f| f.write_all(&bytes));
        if let Err(err) = written {
            let path = upload.path.clone();
            self.open.remove(&key);
            let _ = std::fs::remove_file(path);
            return Err(err.to_string());
        }
        upload.next += 1;
        upload.done = msg["last"] == json!(true);
        Ok(json!({ "type": "upload", "uploadId": id, "received": upload.bytes, "done": upload.done }))
    }

    /// The finished files of `ids`, for one prompt. They leave the list.
    pub fn take(&mut self, device: &str, ids: &[String]) -> Result<Vec<PathBuf>, String> {
        if ids.len() > MAX_FILES {
            return Err("too_many_files".into());
        }
        let keys: Vec<(String, String)> = ids.iter().map(|id| (device.to_string(), id.clone())).collect();
        if !keys.iter().all(|k| self.open.get(k).is_some_and(|u| u.done)) {
            return Err("invalid_upload".into());
        }
        Ok(keys.iter().filter_map(|k| self.open.remove(k)).map(|u| u.path).collect())
    }

    /// Keep at most `MAX_OPEN - 1` uploads of a device before a new one.
    fn forget_oldest(&mut self, device: &str) {
        while self.open.keys().filter(|(d, _)| d == device).count() >= MAX_OPEN {
            let oldest = self.open.iter().filter(|((d, _), _)| d == device).min_by_key(|(_, u)| u.order).map(|(k, _)| k.clone());
            let Some(key) = oldest else { break };
            if let Some(u) = self.open.remove(&key) {
                if !u.done {
                    let _ = std::fs::remove_file(u.path);
                }
            }
        }
    }
}

/// Delete phone images from earlier days.
pub fn clean_old(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let old = entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age.as_secs() > KEEP_SECS);
        if old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "11111111-1111-4111-8111-111111111111";

    fn part(part: u64, last: bool, data: &[u8]) -> Value {
        json!({ "uploadId": ID, "part": part, "last": last, "mime": "image/png", "data": STANDARD.encode(data) })
    }

    #[test]
    fn parts_join_in_order_and_files_are_taken_once() {
        let dir = std::env::temp_dir().join(format!("superior-phone-test-{}", uuid::Uuid::new_v4()));
        let mut u = Uploads::default();
        assert!(u.put(&dir, "d", &part(1, false, b"x")).is_err(), "a first part 1 is refused");
        u.put(&dir, "d", &part(0, false, b"ab")).unwrap();
        assert!(u.put(&dir, "d", &part(2, true, b"z")).is_err(), "a gap is refused");
        assert!(u.take("d", &[ID.to_string()]).is_err(), "an open upload cannot be sent");
        u.put(&dir, "d", &part(1, true, b"cd")).unwrap();
        assert!(u.take("other", &[ID.to_string()]).is_err(), "another phone cannot use it");
        let files = u.take("d", &[ID.to_string()]).unwrap();
        assert_eq!(std::fs::read(&files[0]).unwrap(), b"abcd");
        assert!(files[0].to_string_lossy().ends_with(".png"));
        assert!(u.take("d", &[ID.to_string()]).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn bad_uploads_are_refused() {
        let dir = std::env::temp_dir().join(format!("superior-phone-test-{}", uuid::Uuid::new_v4()));
        let mut u = Uploads::default();
        let mut svg = part(0, true, b"<svg/>");
        svg["mime"] = json!("image/svg+xml");
        assert_eq!(u.put(&dir, "d", &svg).unwrap_err(), "unsupported_image");
        let mut bad = part(0, true, b"x");
        bad["uploadId"] = json!("../../etc/passwd");
        assert!(u.put(&dir, "d", &bad).is_err());
        let mut long = part(0, true, b"x");
        long["data"] = json!("A".repeat(MAX_PART + 4));
        assert!(u.put(&dir, "d", &long).is_err());
        assert!(u.take("d", &vec![ID.to_string(); MAX_FILES + 1]).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
