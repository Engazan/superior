//! "Needs your attention" for the dashboard: review requests, assigned
//! changes that are blocked, and open issues assigned to the token owner.
//! Port of `reviews()` and the tiles of the Electron app's dashboard.

use super::dashboard::{assigned_to, base_path, list_as, login, me, open_state, pages, valid_repo, Filter, Item, ItemList, ItemState, Kind, Me, Pipeline};
use super::{get, Forge, ForgeError, Integration};
use serde_json::Value;

/// GitLab reviewer states are read one request per change; keep it bounded.
const MAX_REVIEW_LOOKUPS: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewState {
    Pending,
    Completed,
    Unknown,
}

#[derive(Clone)]
pub struct Summary {
    pub issues: ItemList,
    pub merges: ItemList,
    pub reviews: Vec<(Item, ReviewState)>,
    /// The review list may miss requests (the forge does not list reviewers).
    pub reviews_incomplete: bool,
}

/// A change waits for the user: conflicts or a failed pipeline.
pub fn blocked(item: &Item) -> bool {
    item.conflicts == Some(true) || item.pipeline == Some(Pipeline::Failed)
}

impl Summary {
    pub fn pending_reviews(&self) -> usize {
        self.reviews.iter().filter(|(_, s)| *s == ReviewState::Pending).count()
    }

    pub fn blocked(&self) -> Vec<&Item> {
        self.merges.items.iter().filter(|i| blocked(i)).collect()
    }

    /// Some assigned changes do not report conflicts or pipelines.
    pub fn blockers_unknown(&self) -> bool {
        self.merges.truncated || self.merges.items.iter().any(|i| !blocked(i) && (i.conflicts.is_none() || i.pipeline != Some(Pipeline::Passed)))
    }

    pub fn review_state(&self, id: u64) -> Option<ReviewState> {
        self.reviews.iter().find(|(i, _)| i.id == id).map(|(_, s)| *s)
    }
}

fn reviewer_state(integration: &Integration, token: &str, full_name: &str, id: u64, me: &Me) -> Result<ReviewState, ForgeError> {
    let path = format!("{}/{id}/reviewers", base_path(Forge::Gitlab, full_name, Kind::Merge));
    let data = match get(integration.forge, &integration.base_url, token, &path) {
        Ok(data) => data,
        Err(e @ (ForgeError::Unauthorized | ForgeError::RateLimited)) => return Err(e),
        Err(_) => return Ok(ReviewState::Unknown),
    };
    let mine = data.as_array().and_then(|rows| {
        rows.iter().find(|r| {
            let user = &r["user"];
            let id = user["id"].as_u64().map(|i| i.to_string()).unwrap_or_default();
            (!id.is_empty() && id == me.0) || login(user).eq_ignore_ascii_case(&me.1)
        })
    });
    Ok(match mine.and_then(|r| r["state"].as_str()) {
        Some("unreviewed" | "review_started") => ReviewState::Pending,
        Some("reviewed" | "approved" | "requested_changes" | "unapproved") => ReviewState::Completed,
        _ => ReviewState::Unknown,
    })
}

/// Open changes where the user is a requested reviewer.
fn reviews(integration: &Integration, token: &str, full_name: &str, me: &Me) -> Result<(Vec<(Item, ReviewState)>, bool), ForgeError> {
    let gitlab = integration.forge == Forge::Gitlab;
    let mut params = format!("state={}", open_state(integration.forge));
    if gitlab {
        params.push_str(&format!("&scope=all&reviewer_id={}", me.0));
    }
    let mut candidates: Vec<Item> = Vec::new();
    let mut incomplete = false;
    let truncated = pages(integration, token, &base_path(integration.forge, full_name, Kind::Merge), &params, |row| {
        let Some(item) = super::dashboard::normalize(row, Kind::Merge).filter(|i| i.state == ItemState::Open) else { return };
        let reviewers: &Value = if gitlab { &row["reviewers"] } else { &row["requested_reviewers"] };
        match reviewers.as_array() {
            // GitLab already filtered by reviewer_id.
            Some(list) if gitlab || list.iter().any(|u| assigned_to(&serde_json::json!({ "assignees": [u] }), me)) => candidates.push(item),
            Some(_) => {}
            None => {
                incomplete = true;
                if gitlab {
                    candidates.push(item);
                }
            }
        }
    })?;
    let mut out = Vec::new();
    for (ix, item) in candidates.into_iter().enumerate() {
        // GitHub and Gitea drop a reviewer from the request once they review.
        let state = if !gitlab {
            ReviewState::Pending
        } else if ix < MAX_REVIEW_LOOKUPS {
            reviewer_state(integration, token, full_name, item.id, me)?
        } else {
            ReviewState::Unknown
        };
        out.push((item, state));
    }
    let rank = |s: ReviewState| match s {
        ReviewState::Pending => 0,
        ReviewState::Unknown => 1,
        ReviewState::Completed => 2,
    };
    out.sort_by(|a, b| rank(a.1).cmp(&rank(b.1)).then(b.0.updated_at.cmp(&a.0.updated_at)));
    Ok((out, truncated || incomplete))
}

/// Everything the three tiles need, with one `/user` request.
pub fn summary(integration: &Integration, token: &str, full_name: &str) -> Result<Summary, ForgeError> {
    if !valid_repo(integration.forge, full_name) {
        return Err(ForgeError::InvalidRepo);
    }
    let me = me(integration, token)?;
    let mine = |kind| Filter { kind, open_only: true, mine: true };
    let issues = list_as(integration, token, full_name, mine(Kind::Issue), Some(&me))?;
    let merges = list_as(integration, token, full_name, mine(Kind::Merge), Some(&me))?;
    let (reviews, reviews_incomplete) = reviews(integration, token, full_name, &me)?;
    Ok(Summary { issues, merges, reviews, reviews_incomplete })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(row: Value) -> Item {
        super::super::dashboard::normalize(&row, Kind::Merge).unwrap()
    }

    #[test]
    fn blocked_changes() {
        let base = json!({"number": 1, "html_url": "https://x.io/a/b/pull/1", "title": "t", "state": "open"});
        assert!(!blocked(&item(base.clone())));
        let mut conflict = base.clone();
        conflict["mergeable_state"] = json!("dirty");
        assert!(blocked(&item(conflict)));
        let mut failed = base;
        failed["head_pipeline"] = json!({"status": "failed"});
        assert!(blocked(&item(failed)));
    }
}
