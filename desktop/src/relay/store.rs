//! Relay settings and paired phones, in the same JSON shape as the
//! Electron app's `mobile-relay.json` (so its pairing can be imported).
//! The file holds secrets: it is written with mode 0600.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const DEFAULT_RELAY: &str = "wss://superior-relay.engazan.eu";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    /// The name the user gave the phone in Settings → Mobile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The phone's own name, model and system, as the phone sends them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os: Option<String>,
    pub master: String,
    pub created_at: i64,
    #[serde(default)]
    pub paired: bool,
    #[serde(default)]
    pub processed_inputs: Vec<String>,
    #[serde(default)]
    pub last_phone_seq: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub url: String,
    pub host_id: String,
    pub host_token: String,
    #[serde(default)]
    pub devices: Vec<Device>,
    /// Push to phones when an agent waits or is done.
    #[serde(default = "yes")]
    pub notify: bool,
    /// Also push "done" after a turn the agent started itself.
    #[serde(default)]
    pub notify_self_started: bool,
    /// The user's own push text; empty lines keep the default text.
    #[serde(default)]
    pub push_text: PushText,
}

/// The title and message of the "waiting" and "done" pushes, as the user
/// wrote them. An empty line keeps the relay's default text in the
/// phone's language.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PushText {
    pub waiting_title: String,
    pub waiting_body: String,
    pub done_title: String,
    pub done_body: String,
}

/// The longest push title and message the relay accepts, in characters.
pub const PUSH_TITLE_MAX: usize = 80;
pub const PUSH_BODY_MAX: usize = 200;

impl PushText {
    pub fn is_default(&self) -> bool {
        *self == PushText::default()
    }

    /// The four lines in form order: waiting title, waiting message, done title, done message.
    pub fn lines(&self) -> [&String; 4] {
        [&self.waiting_title, &self.waiting_body, &self.done_title, &self.done_body]
    }

    pub fn line_mut(&mut self, index: usize) -> &mut String {
        match index {
            0 => &mut self.waiting_title,
            1 => &mut self.waiting_body,
            2 => &mut self.done_title,
            _ => &mut self.done_body,
        }
    }
}

/// A push line with `{workspace}` and `{terminal}` filled in, without
/// control characters and cut to `max` characters. `None` for an empty
/// line, so the relay uses its default text.
pub fn fill_push_line(template: &str, workspace: &str, terminal: &str, max: usize) -> Option<String> {
    let filled = template.replace("{workspace}", workspace).replace("{terminal}", terminal);
    let clean: String = filled.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let line: String = clean.trim().chars().take(max).collect();
    let line = line.trim_end().to_string();
    (!line.is_empty()).then_some(line)
}

/// The longest phone name, model or system name that Superior keeps.
pub const DEVICE_LABEL_MAX: usize = 40;

/// A name from the phone or the user without control characters, trimmed
/// and cut to `DEVICE_LABEL_MAX` characters. `None` when empty.
pub fn clean_label(text: &str) -> Option<String> {
    let clean: String = text.chars().filter(|c| !c.is_control()).collect();
    let label: String = clean.trim().chars().take(DEVICE_LABEL_MAX).collect();
    let label = label.trim_end().to_string();
    (!label.is_empty()).then_some(label)
}

impl Device {
    /// The name to show: the user's name, the phone's own name or its model.
    pub fn label(&self, index: usize) -> String {
        self.name.clone().or_else(|| self.device_name.clone()).or_else(|| self.model.clone()).unwrap_or_else(|| format!("Phone {}", index + 1))
    }

    /// Model and system, for example "iPhone 15 Pro · iOS 18.2".
    pub fn details(&self) -> Option<String> {
        let model = self.model.as_ref().filter(|m| self.label_is_not(m));
        let parts: Vec<&str> = [model, self.os.as_ref()].into_iter().flatten().map(String::as_str).collect();
        (!parts.is_empty()).then(|| parts.join(" · "))
    }

    fn label_is_not(&self, text: &str) -> bool {
        self.name.is_some() || self.device_name.as_deref().is_some_and(|n| n != text)
    }

    /// Keep what the phone says about itself; true when something changed.
    pub fn set_info(&mut self, info: &serde_json::Value) -> bool {
        let field = |key: &str| info[key].as_str().and_then(clean_label);
        let next = (field("name"), field("model"), field("os"));
        if next == (None, None, None) || next == (self.device_name.clone(), self.model.clone(), self.os.clone()) {
            return false;
        }
        (self.device_name, self.model, self.os) = next;
        true
    }
}

fn yes() -> bool {
    true
}

impl RelayConfig {
    fn fresh() -> Self {
        Self {
            enabled: false,
            url: String::new(),
            host_id: uuid::Uuid::new_v4().to_string(),
            host_token: super::crypto::random_secret(),
            devices: Vec::new(),
            notify: true,
            notify_self_started: false,
            push_text: PushText::default(),
        }
    }

    pub fn url(&self) -> &str {
        if self.url.is_empty() { DEFAULT_RELAY } else { &self.url }
    }

    pub fn device(&self, id: &str) -> Option<&Device> {
        self.devices.iter().find(|d| d.id == id)
    }

    pub fn device_mut(&mut self, id: &str) -> Option<&mut Device> {
        self.devices.iter_mut().find(|d| d.id == id)
    }
}

fn path() -> PathBuf {
    crate::state::app_dir().join("mobile-relay.json")
}

/// The Electron app's file (macOS: ~/Library/Application Support/Superior).
pub fn electron_path() -> PathBuf {
    dirs::config_dir().unwrap_or_else(crate::state::home_dir).join("Superior").join("mobile-relay.json")
}

fn read(path: &PathBuf) -> Option<RelayConfig> {
    let config: RelayConfig = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let valid = uuid::Uuid::parse_str(&config.host_id).is_ok() && config.host_token.len() >= 40;
    valid.then_some(config)
}

pub fn load() -> RelayConfig {
    read(&path()).unwrap_or_else(RelayConfig::fresh)
}

/// The Electron app's host identity and paired phones, when it has any.
pub fn load_electron() -> Option<RelayConfig> {
    read(&electron_path()).filter(|c| !c.devices.is_empty())
}

pub fn save(config: &RelayConfig) {
    let target = path();
    if let Some(dir) = target.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let Ok(data) = serde_json::to_vec(config) else { return };
    let tmp = target.with_extension("json.tmp");
    if std::fs::write(&tmp, data).is_err() {
        return;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    let _ = std::fs::rename(&tmp, &target);
}

/// `wss://host` (or local `ws://`) → the relay's `/ws` endpoint.
pub fn socket_url(value: &str) -> Result<String, String> {
    let mut url = url::Url::parse(value).map_err(|_| "Invalid relay URL.")?;
    let local = url.scheme() == "ws" && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if (!local && url.scheme() != "wss") || !url.username().is_empty() || url.password().is_some() || url.query().is_some() || url.path() != "/" {
        return Err("Relay URL must be a wss:// origin without a path or credentials.".into());
    }
    url.set_path("/ws");
    Ok(url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_electron_shape() {
        let raw = r#"{"enabled":true,"url":"","hostId":"11111111-1111-4111-8111-111111111111","hostToken":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","devices":[{"id":"d","master":"m","createdAt":1,"paired":true,"processedInputs":[],"lastPhoneSeq":3}]}"#;
        let c: RelayConfig = serde_json::from_str(raw).unwrap();
        assert_eq!((c.devices[0].last_phone_seq, c.url()), (3, DEFAULT_RELAY));
        let back = serde_json::to_string(&c).unwrap();
        assert!(back.contains("\"hostToken\"") && back.contains("\"lastPhoneSeq\":3"));
    }

    #[test]
    fn push_lines_fill_names_and_stay_short() {
        assert_eq!(fill_push_line("", "app", "Claude", 80), None);
        assert_eq!(fill_push_line("   ", "app", "Claude", 80), None);
        assert_eq!(fill_push_line("{terminal} waits in {workspace}", "app", "Claude · work", 80).as_deref(), Some("Claude · work waits in app"));
        assert_eq!(fill_push_line("a\nb\tc", "", "", 80).as_deref(), Some("a b c"));
        assert_eq!(fill_push_line(&"é".repeat(90), "", "", 80).map(|l| l.chars().count()), Some(80));
        assert!(PushText::default().is_default());
    }

    #[test]
    fn phones_keep_a_clean_name_model_and_system() {
        let raw = r#"{"id":"d","master":"m","createdAt":1}"#;
        let mut d: Device = serde_json::from_str(raw).unwrap();
        assert_eq!((d.label(0), d.details()), ("Phone 1".to_string(), None));
        let info = serde_json::json!({ "name": " Pat\u{7}'s iPhone ", "model": "iPhone 15 Pro", "os": "iOS 18.2" });
        assert!(d.set_info(&info));
        assert!(!d.set_info(&info));
        assert_eq!(d.label(0), "Pat's iPhone");
        assert_eq!(d.details().as_deref(), Some("iPhone 15 Pro · iOS 18.2"));
        d.device_name = None;
        assert_eq!((d.label(0), d.details().as_deref()), ("iPhone 15 Pro".to_string(), Some("iOS 18.2")));
        d.name = Some("Work phone".into());
        assert_eq!(d.details().as_deref(), Some("iPhone 15 Pro · iOS 18.2"));
        assert!(!d.set_info(&serde_json::json!({ "name": 5 })));
        assert_eq!(clean_label(&"x".repeat(50)).map(|l| l.len()), Some(DEVICE_LABEL_MAX));
        assert_eq!(clean_label("  "), None);
        let back = serde_json::to_string(&d).unwrap();
        assert!(back.contains("\"model\":\"iPhone 15 Pro\"") && !back.contains("deviceName"));
    }

    #[test]
    fn socket_urls() {
        assert_eq!(socket_url("wss://relay.example.com").unwrap(), "wss://relay.example.com/ws");
        assert!(socket_url("ws://relay.example.com").is_err());
        assert!(socket_url("wss://relay.example.com/x").is_err());
        assert_eq!(socket_url("ws://localhost:8787").unwrap(), "ws://localhost:8787/ws");
    }
}
