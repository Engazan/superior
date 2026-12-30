//! Agent control: agents in Superior panes list, read and prompt each other.
//!
//! The app listens on 127.0.0.1 and writes the port and a secret token to
//! `control.json` in the app folder (owner only). The `superior agent …`
//! command reads that file, sends one JSON line and reads one JSON line.

pub mod cli;
pub mod skills;
pub mod install;
pub mod keys;
pub mod server;
mod wait;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

/// Variables that every pane gets.
pub const ENV_FLAG: &str = "SUPERIOR_ENV";
pub const ENV_PANE: &str = "SUPERIOR_PANE_ID";
pub const ENV_WORKSPACE: &str = "SUPERIOR_WORKSPACE_ID";
pub const ENV_PROJECT_KEY: &str = "SUPERIOR_PROJECT_TOKEN";
pub const ENV_CLI: &str = "SUPERIOR_CLI";

/// One line of a request or a response may not be longer than this.
pub const MAX_LINE: usize = 1024 * 1024;

/// Longest prompt that one request may type into a pane.
pub const MAX_PROMPT: usize = 64 * 1024;

#[derive(Clone, Serialize, Deserialize)]
pub struct Endpoint {
    pub port: u16,
    pub token: String,
}

pub fn endpoint_path() -> PathBuf {
    crate::state::app_dir().join("control.json")
}

#[derive(Serialize, Deserialize)]
pub struct Request {
    pub token: String,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Failure {
    pub code: String,
    pub message: String,
}

impl Failure {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self { code: code.into(), message: message.into() }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Response {
    Ok(Value),
    Error(Failure),
}

/// Compare two tokens in constant time.
pub fn same_token(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_compare_whole() {
        assert!(same_token("abc", "abc"));
        assert!(!same_token("abc", "abd"));
        assert!(!same_token("abc", "ab"));
    }

    #[test]
    fn responses_have_one_shape() {
        let ok = serde_json::to_string(&Response::Ok(serde_json::json!({ "a": 1 }))).unwrap();
        assert_eq!(ok, r#"{"ok":{"a":1}}"#);
        let err = serde_json::to_string(&Response::Error(Failure::new("not_found", "No pane."))).unwrap();
        assert_eq!(err, r#"{"error":{"code":"not_found","message":"No pane."}}"#);
    }
}
