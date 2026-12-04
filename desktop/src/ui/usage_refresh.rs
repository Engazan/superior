//! Reading account usage: only profiles that are due, one request per
//! signed-in account, last good data kept on errors and saved to disk.

use super::Superior;
use crate::usage::{self, now_ms, UsageReading, UsageStatus};
use crate::usage_cache::{self, Refresh, UsageMeta};
use gpui::Context;

impl Superior {
    fn usage_interval_ms(&self) -> i64 {
        self.state.settings.usage_refresh_minutes.max(1) as i64 * 60_000
    }

    /// Show the readings saved by the last run; fresh ones need no request.
    pub(super) fn load_usage_cache(&mut self) {
        let file = usage_cache::load();
        let known = |id: &String| self.state.profiles.iter().any(|p| &p.id == id);
        for (id, cached) in file.readings.into_iter().filter(|(id, _)| known(id)) {
            self.usage.insert(id.clone(), cached.reading);
            let meta = UsageMeta { last_good: Some(cached.fetched_at), last_attempt: Some(cached.fetched_at), ..Default::default() };
            self.usage_meta.insert(id, meta);
        }
        let now = now_ms();
        for (id, (until, failures)) in file.waits.into_iter().filter(|(id, (t, _))| known(id) && *t > now) {
            let meta = self.usage_meta.entry(id.clone()).or_default();
            meta.wait_until = Some(until);
            meta.failures = failures;
            meta.error = Some(UsageStatus::RateLimited);
            self.usage.entry(id).or_insert_with(|| UsageReading::status(UsageStatus::RateLimited));
        }
    }

    /// Read usage of the footer profiles that `kind` allows, off the main thread.
    pub fn refresh_usage(&mut self, kind: Refresh, cx: &mut Context<Self>) {
        if self.usage_loading {
            return;
        }
        let now = now_ms();
        let interval = self.usage_interval_ms();
        let profiles: Vec<_> = self
            .state
            .profiles
            .iter()
            .filter(|p| p.show_usage && p.provider.has_usage())
            .filter(|p| self.usage_meta.get(&p.id).cloned().unwrap_or_default().wants(kind, now, interval))
            .cloned()
            .collect();
        if profiles.is_empty() {
            return;
        }
        self.usage_loading = true;
        cx.notify();
        let fetch = cx.background_executor().spawn(async move {
            let mut results: Vec<(String, UsageReading)> = Vec::new();
            // Profiles signed in to the same account share one request.
            let mut groups: Vec<(String, usage::Credentials, Vec<String>)> = Vec::new();
            for profile in profiles {
                match usage::credentials(&profile) {
                    Err(reading) => results.push((profile.id, reading)),
                    Ok(creds) => {
                        let key = creds.account_key();
                        match groups.iter_mut().find(|(k, _, _)| *k == key) {
                            Some((_, _, ids)) => ids.push(profile.id),
                            None => groups.push((key, creds, vec![profile.id])),
                        }
                    }
                }
            }
            for (_, creds, ids) in groups {
                let reading = usage::fetch(&creds);
                results.extend(ids.into_iter().map(|id| (id, reading.clone())));
            }
            results
        });
        cx.spawn(async move |this, cx| {
            let results = fetch.await;
            let _ = this.update(cx, |this, cx| {
                let now = now_ms();
                let interval = this.usage_interval_ms();
                for (id, reading) in results {
                    let replace = this.usage_meta.entry(id.clone()).or_default().record(&reading, now, interval);
                    if replace || !this.usage.contains_key(&id) {
                        this.usage.insert(id, reading);
                    }
                }
                this.usage_loading = false;
                usage_cache::save(&this.usage, &this.usage_meta);
                cx.notify();
            });
        })
        .detach();
    }

    /// "Rate limited · data from 12m ago · next try in 4m" for a stale profile.
    pub(super) fn usage_staleness(&self, profile: &str) -> Option<String> {
        let meta = self.usage_meta.get(profile)?;
        let error = meta.error?;
        let now = now_ms();
        let age = meta.last_good.map(|t| format!(" · data from {} ago", span(now - t)));
        let next = meta.wait_until.filter(|t| *t > now).map(|t| format!(" · next try in {}", span(t - now)));
        let what = if error == UsageStatus::RateLimited { "Rate limited" } else { "Could not refresh" };
        Some(format!("{what}{}{}", age.unwrap_or_default(), next.unwrap_or_default()))
    }
}

fn span(ms: i64) -> String {
    let m = (ms / 60_000).max(0);
    match m {
        0 => "<1m".into(),
        1..=59 => format!("{m}m"),
        _ => format!("{}h{:02}m", m / 60, m % 60),
    }
}
