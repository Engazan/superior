//! Codex "free reset" tickets: how many an account has, and redeeming one
//! to reset its usage limits. Port of the reset part of the Electron app's
//! `account-usage.service.ts`. Claude accounts have no such tickets.

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::Duration;

const CREDITS_URL: &str = "https://chatgpt.com/backend-api/wham/rate-limit-reset-credits";

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ResetCredits {
    pub available: u32,
    /// Expiry (Unix ms) of each available ticket, when the server tells.
    pub expires: Vec<Option<i64>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResetOutcome {
    Reset,
    AlreadyRedeemed,
    NothingToReset,
    NoCredit,
    AccountChanged,
    Unavailable,
}

impl ResetOutcome {
    pub fn message(self) -> &'static str {
        match self {
            ResetOutcome::Reset => "Usage limits reset.",
            ResetOutcome::AlreadyRedeemed => "This reset was already applied.",
            ResetOutcome::NothingToReset => "There are no limits to reset.",
            ResetOutcome::NoCredit => "No free reset is available.",
            ResetOutcome::AccountChanged => "The signed-in account changed. Refresh and try again.",
            ResetOutcome::Unavailable => "The result could not be checked. Try again: it is safe.",
        }
    }

    /// The same request may be sent again with the same key.
    pub fn retry_safe(self) -> bool {
        self == ResetOutcome::Unavailable
    }
}

/// Identifies the signed-in account without keeping its token.
pub fn fingerprint(account_id: &str, token: &str) -> String {
    let mut h = Sha256::new();
    h.update(account_id.as_bytes());
    h.update([0]);
    h.update(token.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn agent(timeout: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(timeout)))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into()
}

fn timestamp(value: &Value) -> Option<i64> {
    let ms = match value {
        Value::Number(n) => n.as_f64().map(|v| if v < 1e12 { v * 1000.0 } else { v })? as i64,
        Value::String(s) => crate::forge::dashboard::parse_time(s)? * 1000,
        _ => return None,
    };
    (ms > 0).then_some(ms)
}

pub fn parse_credits(data: &Value) -> Option<ResetCredits> {
    let expires: Option<Vec<Option<i64>>> = data["credits"].as_array().map(|items| {
        items.iter().filter(|c| c["status"] == "available").map(|c| timestamp(&c["expires_at"])).collect()
    });
    match data["available_count"].as_u64() {
        Some(count) => Some(ResetCredits { available: count.min(u32::MAX as u64) as u32, expires: expires.unwrap_or_default() }),
        None => expires.map(|e| ResetCredits { available: e.len() as u32, expires: e }),
    }
}

/// Free resets of a Codex account; `None` when the server does not say.
pub fn fetch_credits(token: &str, account_id: Option<&str>) -> Option<ResetCredits> {
    let mut request = agent(10).get(CREDITS_URL).header("Authorization", &format!("Bearer {token}"));
    if let Some(id) = account_id {
        request = request.header("ChatGPT-Account-Id", id);
    }
    let mut response = request.call().ok()?;
    if !response.status().is_success() {
        return None;
    }
    parse_credits(&response.body_mut().read_json::<Value>().ok()?)
}

/// Redeem one free reset. `expected` is the fingerprint the user confirmed;
/// `key` makes a repeated request count once.
pub fn consume(codex_home: &Path, expected: &str, key: &str) -> ResetOutcome {
    let auth = std::fs::read(codex_home.join("auth.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let tokens = auth.as_ref().map(|a| &a["tokens"]);
    let Some(token) = tokens.and_then(|t| t["access_token"].as_str()).filter(|t| !t.is_empty()) else {
        return ResetOutcome::AccountChanged;
    };
    let account_id = tokens.and_then(|t| t["account_id"].as_str());
    if fingerprint(account_id.unwrap_or(""), token) != expected {
        return ResetOutcome::AccountChanged;
    }
    let mut request = agent(30)
        .post(&format!("{CREDITS_URL}/consume"))
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", "application/json");
    if let Some(id) = account_id {
        request = request.header("ChatGPT-Account-Id", id);
    }
    let body = serde_json::json!({ "redeem_request_id": key }).to_string();
    let Ok(mut response) = request.send(body.as_bytes()) else { return ResetOutcome::Unavailable };
    if !response.status().is_success() {
        return ResetOutcome::Unavailable;
    }
    let code = response.body_mut().read_json::<Value>().ok().and_then(|v| v["code"].as_str().map(str::to_string));
    match code.as_deref() {
        Some("reset") => ResetOutcome::Reset,
        Some("already_redeemed") => ResetOutcome::AlreadyRedeemed,
        Some("nothing_to_reset") => ResetOutcome::NothingToReset,
        Some("no_credit") => ResetOutcome::NoCredit,
        _ => ResetOutcome::Unavailable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_credit_payloads() {
        let data = json!({"available_count": 2, "credits": [
            {"status": "available", "expires_at": 1_700_000_000},
            {"status": "used", "expires_at": null},
            {"status": "available", "expires_at": null}]});
        assert_eq!(parse_credits(&data), Some(ResetCredits { available: 2, expires: vec![Some(1_700_000_000_000), None] }));
        let only_list = json!({"credits": [{"status": "available"}]});
        assert_eq!(parse_credits(&only_list).map(|c| c.available), Some(1));
        assert_eq!(parse_credits(&json!({})), None);
    }

    #[test]
    fn fingerprints_differ_per_account() {
        assert_ne!(fingerprint("a", "t"), fingerprint("b", "t"));
        assert_eq!(fingerprint("a", "t").len(), 64);
    }

    #[test]
    fn missing_auth_is_an_account_change() {
        assert_eq!(consume(Path::new("/nonexistent"), "x", "k"), ResetOutcome::AccountChanged);
    }
}
