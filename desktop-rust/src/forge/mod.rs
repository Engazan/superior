//! Forge integrations (GitHub, GitLab, Gitea): REST access with a personal
//! access token, repository lists, authenticated clone and the dashboard.
//! Ported from the Electron app's `integrations.service.ts` and `forge-project.ts`.

pub mod attention;
pub mod dashboard;
pub mod secrets;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;
use url::Url;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Forge {
    Github,
    Gitlab,
    Gitea,
}

impl Forge {
    pub const ALL: [Forge; 3] = [Forge::Github, Forge::Gitlab, Forge::Gitea];

    pub fn label(self) -> &'static str {
        match self {
            Forge::Github => "GitHub",
            Forge::Gitlab => "GitLab",
            Forge::Gitea => "Gitea",
        }
    }

    /// Full color logo (rendered as an image).
    pub fn logo(self) -> &'static str {
        match self {
            Forge::Github => "logos/github.svg",
            Forge::Gitlab => "logos/gitlab.svg",
            Forge::Gitea => "logos/gitea.svg",
        }
    }

    /// One color mark (tinted like the other UI icons).
    pub fn mark(self) -> &'static str {
        match self {
            Forge::Github => "github",
            Forge::Gitlab => "gitlab",
            Forge::Gitea => "gitea",
        }
    }

    pub fn merge_label(self) -> &'static str {
        match self {
            Forge::Gitlab => "Merge requests",
            _ => "Pull requests",
        }
    }

    pub fn default_url(self) -> &'static str {
        match self {
            Forge::Github => "https://github.com",
            Forge::Gitlab => "https://gitlab.com",
            Forge::Gitea => "",
        }
    }
}

/// A saved connection. The token lives in the OS keychain, not here.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Integration {
    pub id: String,
    pub forge: Forge,
    pub name: String,
    pub base_url: String,
    /// Login of the token owner, from the connection test.
    #[serde(default)]
    pub username: Option<String>,
}

/// Which forge repository a workspace belongs to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForgeBinding {
    pub integration: String,
    pub full_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ForgeError {
    MissingToken,
    MissingUrl,
    Unauthorized,
    NotFound,
    RateLimited,
    Network(String),
    Http(u16),
    InvalidRepo,
    DestExists,
    Clone(String),
}

impl fmt::Display for ForgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ForgeError::MissingToken => write!(f, "Enter an access token."),
            ForgeError::MissingUrl => write!(f, "Enter the server URL."),
            ForgeError::Unauthorized => write!(f, "The token was rejected. Check it and its scopes."),
            ForgeError::NotFound => write!(f, "Not found. Check the URL and the token's access."),
            ForgeError::RateLimited => write!(f, "Rate limited by the server. Try again later."),
            ForgeError::Network(e) => write!(f, "Cannot reach the server: {e}"),
            ForgeError::Http(code) => write!(f, "The server answered HTTP {code}."),
            ForgeError::InvalidRepo => write!(f, "This repository URL does not belong to the integration."),
            ForgeError::DestExists => write!(f, "The target folder exists and is not empty."),
            ForgeError::Clone(e) => write!(f, "Clone failed: {e}"),
        }
    }
}

/// The REST API root: api.github.com, /api/v3 (GitHub Enterprise), /api/v4, /api/v1.
pub fn api_base(forge: Forge, base_url: &str) -> String {
    let url = base_url.trim().trim_end_matches('/');
    match forge {
        Forge::Github => {
            let public = url.is_empty()
                || ["https://github.com", "https://www.github.com", "https://api.github.com"]
                    .iter()
                    .any(|u| url.eq_ignore_ascii_case(u));
            if public { "https://api.github.com".into() } else { format!("{url}/api/v3") }
        }
        Forge::Gitlab => format!("{}/api/v4", if url.is_empty() { "https://gitlab.com" } else { url }),
        Forge::Gitea => format!("{url}/api/v1"),
    }
}

fn agent(timeout: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(timeout)))
        // Never forward a token on a redirect.
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into()
}

/// GET `api_base + path` with the forge's auth header; returns the JSON body.
pub(crate) fn get(forge: Forge, base_url: &str, token: &str, path: &str) -> Result<Value, ForgeError> {
    if token.is_empty() {
        return Err(ForgeError::MissingToken);
    }
    let url = format!("{}{path}", api_base(forge, base_url));
    let request = agent(15).get(&url).header("Accept", "application/json").header("User-Agent", "Superior");
    let request = match forge {
        Forge::Github => request.header("Authorization", &format!("Bearer {token}")),
        Forge::Gitlab => request.header("PRIVATE-TOKEN", token),
        Forge::Gitea => request.header("Authorization", &format!("token {token}")),
    };
    let mut response = request.call().map_err(|e| ForgeError::Network(e.to_string()))?;
    let status = response.status().as_u16();
    let limited = response.headers().get("x-ratelimit-remaining").is_some_and(|v| v == "0");
    match status {
        200..=299 => response.body_mut().read_json::<Value>().map_err(|e| ForgeError::Network(e.to_string())),
        429 => Err(ForgeError::RateLimited),
        403 if limited => Err(ForgeError::RateLimited),
        401 | 403 => Err(ForgeError::Unauthorized),
        404 => Err(ForgeError::NotFound),
        code => Err(ForgeError::Http(code)),
    }
}

pub(crate) fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Check the token; returns the login of its owner.
pub fn test_connection(forge: Forge, base_url: &str, token: &str) -> Result<String, ForgeError> {
    if token.trim().is_empty() {
        return Err(ForgeError::MissingToken);
    }
    if forge != Forge::Github && base_url.trim().is_empty() {
        return Err(ForgeError::MissingUrl);
    }
    let user = get(forge, base_url, token.trim(), "/user")?;
    let login = [str_of(&user, "login"), str_of(&user, "username")].into_iter().find(|s| !s.is_empty());
    Ok(login.unwrap_or_default().to_string())
}

#[derive(Clone, Debug)]
pub struct RemoteRepo {
    pub full_name: String,
    pub description: String,
    pub clone_url: String,
    pub private: bool,
}

/// Repositories the token can access, sorted by name.
pub fn list_repos(integration: &Integration, token: &str) -> Result<Vec<RemoteRepo>, ForgeError> {
    let path = match integration.forge {
        Forge::Github => "/user/repos?per_page=100&sort=updated",
        Forge::Gitlab => "/projects?membership=true&per_page=100&simple=true&order_by=last_activity_at",
        Forge::Gitea => "/user/repos?limit=50&page=1",
    };
    let data = get(integration.forge, &integration.base_url, token, path)?;
    let gitlab = integration.forge == Forge::Gitlab;
    let mut repos: Vec<RemoteRepo> = data
        .as_array()
        .map(|rows| {
            rows.iter()
                .map(|r| RemoteRepo {
                    full_name: str_of(r, if gitlab { "path_with_namespace" } else { "full_name" }).to_string(),
                    description: str_of(r, "description").to_string(),
                    clone_url: str_of(r, if gitlab { "http_url_to_repo" } else { "clone_url" }).to_string(),
                    private: if gitlab { str_of(r, "visibility") != "public" } else { r["private"].as_bool().unwrap_or(false) },
                })
                .filter(|r| !r.clone_url.is_empty() && !r.full_name.is_empty())
                .collect()
        })
        .unwrap_or_default();
    repos.sort_by_key(|r| r.full_name.to_lowercase());
    Ok(repos)
}

/// "owner/repo" style path: word characters, dots and dashes; no `.` or `..` parts.
fn repository_name(value: &str) -> Option<String> {
    let parts: Vec<&str> = value.split('/').collect();
    let ok = parts.len() >= 2
        && parts.iter().all(|p| {
            !p.is_empty() && *p != "." && *p != ".." && p.chars().all(|c| c.is_alphanumeric() || "_.-".contains(c))
        });
    ok.then(|| value.to_string())
}

/// The repository path of `origin` when it is hosted on the integration's server.
pub fn repo_from_origin(origin: &str, integration: &Integration) -> Option<String> {
    let origin = origin.trim();
    let (host, path) = if origin.contains("://") {
        let url = Url::parse(origin).ok()?;
        if !["https", "http", "ssh"].contains(&url.scheme()) || url.query().is_some() || url.fragment().is_some() {
            return None;
        }
        (url.host_str()?.to_lowercase(), url.path().to_string())
    } else {
        // scp-like: git@host:owner/repo.git
        let rest = origin.split_once('@').map_or(origin, |(_, r)| r);
        let (host, path) = rest.split_once(':')?;
        (host.to_lowercase(), path.to_string())
    };
    let base_raw = if integration.base_url.trim().is_empty() { integration.forge.default_url() } else { integration.base_url.trim() };
    let base = Url::parse(base_raw).ok()?;
    let base_host = base.host_str()?.to_lowercase();
    let public_github = integration.forge == Forge::Github
        && ["github.com", "www.github.com", "api.github.com"].contains(&base_host.as_str());
    let matches = if public_github { ["github.com", "www.github.com"].contains(&host.as_str()) } else { host == base_host };
    if !matches {
        return None;
    }
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let prefix = if public_github { "" } else { base.path().trim_matches('/') };
    let path = if prefix.is_empty() { path } else { path.strip_prefix(prefix)?.strip_prefix('/')? };
    repository_name(path)
}

/// Read `remote.origin.url` and find the one integration that hosts it.
pub fn match_project(folder: &Path, integrations: &[Integration]) -> Option<ForgeBinding> {
    let origin = crate::git::run(folder, &["config", "--get", "remote.origin.url"]).ok()?;
    let mut found = integrations
        .iter()
        .filter_map(|i| repo_from_origin(&origin, i).map(|full_name| ForgeBinding { integration: i.id.clone(), full_name }));
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

/// Clone over HTTPS into `parent/<repo>`. The token goes in an ephemeral
/// `http.<origin>.extraHeader` from the environment, never in argv or the URL.
pub fn clone(integration: &Integration, token: &str, repo: &RemoteRepo, parent: &Path) -> Result<PathBuf, ForgeError> {
    let url = Url::parse(&repo.clone_url).map_err(|_| ForgeError::InvalidRepo)?;
    let api_https = api_base(integration.forge, &integration.base_url).starts_with("https:");
    let scheme_ok = url.scheme() == "https" || (url.scheme() == "http" && !api_https);
    if !scheme_ok || !url.username().is_empty() || url.password().is_some() {
        return Err(ForgeError::InvalidRepo);
    }
    repo_from_origin(&repo.clone_url, integration).ok_or(ForgeError::InvalidRepo)?;
    let name = repo.full_name.rsplit('/').next().unwrap_or("repo").trim_end_matches(".git").trim();
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\']) {
        return Err(ForgeError::InvalidRepo);
    }
    let dest = parent.join(name);
    if dest.exists() && std::fs::read_dir(&dest).map(|mut d| d.next().is_some()).unwrap_or(true) {
        return Err(ForgeError::DestExists);
    }
    use base64::Engine;
    let cred = if integration.forge == Forge::Gitlab { format!("oauth2:{token}") } else { format!("{token}:") };
    let header = format!("Authorization: Basic {}", base64::engine::general_purpose::STANDARD.encode(cred));
    let origin = url.origin().ascii_serialization();
    let out = std::process::Command::new("git")
        .args(["clone", "--", repo.clone_url.as_str()])
        .arg(&dest)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_CONFIG_COUNT", "2")
        .env("GIT_CONFIG_KEY_0", format!("http.{origin}/.extraHeader"))
        .env("GIT_CONFIG_VALUE_0", header)
        .env("GIT_CONFIG_KEY_1", "http.followRedirects")
        .env("GIT_CONFIG_VALUE_1", "false")
        .output()
        .map_err(|e| ForgeError::Clone(e.to_string()))?;
    if !out.status.success() {
        let _ = std::fs::remove_dir_all(&dest);
        let err = String::from_utf8_lossy(&out.stderr);
        let last = err.lines().rfind(|l| !l.trim().is_empty()).unwrap_or("unknown error");
        return Err(ForgeError::Clone(redact(last)));
    }
    Ok(dest)
}

/// Hide `//user:secret@` credentials that git may echo.
fn redact(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("//") {
        out.push_str(&rest[..i + 2]);
        rest = &rest[i + 2..];
        let end = rest.find(|c: char| c.is_whitespace() || c == '/').unwrap_or(rest.len());
        if let Some(at) = rest[..end].find('@') {
            out.push_str("***@");
            rest = &rest[at + 1..];
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn integration(forge: Forge, base: &str) -> Integration {
        Integration { id: "i".into(), forge, name: "x".into(), base_url: base.into(), username: None }
    }

    #[test]
    fn api_bases() {
        assert_eq!(api_base(Forge::Github, ""), "https://api.github.com");
        assert_eq!(api_base(Forge::Github, "https://github.com/"), "https://api.github.com");
        assert_eq!(api_base(Forge::Github, "https://ghe.acme.io"), "https://ghe.acme.io/api/v3");
        assert_eq!(api_base(Forge::Gitlab, ""), "https://gitlab.com/api/v4");
        assert_eq!(api_base(Forge::Gitea, "https://git.acme.io"), "https://git.acme.io/api/v1");
    }

    #[test]
    fn origins_match_their_integration() {
        let gh = integration(Forge::Github, "https://github.com");
        assert_eq!(repo_from_origin("git@github.com:acme/app.git", &gh).as_deref(), Some("acme/app"));
        assert_eq!(repo_from_origin("https://github.com/acme/app", &gh).as_deref(), Some("acme/app"));
        assert_eq!(repo_from_origin("https://gitlab.com/acme/app.git", &gh), None);
        assert_eq!(repo_from_origin("https://github.com/acme/../x", &gh), None);
        let gl = integration(Forge::Gitlab, "https://git.acme.io/gitlab");
        assert_eq!(repo_from_origin("https://git.acme.io/gitlab/grp/sub/app.git", &gl).as_deref(), Some("grp/sub/app"));
        assert_eq!(repo_from_origin("https://git.acme.io/other/app.git", &gl), None);
    }

    #[test]
    fn redacts_credentials() {
        assert_eq!(redact("fatal: https://tok:x@github.com/a/b"), "fatal: https://***@github.com/a/b");
        assert_eq!(redact("no url here"), "no url here");
    }
}
