//! Projects: named, ordered lists of forge issues in one workspace. The
//! progress of a project is the share of its issues that are closed.

use crate::forge::dashboard::{Item, ItemState};
use crate::ui::tabs::TabColor;
use serde::{Deserialize, Serialize};

pub const MAX_NAME: usize = 80;
pub const MAX_ISSUES: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    /// Colour label in the list and on the progress bar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<TabColor>,
    /// In the order that the user chose.
    #[serde(default)]
    pub issues: Vec<ProjectIssue>,
}

/// An issue of the workspace's repository. Title, URL and state are a copy
/// of the last answer from the forge, so the list shows offline too.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectIssue {
    pub id: u64,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub closed: bool,
}

impl ProjectIssue {
    /// The issue matches every word of `query` in its title or number
    /// (`12` or `#12`); case is ignored.
    pub fn matches(&self, query: &str) -> bool {
        let title = self.title.to_lowercase();
        let number = self.id.to_string();
        query.split_whitespace().all(|word| {
            let word = word.to_lowercase();
            word.strip_prefix('#').is_some_and(|n| !n.is_empty() && number.starts_with(n))
                || number.starts_with(&word)
                || title.contains(&word)
        })
    }

    pub fn from_item(item: &Item) -> Self {
        Self { id: item.id, title: item.title.clone(), url: item.url.clone(), closed: item.state != ItemState::Open }
    }
}

/// A trimmed project name, or why it cannot be used. `existing` holds the
/// other projects of the workspace.
pub fn validate_name<'a>(name: &str, mut existing: impl Iterator<Item = &'a Project>) -> Result<String, &'static str> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Enter a project name.");
    }
    if name.chars().count() > MAX_NAME {
        return Err("Use at most 80 characters.");
    }
    if existing.any(|p| p.name.eq_ignore_ascii_case(name)) {
        return Err("A project with this name exists.");
    }
    Ok(name.to_string())
}

impl Project {
    pub fn new(name: String) -> Self {
        Self { id: crate::state::new_id(), name, color: None, issues: Vec::new() }
    }

    pub fn has(&self, id: u64) -> bool {
        self.issues.iter().any(|i| i.id == id)
    }

    /// Add `issue` at the end. Returns `false` for a duplicate or a full project.
    pub fn add_issue(&mut self, issue: ProjectIssue) -> bool {
        if self.has(issue.id) || self.issues.len() >= MAX_ISSUES {
            return false;
        }
        self.issues.push(issue);
        true
    }

    pub fn remove_issue(&mut self, id: u64) {
        self.issues.retain(|i| i.id != id);
    }

    /// Move issue `id` to the place of issue `onto`.
    pub fn move_issue(&mut self, id: u64, onto: u64) {
        let (Some(from), Some(to)) =
            (self.issues.iter().position(|i| i.id == id), self.issues.iter().position(|i| i.id == onto))
        else {
            return;
        };
        if from != to {
            let issue = self.issues.remove(from);
            self.issues.insert(to, issue);
        }
    }

    /// (closed, total).
    pub fn progress(&self) -> (usize, usize) {
        (self.issues.iter().filter(|i| i.closed).count(), self.issues.len())
    }

    /// Copy title, URL and state from fresh forge items. Returns `true` when
    /// something changed.
    pub fn apply(&mut self, items: &[Item]) -> bool {
        let mut changed = false;
        for issue in &mut self.issues {
            if let Some(item) = items.iter().find(|i| i.id == issue.id) {
                let fresh = ProjectIssue::from_item(item);
                if *issue != fresh {
                    *issue = fresh;
                    changed = true;
                }
            }
        }
        changed
    }
}

/// Percent of closed issues, rounded down; 0 for an empty project.
pub fn percent((closed, total): (usize, usize)) -> usize {
    (closed * 100).checked_div(total).unwrap_or(0)
}

/// The issue ids of `project` in its order, for example `12, 15, 7`.
pub fn export_ids(project: &Project) -> String {
    project.issues.iter().map(|i| i.id.to_string()).collect::<Vec<_>>().join(", ")
}

/// Issue ids from text such as `12, #15, 7`: commas or white space between
/// them, a `#` is allowed. Keeps the first of repeated ids.
pub fn parse_ids(text: &str) -> Result<Vec<u64>, String> {
    let mut ids = Vec::new();
    for token in text.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|t| !t.is_empty()) {
        let id = token
            .strip_prefix('#')
            .unwrap_or(token)
            .parse::<u64>()
            .ok()
            .filter(|id| *id > 0)
            .ok_or_else(|| format!("\"{token}\" is not an issue number."))?;
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    if ids.is_empty() {
        return Err("Enter issue numbers, for example 12, 15, 7.".into());
    }
    if ids.len() > MAX_ISSUES {
        return Err(format!("Import at most {MAX_ISSUES} issues at a time."));
    }
    Ok(ids)
}

/// A Latin letter without its accent, such as `č` → `c`; other characters stay.
fn plain_letter(c: char) -> char {
    const PAIRS: &[(&str, char)] = &[
        ("áàâäãåā", 'a'), ("čćç", 'c'), ("ď", 'd'), ("éèêëěē", 'e'), ("íìîïī", 'i'), ("ĺľł", 'l'),
        ("ňńñ", 'n'), ("óòôöõőø", 'o'), ("ŕř", 'r'), ("šśß", 's'), ("ť", 't'), ("úùûüůűū", 'u'),
        ("ýÿ", 'y'), ("žźż", 'z'),
    ];
    PAIRS.iter().find(|(from, _)| from.contains(c)).map_or(c, |(_, to)| *to)
}

/// The branch for an issue's worktree, for example `issue-12-fix-the-login`.
pub fn issue_branch(id: u64, title: &str) -> String {
    let mut words = String::new();
    for c in title.chars().flat_map(char::to_lowercase).map(plain_letter) {
        if c.is_ascii_alphanumeric() {
            words.push(c);
        } else if !words.ends_with('-') {
            words.push('-');
        }
        if words.len() >= 40 {
            break;
        }
    }
    let words = words.trim_matches('-');
    if words.is_empty() { format!("issue-{id}") } else { format!("issue-{id}-{words}") }
}

/// The task text for an agent: the issue reference, its title, URL and
/// description. The description is cut so the text fits in `limit` bytes.
pub fn issue_task(repo: &str, item: &Item, limit: usize) -> String {
    let head = format!("Implement issue #{} of {repo}: {}\n{}\n", item.id, item.title, item.url);
    let body = item.body.trim();
    if body.is_empty() {
        return head;
    }
    let intro = "\nDescription:\n";
    let room = limit.saturating_sub(head.len() + intro.len());
    if room == 0 {
        return head;
    }
    let mut end = body.len().min(room);
    while !body.is_char_boundary(end) {
        end -= 1;
    }
    format!("{head}{intro}{}", &body[..end])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forge::dashboard::Kind;

    fn issue(id: u64) -> ProjectIssue {
        ProjectIssue { id, title: format!("t{id}"), url: format!("https://x/{id}"), closed: false }
    }

    fn item(id: u64, state: ItemState, body: &str) -> Item {
        Item {
            id, kind: Kind::Issue, title: format!("new{id}"), state, url: format!("https://y/{id}"),
            created_at: None, updated_at: None, author: String::new(), assignees: vec![], labels: vec![],
            comments: None, draft: false, pipeline: None, conflicts: None, source_branch: None,
            target_branch: None, body: body.into(),
        }
    }

    fn project(ids: &[u64]) -> Project {
        Project { id: "p".into(), name: "BlackArea".into(), color: None, issues: ids.iter().map(|&i| issue(i)).collect() }
    }

    fn ids(p: &Project) -> Vec<u64> {
        p.issues.iter().map(|i| i.id).collect()
    }

    #[test]
    fn validates_names() {
        let others = [project(&[])];
        assert_eq!(validate_name("  Web  ", others.iter()), Ok("Web".into()));
        assert!(validate_name("   ", others.iter()).is_err());
        assert!(validate_name("blackarea", others.iter()).is_err());
        assert!(validate_name(&"x".repeat(81), others.iter()).is_err());
        assert!(validate_name(&"é".repeat(80), others.iter()).is_ok());
    }

    #[test]
    fn adds_and_removes_issues() {
        let mut p = project(&[1]);
        assert!(!p.add_issue(issue(1)));
        assert!(p.add_issue(issue(2)));
        assert_eq!(ids(&p), [1, 2]);
        p.remove_issue(1);
        assert_eq!(ids(&p), [2]);
        let mut full = project(&(1..=MAX_ISSUES as u64).collect::<Vec<_>>());
        assert!(!full.add_issue(issue(999)));
    }

    #[test]
    fn moves_issues() {
        let mut p = project(&[1, 2, 3, 4]);
        p.move_issue(1, 3);
        assert_eq!(ids(&p), [2, 3, 1, 4]);
        p.move_issue(4, 2);
        assert_eq!(ids(&p), [4, 2, 3, 1]);
        p.move_issue(9, 2);
        assert_eq!(ids(&p), [4, 2, 3, 1]);
    }

    #[test]
    fn counts_progress() {
        let mut p = project(&[1, 2, 3]);
        assert_eq!((p.progress(), percent(p.progress())), ((0, 3), 0));
        assert!(p.apply(&[item(2, ItemState::Closed, ""), item(7, ItemState::Closed, "")]));
        assert_eq!(p.issues[1], ProjectIssue { id: 2, title: "new2".into(), url: "https://y/2".into(), closed: true });
        assert_eq!(p.issues[0], issue(1));
        assert!(!p.apply(&[item(2, ItemState::Closed, "")]));
        assert_eq!((p.progress(), percent(p.progress())), ((1, 3), 33));
        assert_eq!(percent((0, 0)), 0);
    }

    #[test]
    fn builds_issue_task() {
        let task = issue_task("a/b", &item(12, ItemState::Open, " Fix it. "), crate::control::MAX_PROMPT);
        assert_eq!(task, "Implement issue #12 of a/b: new12\nhttps://y/12\n\nDescription:\nFix it.");
        assert_eq!(issue_task("a/b", &item(3, ItemState::Open, ""), crate::control::MAX_PROMPT), "Implement issue #3 of a/b: new3\nhttps://y/3\n");
        let long = issue_task("a/b", &item(1, ItemState::Open, &"ž".repeat(100)), 80);
        assert!(long.len() <= 80 && long.ends_with('ž'));
    }

    #[test]
    fn the_colour_is_saved_and_old_projects_have_none() {
        let old: Project = serde_json::from_str(r#"{"id":"p","name":"BlackArea"}"#).unwrap();
        assert_eq!(old.color, None);
        let mut project = project(&[1]);
        project.color = Some(TabColor::Teal);
        let json = serde_json::to_string(&project).unwrap();
        assert!(json.contains(r#""color":"teal""#));
        assert_eq!(serde_json::from_str::<Project>(&json).unwrap(), project);
    }

    #[test]
    fn issue_branches_are_short_valid_names() {
        assert_eq!(issue_branch(12, "Fix the login: OAuth (v2)!"), "issue-12-fix-the-login-oauth-v2");
        assert_eq!(issue_branch(3, "Žltý kôň"), "issue-3-zlty-kon");
        assert_eq!(issue_branch(1293, "Formuláre: pomocné texty"), "issue-1293-formulare-pomocne-texty");
        assert_eq!(issue_branch(4, "…"), "issue-4");
        let long = issue_branch(5, &"word ".repeat(30));
        assert!(long.len() <= "issue-5-".len() + 41, "{long}");
        for name in [issue_branch(12, "a/b..c"), long] {
            assert!(crate::git::valid_branch(&name), "{name}");
        }
    }

    #[test]
    fn ids_export_and_import_in_order() {
        let p = project(&[12, 15, 7]);
        assert_eq!(export_ids(&p), "12, 15, 7");
        assert_eq!(parse_ids(&export_ids(&p)), Ok(vec![12, 15, 7]));
        assert_eq!(parse_ids(" #3,4 ;5\n3,, "), Ok(vec![3, 4, 5]));
        assert!(parse_ids("12, abc").unwrap_err().contains("abc"));
        assert!(parse_ids("0").is_err());
        assert!(parse_ids(" , ").is_err());
        let many = (1..=MAX_ISSUES as u64 + 1).map(|i| i.to_string()).collect::<Vec<_>>().join(",");
        assert!(parse_ids(&many).is_err());
    }

    #[test]
    fn issues_match_words_of_the_title_or_the_number() {
        let i = ProjectIssue { id: 123, title: "Fix the Login page".into(), url: String::new(), closed: false };
        for query in ["", "login", "LOGIN fix", "#12", "123", "12 page"] {
            assert!(i.matches(query), "{query}");
        }
        for query in ["logout", "#4", "#", "login 9"] {
            assert!(!i.matches(query), "{query}");
        }
    }
}
