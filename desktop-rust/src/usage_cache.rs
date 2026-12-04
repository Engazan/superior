//! When to ask a provider for usage again, and the last good readings on
//! disk so a restart does not send new requests. Errors such as 429 keep
//! the last good data and wait longer each time (or as the server asks).

use crate::usage::{UsageReading, UsageStatus};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// A manual refresh of the same profile at most this often.
pub const MANUAL_GAP_MS: i64 = 60_000;
const MIN_WAIT_MS: i64 = 60_000;
const MAX_WAIT_MS: i64 = 60 * 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refresh {
    /// Only profiles whose interval or wait has passed.
    Due,
    /// The ↻ button: also fresh profiles, but not more than once a minute.
    Manual,
    /// Right after a free reset: everything not waiting for a rate limit.
    Now,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsageMeta {
    /// Time of the last good reading (Unix ms).
    pub last_good: Option<i64>,
    pub last_attempt: Option<i64>,
    /// Failed attempts in a row.
    pub failures: u32,
    /// No requests before this time after a failure.
    pub wait_until: Option<i64>,
    /// Status of the last failed attempt, while the shown data is older.
    pub error: Option<UsageStatus>,
}

impl UsageMeta {
    fn waiting(&self, now: i64) -> bool {
        self.wait_until.is_some_and(|t| now < t)
    }

    pub fn next_due(&self, interval_ms: i64) -> i64 {
        match (self.wait_until, self.last_attempt) {
            (Some(t), _) => t,
            (None, Some(t)) => t + interval_ms,
            (None, None) => 0,
        }
    }

    pub fn wants(&self, kind: Refresh, now: i64, interval_ms: i64) -> bool {
        match kind {
            Refresh::Due => now >= self.next_due(interval_ms),
            Refresh::Manual => !self.waiting(now) && self.last_attempt.is_none_or(|t| now - t >= MANUAL_GAP_MS),
            Refresh::Now => !self.waiting(now),
        }
    }

    /// Note the result of an attempt. Returns `true` when the reading should
    /// replace the shown one (errors keep the last good data).
    pub fn record(&mut self, reading: &UsageReading, now: i64, interval_ms: i64) -> bool {
        self.last_attempt = Some(now);
        match reading.status {
            UsageStatus::RateLimited | UsageStatus::Unavailable => {
                self.failures = self.failures.saturating_add(1);
                let backoff = interval_ms.saturating_mul(1 << (self.failures - 1).min(6));
                let wait = reading.retry_after_ms.unwrap_or(backoff).clamp(MIN_WAIT_MS, MAX_WAIT_MS);
                self.wait_until = Some(now + wait);
                self.error = Some(reading.status);
                self.last_good.is_none()
            }
            status => {
                self.failures = 0;
                self.wait_until = None;
                self.error = None;
                if matches!(status, UsageStatus::Ready | UsageStatus::NoData) {
                    self.last_good = Some(now);
                }
                true
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct Cached {
    pub reading: UsageReading,
    pub fetched_at: i64,
}

/// On disk: last good readings, and waits after errors (so a restart does
/// not ask a rate limited provider again at once).
#[derive(Default, Serialize, Deserialize)]
pub struct CacheFile {
    #[serde(default)]
    pub readings: HashMap<String, Cached>,
    #[serde(default)]
    pub waits: HashMap<String, (i64, u32)>,
}

fn path() -> PathBuf {
    crate::state::app_dir().join("usage-cache.json")
}

pub fn load() -> CacheFile {
    std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Keep only good readings; written atomically.
pub fn save(usage: &HashMap<String, UsageReading>, meta: &HashMap<String, UsageMeta>) {
    let readings: HashMap<String, Cached> = usage
        .iter()
        .filter(|(_, r)| matches!(r.status, UsageStatus::Ready | UsageStatus::NoData))
        .filter_map(|(id, r)| {
            let fetched_at = meta.get(id)?.last_good?;
            Some((id.clone(), Cached { reading: r.clone(), fetched_at }))
        })
        .collect();
    let now = crate::usage::now_ms();
    let waits = meta
        .iter()
        .filter_map(|(id, m)| m.wait_until.filter(|t| *t > now).map(|t| (id.clone(), (t, m.failures))))
        .collect();
    let Ok(data) = serde_json::to_vec(&CacheFile { readings, waits }) else { return };
    let target = path();
    if let Some(dir) = target.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = target.with_extension("json.tmp");
    if std::fs::write(&tmp, data).is_ok() {
        let _ = std::fs::rename(&tmp, &target);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60_000;

    fn reading(status: UsageStatus) -> UsageReading {
        UsageReading::status(status)
    }

    #[test]
    fn fresh_data_is_not_due() {
        let mut m = UsageMeta::default();
        assert!(m.wants(Refresh::Due, 0, 5 * MIN));
        assert!(m.record(&reading(UsageStatus::Ready), 0, 5 * MIN));
        assert!(!m.wants(Refresh::Due, 4 * MIN, 5 * MIN));
        assert!(m.wants(Refresh::Due, 5 * MIN, 5 * MIN));
        assert!(!m.wants(Refresh::Manual, 30_000, 5 * MIN));
        assert!(m.wants(Refresh::Manual, MIN, 5 * MIN));
    }

    #[test]
    fn rate_limits_keep_data_and_back_off() {
        let mut m = UsageMeta::default();
        m.record(&reading(UsageStatus::Ready), 0, 5 * MIN);
        assert!(!m.record(&reading(UsageStatus::RateLimited), 10 * MIN, 5 * MIN));
        assert_eq!(m.wait_until, Some(15 * MIN));
        assert!(!m.wants(Refresh::Manual, 12 * MIN, 5 * MIN));
        assert!(!m.wants(Refresh::Now, 12 * MIN, 5 * MIN));
        m.record(&reading(UsageStatus::RateLimited), 15 * MIN, 5 * MIN);
        assert_eq!(m.wait_until, Some(25 * MIN));
        let server = UsageReading { retry_after_ms: Some(2 * MIN), ..reading(UsageStatus::RateLimited) };
        m.record(&server, 25 * MIN, 5 * MIN);
        assert_eq!(m.wait_until, Some(27 * MIN));
        assert!(m.record(&reading(UsageStatus::Ready), 27 * MIN, 5 * MIN));
        assert_eq!((m.failures, m.error), (0, None));
    }

    #[test]
    fn first_error_is_shown() {
        let mut m = UsageMeta::default();
        assert!(m.record(&reading(UsageStatus::RateLimited), 0, 5 * MIN));
    }
}
