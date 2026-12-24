//! Account usage limits (5h / 7d windows) per agent profile, shown in the footer.
//! Port of `desktop/src/main/services/account-usage.service.ts`.

use crate::agents::Provider;
use crate::state::AgentProfile;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UsageStatus {
    Ready,
    NotSignedIn,
    Expired,
    RateLimited,
    NoData,
    Unavailable,
}

impl UsageStatus {
    pub fn label(self) -> &'static str {
        match self {
            UsageStatus::Ready => "ok",
            UsageStatus::NotSignedIn => "not signed in",
            UsageStatus::Expired => "sign-in expired",
            UsageStatus::RateLimited => "rate limited",
            UsageStatus::NoData => "no data",
            UsageStatus::Unavailable => "unavailable",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UsageWindow {
    pub label: String,
    pub used_percent: f64,
    /// Unix time in milliseconds.
    pub resets_at: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UsageReading {
    pub status: UsageStatus,
    pub plan: Option<String>,
    pub windows: Vec<UsageWindow>,
    /// Codex free resets; `None` for Claude or when unknown.
    pub reset_credits: Option<crate::usage_reset::ResetCredits>,
    /// Codex account the credits belong to (see `usage_reset::fingerprint`).
    /// Not cached: a reset needs a fresh reading.
    #[serde(skip)]
    pub fingerprint: Option<String>,
    /// Wait the server asked for after a 429.
    #[serde(skip)]
    pub retry_after_ms: Option<i64>,
}

impl UsageReading {
    pub fn status(status: UsageStatus) -> Self {
        Self { status, plan: None, windows: Vec::new(), reset_credits: None, fingerprint: None, retry_after_ms: None }
    }

}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn timestamp(value: &Value) -> Option<i64> {
    let numeric = match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.parse::<f64>().ok(),
        _ => None,
    };
    if let Some(n) = numeric.filter(|n| n.is_finite() && *n > 0.0) {
        return Some(if n < 1e12 { (n * 1000.0) as i64 } else { n as i64 });
    }
    // Claude sends RFC 3339: "2026-12-04T15:00:00.123456+00:00".
    value.as_str().and_then(rfc3339_ms)
}

/// Unix milliseconds of an RFC 3339 time (`Z` or a `±HH:MM` offset).
pub(crate) fn rfc3339_ms(s: &str) -> Option<i64> {
    let s = s.trim();
    let num = |part: &str| part.parse::<i64>().ok();
    let (date, time) = s.split_once(['T', 't', ' '])?;
    let mut d = date.splitn(3, '-');
    let (y, m, day) = (num(d.next()?)?, num(d.next()?)?, num(d.next()?)?);
    // Split the time from its zone: "Z", "+01:00" or "-05:30".
    let zone_at = time.find(['Z', 'z', '+', '-']).unwrap_or(time.len());
    let (clock, zone) = time.split_at(zone_at);
    let mut c = clock.splitn(3, ':');
    let (h, min) = (num(c.next()?)?, num(c.next()?)?);
    let (sec, frac) = match c.next() {
        Some(rest) => {
            let (whole, frac) = rest.split_once('.').unwrap_or((rest, ""));
            let digits: String = frac.chars().take(3).collect();
            (num(whole)?, if digits.is_empty() { 0 } else { num(&format!("{digits:0<3}"))? })
        }
        None => (0, 0),
    };
    let offset_min = match zone.chars().next() {
        None | Some('Z' | 'z') => 0,
        Some(sign) => {
            let (oh, om) = zone[1..].split_once(':').unwrap_or((&zone[1..], "0"));
            let total = num(oh)? * 60 + num(om)?;
            if sign == '-' { -total } else { total }
        }
    };
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) || h > 23 || min > 59 || sec > 60 {
        return None;
    }
    // Days since 1970-01-01 (proleptic Gregorian calendar).
    let (yy, mm) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doy = (153 * mm + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = days * 86_400 + h * 3600 + min * 60 + sec - offset_min * 60;
    Some(secs * 1000 + frac)
}

fn window(label: String, percent: &Value, reset: &Value) -> Option<UsageWindow> {
    let used = percent.as_f64().filter(|p| p.is_finite() && *p >= 0.0)?;
    Some(UsageWindow { label, used_percent: used.min(100.0), resets_at: timestamp(reset) })
}

/// Normalize provider payloads without treating absent limits as zero usage.
pub fn parse_windows(provider: Provider, data: &Value) -> Vec<UsageWindow> {
    match provider {
        Provider::Claude => {
            let Some(map) = data.as_object() else { return Vec::new() };
            let mut out: Vec<UsageWindow> = map
                .iter()
                .filter(|(id, _)| *id == "five_hour" || id.starts_with("seven_day"))
                .filter_map(|(id, raw)| {
                    let label = match id.as_str() {
                        "five_hour" => "5h".to_string(),
                        "seven_day" => "7d".to_string(),
                        other => format!("7d · {}", other.trim_start_matches("seven_day_")),
                    };
                    let percent = raw.get("utilization").or_else(|| raw.get("used_percentage"))?;
                    window(label, percent, raw.get("resets_at").unwrap_or(&Value::Null))
                })
                .collect();
            out.sort_by_key(|w| (w.label != "5h", w.label != "7d", w.label.clone()));
            out
        }
        Provider::Gemini => Vec::new(),
        Provider::Codex => ["primary_window", "secondary_window"]
            .iter()
            .filter_map(|id| {
                let raw = data.get("rate_limit")?.get(*id)?;
                let label = match raw.get("limit_window_seconds").and_then(Value::as_f64) {
                    Some(s) if s > 0.0 && s % 86400.0 == 0.0 => format!("{}d", s / 86400.0),
                    Some(s) if s > 0.0 => format!("{}h", (s / 3600.0 * 10.0).round() / 10.0),
                    _ if *id == "primary_window" => "5h".into(),
                    _ => "7d".into(),
                };
                window(label, raw.get("used_percent")?, raw.get("reset_at").unwrap_or(&Value::Null))
            })
            .collect(),
    }
}

fn read_json(path: &Path) -> Option<Value> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 1_048_576 {
        return None;
    }
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// macOS stores Claude credentials in the Keychain. A custom config dir uses a
/// service name suffixed with the first 8 hex chars of sha256(dir).
#[cfg(target_os = "macos")]
fn keychain_credentials(profile: &AgentProfile) -> Option<Value> {
    let services: Vec<String> = if profile.builtin {
        vec!["Claude Code-credentials".into()]
    } else {
        let mut dirs = vec![profile.dir.clone()];
        if let Ok(real) = profile.dir.canonicalize() {
            if real != profile.dir {
                dirs.push(real);
            }
        }
        dirs.iter()
            .map(|dir| {
                let hash = Sha256::digest(dir.to_string_lossy().as_bytes());
                let hex: String = hash.iter().take(4).map(|b| format!("{b:02x}")).collect();
                format!("Claude Code-credentials-{hex}")
            })
            .collect()
    };
    services.iter().find_map(|service| {
        let out = std::process::Command::new("/usr/bin/security")
            .args(["find-generic-password", "-s", service, "-w"])
            .output()
            .ok()?;
        out.status.success().then(|| serde_json::from_slice(&out.stdout).ok()).flatten()
    })
}

#[cfg(not(target_os = "macos"))]
fn keychain_credentials(_profile: &AgentProfile) -> Option<Value> {
    None
}

/// A profile's OAuth token, read locally. Never logged or shown.
pub struct Credentials {
    provider: Provider,
    token: String,
    account: Option<String>,
    plan: Option<String>,
}

impl Credentials {
    /// Same value for profiles signed in to the same account.
    pub fn account_key(&self) -> String {
        crate::usage_reset::fingerprint(self.account.as_deref().unwrap_or(""), &self.token)
    }
}

/// Read the profile's token. Errors are final readings (not signed in, expired).
pub fn credentials(profile: &AgentProfile) -> Result<Credentials, UsageReading> {
    let credentials = match profile.provider {
        Provider::Claude => keychain_credentials(profile).or_else(|| read_json(&profile.dir.join(".credentials.json"))),
        Provider::Codex => read_json(&profile.dir.join("auth.json")),
        // No usage limits to read for Gemini (`Provider::has_usage`).
        Provider::Gemini => return Err(UsageReading::status(UsageStatus::Unavailable)),
    };
    let Some(credentials) = credentials else { return Err(UsageReading::status(UsageStatus::NotSignedIn)) };
    let (auth_key, token_key) = match profile.provider {
        Provider::Claude => ("claudeAiOauth", "accessToken"),
        Provider::Codex | Provider::Gemini => ("tokens", "access_token"),
    };
    let auth = credentials.get(auth_key).cloned().unwrap_or(Value::Null);
    let Some(token) = auth.get(token_key).and_then(Value::as_str).filter(|t| !t.is_empty()) else {
        return Err(UsageReading::status(UsageStatus::Unavailable));
    };
    if auth.get("expiresAt").and_then(Value::as_i64).is_some_and(|exp| exp < now_ms()) {
        return Err(UsageReading::status(UsageStatus::Expired));
    }
    Ok(Credentials {
        provider: profile.provider,
        token: token.to_string(),
        account: auth.get("account_id").and_then(Value::as_str).map(str::to_string),
        plan: auth.get("subscriptionType").and_then(Value::as_str).map(str::to_string),
    })
}

/// Ask the provider for the usage windows. Errors map to a fixed status so
/// tokens never reach logs or the UI. A 429 keeps the server's Retry-After.
pub fn fetch(creds: &Credentials) -> UsageReading {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    let url = match creds.provider {
        Provider::Claude => "https://api.anthropic.com/api/oauth/usage",
        Provider::Codex => "https://chatgpt.com/backend-api/wham/usage",
        Provider::Gemini => return UsageReading::status(UsageStatus::Unavailable),
    };
    let mut request = agent.get(url).header("Authorization", &format!("Bearer {}", creds.token));
    match creds.provider {
        Provider::Claude => request = request.header("anthropic-beta", "oauth-2025-04-20"),
        Provider::Gemini => {}
        Provider::Codex => {
            if let Some(account) = &creds.account {
                request = request.header("ChatGPT-Account-Id", account);
            }
        }
    }
    let Ok(mut response) = request.call() else { return UsageReading::status(UsageStatus::Unavailable) };
    match response.status().as_u16() {
        200..=299 => {}
        401 | 403 => return UsageReading::status(UsageStatus::Expired),
        429 => {
            let retry = response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.trim().parse::<i64>().ok())
                .filter(|s| *s > 0 && *s < 86_400);
            return UsageReading { retry_after_ms: retry.map(|s| s * 1000), ..UsageReading::status(UsageStatus::RateLimited) };
        }
        _ => return UsageReading::status(UsageStatus::Unavailable),
    }
    let Ok(data) = response.body_mut().read_json::<Value>() else {
        return UsageReading::status(UsageStatus::Unavailable);
    };
    let windows = parse_windows(creds.provider, &data);
    let plan = data.get("plan_type").and_then(Value::as_str).map(str::to_string).or_else(|| creds.plan.clone());
    let (reset_credits, fingerprint) = match creds.provider {
        Provider::Codex => (
            crate::usage_reset::fetch_credits(&creds.token, creds.account.as_deref()),
            Some(creds.account_key()),
        ),
        Provider::Claude | Provider::Gemini => (None, None),
    };
    UsageReading {
        status: if windows.is_empty() { UsageStatus::NoData } else { UsageStatus::Ready },
        plan: plan.map(|p| p.chars().take(80).collect()),
        windows,
        reset_credits,
        fingerprint,
        retry_after_ms: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_claude_windows() {
        let data = json!({
            "five_hour": { "utilization": 23.5, "resets_at": 1_700_000_000 },
            "seven_day": { "utilization": 140 },
            "seven_day_opus": { "utilization": 5 },
            "extra": { "utilization": 99 }
        });
        let w = parse_windows(Provider::Claude, &data);
        assert_eq!(w.len(), 3);
        assert_eq!(w[0].label, "5h");
        assert_eq!(w[0].resets_at, Some(1_700_000_000_000));
        assert_eq!(w[1].used_percent, 100.0);
        assert_eq!(w[2].label, "7d · opus");
    }

    #[test]
    fn parses_codex_windows() {
        let data = json!({ "rate_limit": {
            "primary_window": { "used_percent": 12, "limit_window_seconds": 18000 },
            "secondary_window": { "used_percent": 40, "limit_window_seconds": 604800 }
        }});
        let w = parse_windows(Provider::Codex, &data);
        assert_eq!(w.iter().map(|w| w.label.as_str()).collect::<Vec<_>>(), ["5h", "7d"]);
    }

    #[test]
    fn reads_rfc3339_reset_times() {
        assert_eq!(rfc3339_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(rfc3339_ms("2026-12-04T15:00:00.123456+00:00"), Some(1_796_396_400_123));
        assert_eq!(rfc3339_ms("2026-12-04T16:00:00+01:00"), Some(1_796_396_400_000));
        assert_eq!(rfc3339_ms("2024-02-29T10:30:00-05:30"), Some(1_709_222_400_000));
        assert_eq!(rfc3339_ms("soon"), None);
        let data = json!({ "five_hour": { "utilization": 40.0, "resets_at": "2026-12-04T15:00:00+00:00" } });
        assert_eq!(parse_windows(Provider::Claude, &data)[0].resets_at, Some(1_796_396_400_000));
    }

    #[test]
    fn missing_limits_are_not_zero_usage() {
        assert!(parse_windows(Provider::Claude, &json!({ "five_hour": {} })).is_empty());
        assert!(parse_windows(Provider::Codex, &json!({})).is_empty());
    }
}
