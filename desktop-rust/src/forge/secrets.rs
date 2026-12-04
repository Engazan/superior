//! Integration tokens. macOS: the login keychain through `/usr/bin/security`
//! (commands go over stdin, so the token never shows in a process list).
//! Elsewhere: a JSON file readable only by the user.

const SERVICE: &str = "superior-rust.integration";

/// Tokens are printable ASCII without quotes, backslashes or spaces.
pub fn valid_token(token: &str) -> bool {
    !token.is_empty() && token.len() <= 512 && token.chars().all(|c| c.is_ascii_graphic() && c != '"' && c != '\\')
}

#[cfg(target_os = "macos")]
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

#[cfg(target_os = "macos")]
pub fn store(id: &str, token: &str) -> Result<(), String> {
    use std::io::Write;
    if !valid_id(id) || !valid_token(token) {
        return Err("The token has characters that are not allowed.".into());
    }
    let mut child = std::process::Command::new("/usr/bin/security")
        .arg("-i")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let line = format!("add-generic-password -U -s {SERVICE} -a {id} -w \"{token}\"\n");
    child.stdin.take().ok_or("no stdin")?.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let err = String::from_utf8_lossy(&out.stderr);
    if out.status.success() && !err.contains("error") {
        Ok(())
    } else {
        Err(format!("Cannot save the token in the keychain: {}", err.trim()))
    }
}

#[cfg(target_os = "macos")]
pub fn load(id: &str) -> Option<String> {
    if !valid_id(id) {
        return None;
    }
    let out = std::process::Command::new("/usr/bin/security")
        .args(["find-generic-password", "-s", SERVICE, "-a", id, "-w"])
        .output()
        .ok()?;
    let token = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && !token.is_empty()).then_some(token)
}

#[cfg(target_os = "macos")]
pub fn delete(id: &str) {
    if valid_id(id) {
        let _ = std::process::Command::new("/usr/bin/security")
            .args(["delete-generic-password", "-s", SERVICE, "-a", id])
            .output();
    }
}

#[cfg(not(target_os = "macos"))]
mod file {
    use std::collections::HashMap;
    use std::path::PathBuf;

    fn path() -> PathBuf {
        crate::state::app_dir().join("tokens.json")
    }

    pub fn read() -> HashMap<String, String> {
        std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn write(map: &HashMap<String, String>) -> Result<(), String> {
        let path = path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let data = serde_json::to_vec(map).map_err(|e| e.to_string())?;
        std::fs::write(&path, data).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }
}

#[cfg(not(target_os = "macos"))]
pub fn store(id: &str, token: &str) -> Result<(), String> {
    if !valid_token(token) {
        return Err("The token has characters that are not allowed.".into());
    }
    let mut map = file::read();
    map.insert(id.to_string(), token.to_string());
    file::write(&map)
}

#[cfg(not(target_os = "macos"))]
pub fn load(id: &str) -> Option<String> {
    file::read().remove(id)
}

#[cfg(not(target_os = "macos"))]
pub fn delete(id: &str) {
    let mut map = file::read();
    if map.remove(id).is_some() {
        let _ = file::write(&map);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn token_characters() {
        assert!(super::valid_token("ghp_abcDEF123"));
        assert!(super::valid_token("glpat-xyz.1"));
        assert!(!super::valid_token("a b"));
        assert!(!super::valid_token("a\"b"));
        assert!(!super::valid_token(""));
    }
}
