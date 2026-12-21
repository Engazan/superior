//! Dashboard data: issues and pull / merge requests of one repository.
//! Ported from the Electron app's `git-dashboard.service.ts`.

use super::{get, str_of, Forge, ForgeError, Integration};
use serde_json::Value;

const PAGE_SIZE: usize = 50;
const MAX_PAGES: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Issue,
    Merge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemState {
    Open,
    Closed,
    Merged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pipeline {
    Passed,
    Failed,
    Running,
}

#[derive(Clone, Debug)]
pub struct Label {
    pub name: String,
    pub color: Option<u32>,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub id: u64,
    pub kind: Kind,
    pub title: String,
    pub state: ItemState,
    pub url: String,
    pub created_at: Option<i64>,
    pub updated_at: Option<i64>,
    pub author: String,
    pub assignees: Vec<String>,
    pub labels: Vec<Label>,
    pub comments: Option<u64>,
    pub draft: bool,
    pub pipeline: Option<Pipeline>,
    pub conflicts: Option<bool>,
    pub source_branch: Option<String>,
    pub target_branch: Option<String>,
    pub body: String,
}

impl Item {
    pub fn reference(&self) -> String {
        format!("{}{}", if self.kind == Kind::Issue { "#" } else { "!" }, self.id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filter {
    pub kind: Kind,
    pub open_only: bool,
    pub mine: bool,
}

#[derive(Clone)]
pub struct ItemList {
    pub items: Vec<Item>,
    /// More items exist than were read.
    pub truncated: bool,
}

/// Seconds since the Unix epoch for an RFC 3339 time ("2024-05-01T12:34:56.789+02:00").
pub fn parse_time(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, m, d, hh, mm, ss) = (n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?, n(17..19)?);
    // Days from civil (Howard Hinnant's algorithm).
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let mut secs = days * 86_400 + hh * 3600 + mm * 60 + ss;
    let rest = &s[19..];
    let zone = rest.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    if let Some(sign) = zone.chars().next().filter(|c| *c == '+' || *c == '-') {
        let off_h = zone.get(1..3)?.parse::<i64>().ok()?;
        let off_m = zone.get(4..6).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
        let off = off_h * 3600 + off_m * 60;
        secs -= if sign == '+' { off } else { -off };
    }
    Some(secs)
}

pub(super) fn login(user: &Value) -> String {
    [str_of(user, "login"), str_of(user, "username")].into_iter().find(|s| !s.is_empty()).unwrap_or("").to_string()
}

fn pipeline(status: &str) -> Option<Pipeline> {
    match status {
        "success" => Some(Pipeline::Passed),
        "failed" | "failure" => Some(Pipeline::Failed),
        "created" | "pending" | "preparing" | "running" | "waiting_for_resource" => Some(Pipeline::Running),
        _ => None,
    }
}

/// One forge row (GitHub, GitLab or Gitea shape) as an item.
pub fn normalize(row: &Value, kind: Kind) -> Option<Item> {
    let id = row.get("iid").or_else(|| row.get("number")).and_then(Value::as_u64).filter(|id| *id > 0)?;
    let url = [str_of(row, "web_url"), str_of(row, "html_url")].into_iter().find(|s| !s.is_empty())?.to_string();
    let parsed = url::Url::parse(&url).ok()?;
    if !["https", "http"].contains(&parsed.scheme()) || !parsed.username().is_empty() {
        return None;
    }
    let title = str_of(row, "title").to_string();
    if title.is_empty() {
        return None;
    }
    let raw_state = str_of(row, "state");
    let merged = raw_state == "merged" || row["merged"].as_bool() == Some(true) || row["merged_at"].is_string();
    let state = if merged {
        ItemState::Merged
    } else if raw_state == "open" || raw_state == "opened" {
        ItemState::Open
    } else {
        ItemState::Closed
    };
    let mut assignees: Vec<String> = row["assignees"].as_array().map(|a| a.iter().map(login).collect()).unwrap_or_default();
    if assignees.is_empty() && row["assignee"].is_object() {
        assignees.push(login(&row["assignee"]));
    }
    assignees.retain(|a| !a.is_empty());
    let labels = row["labels"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|l| {
                    let name = l.as_str().map(str::to_string).unwrap_or_else(|| str_of(l, "name").to_string());
                    let color = u32::from_str_radix(str_of(l, "color").trim_start_matches('#'), 16).ok();
                    (!name.is_empty()).then_some(Label { name, color })
                })
                .collect()
        })
        .unwrap_or_default();
    let author = login(row.get("author").unwrap_or(&row["user"]));
    let pipe = row.get("head_pipeline").filter(|v| v.is_object()).or_else(|| row.get("pipeline"));
    let merge_status = str_of(row, "detailed_merge_status");
    let conflicts = if merge_status == "conflict" {
        Some(true)
    } else if let Some(c) = row["has_conflicts"].as_bool() {
        Some(c)
    } else if str_of(row, "mergeable_state") == "dirty" {
        Some(true)
    } else {
        row["mergeable"].as_bool().filter(|m| *m).map(|_| false)
    };
    let branch = |gitlab_key: &str, other: &str| {
        let s = str_of(row, gitlab_key);
        let s = if s.is_empty() { row.get(other).map(|v| str_of(v, "ref")).unwrap_or("") } else { s };
        (!s.is_empty()).then(|| s.to_string())
    };
    Some(Item {
        id,
        kind,
        title,
        state,
        url,
        created_at: parse_time(str_of(row, "created_at")),
        updated_at: parse_time(str_of(row, "updated_at")),
        author,
        assignees,
        labels,
        comments: row.get("user_notes_count").or_else(|| row.get("comments")).and_then(Value::as_u64),
        draft: kind == Kind::Merge
            && (row["draft"].as_bool().unwrap_or(false) || row["work_in_progress"].as_bool().unwrap_or(false)),
        pipeline: pipe.and_then(|p| pipeline(str_of(p, "status"))),
        conflicts,
        source_branch: branch("source_branch", "head"),
        target_branch: branch("target_branch", "base"),
        body: [str_of(row, "description"), str_of(row, "body")].into_iter().find(|s| !s.is_empty()).unwrap_or("").to_string(),
    })
}

fn repo_path(forge: Forge, full_name: &str) -> String {
    match forge {
        Forge::Gitlab => format!("/projects/{}", full_name.replace('/', "%2F")),
        _ => format!("/repos/{full_name}"),
    }
}

fn kind_path(forge: Forge, kind: Kind) -> &'static str {
    match (kind, forge) {
        (Kind::Issue, _) => "issues",
        (Kind::Merge, Forge::Gitlab) => "merge_requests",
        (Kind::Merge, _) => "pulls",
    }
}

pub(super) fn valid_repo(forge: Forge, full_name: &str) -> bool {
    let parts: Vec<&str> = full_name.split('/').collect();
    let shape = if forge == Forge::Gitlab { parts.len() >= 2 } else { parts.len() == 2 };
    shape && parts.iter().all(|p| !p.is_empty() && *p != ".." && p.chars().all(|c| c.is_alphanumeric() || "_.-".contains(c)))
}

/// The token owner: (id, login).
pub type Me = (String, String);

/// Current user: (id, login).
pub(super) fn me(integration: &Integration, token: &str) -> Result<(String, String), ForgeError> {
    let user = get(integration.forge, &integration.base_url, token, "/user")?;
    let id = user["id"].as_u64().map(|i| i.to_string()).unwrap_or_default();
    Ok((id, login(&user)))
}

pub(super) fn assigned_to(row: &Value, me: &Me) -> bool {
    let mut users: Vec<&Value> = row["assignees"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    if row["assignee"].is_object() {
        users.push(&row["assignee"]);
    }
    users.iter().any(|u| {
        let id = u["id"].as_u64().map(|i| i.to_string()).unwrap_or_default();
        (!id.is_empty() && id == me.0) || (!me.1.is_empty() && login(u).eq_ignore_ascii_case(&me.1))
    })
}

pub fn list(integration: &Integration, token: &str, full_name: &str, filter: Filter) -> Result<ItemList, ForgeError> {
    let me = if filter.mine { Some(me(integration, token)?) } else { None };
    list_as(integration, token, full_name, filter, me.as_ref())
}

/// Read up to `MAX_PAGES` pages of `base?params`; returns `true` when cut off.
pub(super) fn pages(integration: &Integration, token: &str, base: &str, params: &str, mut row: impl FnMut(&Value)) -> Result<bool, ForgeError> {
    let size_key = if integration.forge == Forge::Gitea { "limit" } else { "per_page" };
    for page in 1..=MAX_PAGES {
        let path = format!("{base}?{params}&{size_key}={PAGE_SIZE}&page={page}");
        let data = get(integration.forge, &integration.base_url, token, &path)?;
        let rows = data.as_array().ok_or(ForgeError::Http(200))?;
        rows.iter().for_each(&mut row);
        if rows.len() < PAGE_SIZE {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(super) fn open_state(forge: Forge) -> &'static str {
    if forge == Forge::Gitlab { "opened" } else { "open" }
}

/// `me`: only items assigned to this user.
pub(super) fn list_as(integration: &Integration, token: &str, full_name: &str, filter: Filter, me: Option<&Me>) -> Result<ItemList, ForgeError> {
    let forge = integration.forge;
    if !valid_repo(forge, full_name) {
        return Err(ForgeError::InvalidRepo);
    }
    let state = if filter.open_only { open_state(forge) } else { "all" };
    let mut params = format!("state={state}");
    if forge == Forge::Gitlab {
        params.push_str("&scope=all");
        if let Some((id, _)) = me {
            params.push_str(&format!("&assignee_id={id}"));
        }
    }
    if let (Some((_, name)), Forge::Github, Kind::Issue) = (me, forge, filter.kind) {
        params.push_str(&format!("&assignee={name}"));
    }
    if forge == Forge::Gitea && filter.kind == Kind::Issue {
        params.push_str("&type=issues");
    }
    let mut items: Vec<Item> = Vec::new();
    let truncated = pages(integration, token, &base_path(forge, full_name, filter.kind), &params, |row| {
        let is_pull = row.get("pull_request").is_some_and(|v| !v.is_null());
        if (filter.kind == Kind::Issue && is_pull) || me.is_some_and(|m| !assigned_to(row, m)) {
            return;
        }
        if let Some(item) = normalize(row, filter.kind) {
            if (!filter.open_only || item.state == ItemState::Open) && !items.iter().any(|i| i.id == item.id) {
                items.push(item);
            }
        }
    })?;
    items.sort_by(|a, b| {
        (b.state == ItemState::Open).cmp(&(a.state == ItemState::Open)).then(b.updated_at.cmp(&a.updated_at))
    });
    Ok(ItemList { items, truncated })
}

/// Read the issues `ids` one by one, so the answer does not depend on the
/// page limit of `list`. A missing issue (or a pull request number) is left out.
pub fn issues_by_id(integration: &Integration, token: &str, full_name: &str, ids: &[u64]) -> Result<Vec<Item>, ForgeError> {
    let forge = integration.forge;
    if !valid_repo(forge, full_name) {
        return Err(ForgeError::InvalidRepo);
    }
    let base = base_path(forge, full_name, Kind::Issue);
    let mut items = Vec::new();
    for id in ids {
        let row = match get(forge, &integration.base_url, token, &format!("{base}/{id}")) {
            Ok(row) => row,
            Err(ForgeError::NotFound) => continue,
            Err(err) => return Err(err),
        };
        if let Some(item) = issue_row(&row) {
            items.push(item);
        }
    }
    Ok(items)
}

/// One issue from the API; `None` for a pull request (GitHub and Gitea
/// answer pull request numbers on the issues path too).
fn issue_row(row: &Value) -> Option<Item> {
    if row.get("pull_request").is_some_and(|v| !v.is_null()) {
        return None;
    }
    normalize(row, Kind::Issue)
}

pub(super) fn base_path(forge: Forge, full_name: &str, kind: Kind) -> String {
    format!("{}/{}", repo_path(forge, full_name), kind_path(forge, kind))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_times() {
        assert_eq!(parse_time("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_time("2024-05-01T12:00:00Z"), Some(1_714_564_800));
        assert_eq!(parse_time("2024-05-01T14:00:00.123+02:00"), Some(1_714_564_800));
        assert_eq!(parse_time("nope"), None);
    }

    #[test]
    fn normalizes_github_pull_and_gitlab_issue() {
        let pr = json!({"number": 7, "html_url": "https://github.com/a/b/pull/7", "title": "Fix", "state": "closed",
            "merged_at": "2024-05-01T12:00:00Z", "user": {"login": "ann"}, "labels": [{"name": "bug", "color": "ff0000"}],
            "head": {"ref": "fix"}, "base": {"ref": "main"}, "draft": false, "body": "text"});
        let item = normalize(&pr, Kind::Merge).unwrap();
        assert_eq!((item.id, item.state, item.author.as_str()), (7, ItemState::Merged, "ann"));
        assert_eq!(item.source_branch.as_deref(), Some("fix"));
        assert_eq!(item.labels[0].color, Some(0xff0000));
        let issue = json!({"iid": 3, "web_url": "https://gitlab.com/g/p/-/issues/3", "title": "Bug", "state": "opened",
            "author": {"username": "bob"}, "labels": ["ui"], "assignees": [{"username": "eve"}], "user_notes_count": 2});
        let item = normalize(&issue, Kind::Issue).unwrap();
        assert_eq!((item.state, item.comments, item.reference()), (ItemState::Open, Some(2), "#3".to_string()));
        assert_eq!(item.assignees, vec!["eve"]);
        assert!(normalize(&json!({"number": 1, "html_url": "javascript:x", "title": "t"}), Kind::Issue).is_none());
    }

    #[test]
    fn issue_rows_skip_pull_requests() {
        let issue = json!({"number": 4, "html_url": "https://github.com/a/b/issues/4", "title": "Bug", "state": "closed", "body": "x"});
        let item = issue_row(&issue).unwrap();
        assert_eq!((item.id, item.state, item.body.as_str()), (4, ItemState::Closed, "x"));
        let pull = json!({"number": 5, "html_url": "https://github.com/a/b/pull/5", "title": "PR", "state": "open", "pull_request": {}});
        assert!(issue_row(&pull).is_none());
    }

    #[test]
    fn repo_names_are_checked() {
        assert!(valid_repo(Forge::Github, "a/b"));
        assert!(!valid_repo(Forge::Github, "a/b/c"));
        assert!(valid_repo(Forge::Gitlab, "g/sub/p"));
        assert!(!valid_repo(Forge::Gitea, "a/.."));
    }
}
