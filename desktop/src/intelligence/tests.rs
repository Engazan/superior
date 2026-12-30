use super::*;
use crate::agents::Provider;
use history::{Cancel, Source};
use std::io::Write;
use std::sync::atomic::Ordering;
fn db() -> Db {
    Db::init(Connection::open_in_memory().unwrap()).unwrap()
}
fn all() -> Options {
    Options { since: Some(1), memory: true, skills: true, handoff: true, ..Default::default() }
}
#[test]
fn old_settings_opt_into_nothing() {
    let settings: crate::state::Settings = serde_json::from_str("{}").unwrap();
    assert!(settings.intelligence.is_empty());
    assert!(serde_json::to_value(settings).unwrap().get("intelligence").is_none());
    let opts: Options = serde_json::from_str("{}").unwrap();
    for kind in ["memory", "history", "context", "skills"] {
        assert!(!opts.enabled(kind));
    }
    let mut store = db();
    assert!(store.instructions(opts, "task", true).unwrap().is_empty());
    assert!(store.request(opts, "pane", "context", "get", &Value::Null).is_err());
}
#[test]
fn history_incremental_and_cancellable() -> Result<()> {
    let mut f = tempfile::NamedTempFile::new()?;
    let src = Source {
        tree_id: String::new(),
        path: f.path().into(),
        account: "Work".into(),
        tree: "test-branch".into(),
        provider: Provider::Claude,
    };
    let msg = |t: &str, body: &str| json!({"timestamp":t,"type":"user","message":{"content":body}});
    writeln!(f, "{}", msg("2025-12-01T00:00:00Z", "old"))?;
    writeln!(f, "{}", msg("2026-03-01T00:00:00Z", "needle password=abc"))?;
    write!(f, "{}", msg("2026-03-01T00:00:00Z", "partial"))?;
    let since = crate::usage::rfc3339_ms("2026-01-01T00:00:00Z");
    let mut d = db();
    let cancel = Cancel::default();
    for _ in 0..2 {
        d.index(&src, since, &cancel)?;
    }
    assert_eq!(d.search("", 0)?.len(), 1);
    assert_eq!(d.search_tree("needle", 0, Some(""))?.len(), 1);
    assert!(d.search_tree("needle", 0, Some("other"))?.is_empty());
    let hits = d.search("needle tree:test agent:claude account:work date:2026-03", 0)?;
    assert_eq!(hits.len(), 1);
    assert!(!hits[0].body.contains("abc"));
    assert!(d.search("needle agent:codex", 0)?.is_empty());
    writeln!(f)?;
    cancel.store(true, Ordering::Release);
    d.index(&src, None, &cancel)?;
    assert_eq!(d.search("", 0)?.len(), 1);
    cancel.store(false, Ordering::Release);
    d.index(&src, since, &cancel)?;
    assert_eq!(d.search("", 0)?.len(), 2);
    d.index(&src, None, &cancel)?;
    assert_eq!(d.search("", 0)?.len(), 3);
    std::fs::write(&src.path, format!("{}\n", msg("2026-04-04T00:00:00Z", "replacement")))?;
    d.index(&src, since, &cancel)?;
    assert_eq!(d.search("", 0)?[0].body, "replacement");
    assert_eq!(d.search("", 0)?.len(), 1);
    d.clear("history")?;
    assert!(d.search("", 0)?.is_empty());
    Ok(())
}
#[test]
fn gemini_rewrites_and_codex_tools() -> Result<()> {
    let mut d = db();
    let mut f = tempfile::NamedTempFile::new()?;
    let mut src = Source {
        tree_id: String::new(),
        path: f.path().into(),
        provider: Provider::Gemini,
        account: "default".into(),
        tree: "main".into(),
    };
    for body in ["draft", "final"] {
        writeln!(f, "{}", json!({"type":"gemini","content":body,"id":"abc","toolCalls":[{"name":"invisible"}]}))?;
    }
    d.index(&src, None, &Cancel::default())?;
    assert_eq!(d.search("", 0)?.len(), 1);
    assert_eq!(d.search("", 0)?[0].body, "final");
    let mut codex = tempfile::NamedTempFile::new()?;
    src.path = codex.path().into();
    src.provider = Provider::Codex;
    writeln!(
        codex,
        "{}",
        json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"text":"answer"}]}})
    )?;
    writeln!(codex, "{}", json!({"type":"response_item","payload":{"type":"function_call","name":"invisible"}}))?;
    d.index(&src, None, &Cancel::default())?;
    assert_eq!(d.search("", 0)?.len(), 2);
    assert!(d.search("invisible", 0)?.is_empty());
    Ok(())
}
#[test]
fn approval_is_desktop_only_and_revisions_are_isolated() -> Result<()> {
    let mut d = db();
    for kind in ["memory", "skills"] {
        let proposal = json!({"title":"Build","body":"first","category":"Solutions","status":"approved"});
        d.request(all(), "agent", kind, "propose", &proposal)?;
        assert!(d.request(all(), "agent", kind, "approve", &proposal).is_err());
        assert!(d.list(kind, "approved")?.is_empty());
        let e = d.list(kind, "pending")?.remove(0);
        let id = e.id;
        d.review(kind, e, "Approve")?;
        assert_eq!(d.list(kind, "approved")?.len(), 1);
        assert!(db().list(kind, "approved")?.is_empty());
        let mut next = proposal.clone();
        next["base"] = json!(id);
        next["body"] = json!("second");
        d.request(all(), "agent", kind, "propose", &next)?;
        assert_eq!(d.list(kind, "approved")?[0].body, "first");
        let e = d.list(kind, "pending")?.remove(0);
        d.review(kind, e, "Approve")?;
        assert_eq!(d.list(kind, "archived")?[0].body, "first");
        let e = d.list(kind, "approved")?.remove(0);
        assert_eq!(e.revision, 2);
        d.review(kind, e.clone(), "Disable")?;
        assert!(d.list(kind, "approved")?.is_empty());
        d.review(kind, e.clone(), "Enable")?;
        d.review(kind, e, "Delete")?;
        assert!(d.list(kind, "archived")?.is_empty());
    }
    Ok(())
}
#[test]
fn repeated_handoff_preserves_task_and_prior_decisions() -> Result<()> {
    let mut d = db();
    d.update("a", &json!({"decisions":"keep SQL","failed":"approach A"}))?;
    d.continue_task("a", "b", "original task")?;
    d.update("b", &json!({"tests":"unit passed","next":"integration"}))?;
    d.continue_task("b", "c", "intermediate prompt")?;
    let data = d.context("c")?;
    assert_eq!(data["task"], "a");
    assert_eq!(data["original"], "original task");
    assert_eq!(data["decisions"], "keep SQL");
    assert_eq!(data["tests"], "unit passed");
    assert!(d.update("c", &json!({"task":"other"})).is_err());
    d.clear("context")?;
    assert_eq!(d.context("c")?, json!({"task":"c"}));
    Ok(())
}
#[test]
fn redaction() {
    for s in [
        "Authorization: Bearer abc123",
        "api_key='abc123'",
        "https://u:abc123@example.org",
        "-----BEGIN PRIVATE KEY-----\nabc123\n-----END PRIVATE KEY-----",
    ] {
        assert!(!clean(s).contains("abc123"));
    }
}
#[test]
fn one_feature_at_a_time_and_prompt_limits() -> Result<()> {
    let mut store = db();
    let opts = Options { memory: true, ..Default::default() };
    let data = json!({"title":"Build","category":"Solutions","body":"Use cargo test. password=abc123"});
    store.request(opts, "a", "memory", "propose", &data)?;
    assert!(store.request(opts, "a", "skills", "propose", &data).is_err());
    assert!(store.request(opts, "a", "history", "search", &json!("cargo")).is_err());
    assert!(store.request(opts, "a", "context", "get", &Value::Null).is_err());
    assert!(!store.instructions(opts, "build", true)?.contains("cargo test"));
    let e = store.list("memory", "pending")?.remove(0);
    store.review("memory", e, "Approve")?;
    let prompt = store.instructions(opts, "build", true)?;
    assert!(prompt.contains("cargo test"));
    assert!(!prompt.contains("abc123") && !prompt.contains("skills") && !prompt.contains("context update"));
    let msg =
        json!({"type":"user","message":{"content":format!("task\n<superior-project>{prompt}\n</superior-project>")}});
    assert_eq!(crate::chat::parse_claude(&msg)[0].text, "task");
    store.start_task("pane", "first")?;
    store.start_task("pane", "second")?;
    assert_eq!(store.context("pane")?["original"], "first");
    store.clear("memory")?;
    assert_eq!(store.context("pane")?["original"], "first");
    assert!(store.list("memory", "approved")?.is_empty());
    Ok(())
}
#[test]
fn corrupt_storage_fails_without_overwriting_file() -> Result<()> {
    let f = tempfile::NamedTempFile::new()?;
    std::fs::write(f.path(), b"invalid database")?;
    assert!(Db::init(Connection::open(f.path())?).is_err());
    assert_eq!(std::fs::read(f.path())?, b"invalid database");
    Ok(())
}
#[test]
fn manual_import_matches_only_confirmed_roots() -> Result<()> {
    let root = tempfile::tempdir()?;
    let other = tempfile::tempdir()?;
    let home = tempfile::tempdir()?;
    let ws: crate::state::Workspace = serde_json::from_value(json!({"id":"project","name":"test","path":root.path()}))?;
    let p: crate::state::AgentProfile = serde_json::from_value(
        json!({"id":"account","name":"test","provider":"codex","dir":home.path(),"builtin":false}),
    )?;
    let folder = p.data_dir().join("sessions/2026/12/28");
    std::fs::create_dir_all(&folder)?;
    for (name, path) in [("yes", root.path()), ("no", other.path())] {
        std::fs::write(
            folder.join(format!("{name}.jsonl")),
            json!({"type":"session_meta","payload":{"cwd":path}}).to_string(),
        )?;
    }
    let sources = history::discover(&ws, &[p], &Cancel::default());
    assert_eq!(sources.len(), 1);
    assert!(sources[0].path.ends_with("yes.jsonl"));
    Ok(())
}

use super::checkpoints::{GitState, Policy, Snapshot};
use crate::state::Target;
fn sample(tree: Option<&str>, pane: &str) -> Snapshot {
    Snapshot {
        target: Target { workspace: "project".into(), worktree: tree.map(String::from) },
        pane: pane.into(),
        agent: "codex".into(),
        account: "work".into(),
        role: Some("backend".into()),
        original: "test task".into(),
        body: "change password=abc123".into(),
        git: GitState { branch: Some("same".into()), ..Default::default() },
        reason: "checkpoint".into(),
    }
}
#[test]
fn isolation_uses_ids_not_branches_or_time() -> Result<()> {
    let db = db();
    let mut a = sample(Some("a"), "A");
    let b = sample(Some("b"), "B");
    let root = sample(None, "root");
    let first = db.checkpoint(&a, Some("Login API"), false)?.unwrap();
    let id = first["handoff_id"].as_str().unwrap();
    db.checkpoint(&b, None, false)?;
    db.checkpoint(&root, None, false)?;
    assert!(!first["body"].as_str().unwrap().contains("abc123"));
    assert!(db.load(id, &b.target, false).is_err());
    assert!(db.load(id, &root.target, false).is_err());
    assert!(db.archive(&b.target, id).is_err());
    assert!(db.resume(&b.target, "x", id, false).is_err());
    assert_eq!(db.list_handoffs(&a.target, false, None)?.len(), 1);
    assert_eq!(db.list_handoffs(&a.target, true, None)?.len(), 3);
    a.git.branch = Some("renamed".into());
    let last = db.checkpoint(&a, None, false)?.unwrap();
    assert_eq!(last["previous_handoff"], id);
    assert_eq!(last["checkpoint"], 2);
    assert_eq!(last["name"], "Login API");
    assert_eq!(db.latest(&a.target, "A")?["handoff_id"], last["handoff_id"]);
    assert!(db.resume(&a.target, "new", id, false).is_err());
    let c = sample(Some("a"), "C");
    db.checkpoint(&c, Some("Login UI"), false)?;
    assert_eq!(db.latest(&a.target, "fresh")?["choices"].as_array().unwrap().len(), 2);
    assert_eq!(db.latest(&a.target, "A")?["task_id"], "A");
    assert!(db.resume(&a.target, "C", last["handoff_id"].as_str().unwrap(), false).is_err());
    db.complete(&a.target, "A")?;
    assert_eq!(db.latest(&a.target, "fresh")?["task_id"], "C");
    assert!(db.checkpoint(&a, None, false).is_err());
    Ok(())
}
#[test]
fn transfer_confirmation_and_cross_tree_fork() -> Result<()> {
    let db = db();
    let a = sample(Some("a"), "first");
    let b = sample(Some("b"), "second");
    db.update("first", &json!({"next":"finish API"}))?;
    let cp = db.checkpoint(&a, None, false)?.unwrap();
    let id = cp["handoff_id"].as_str().unwrap();
    db.offer(id, "first", "successor")?;
    assert!(db.resume(&a.target, "other", id, false).is_err());
    let mut changed = sample(Some("a"), "first");
    changed.body.push_str("\nThe outgoing agent finished.");
    assert!(db.checkpoint(&changed, None, true)?.is_none());
    assert_eq!(db.latest(&a.target, "successor")?["handoff_id"], id);
    assert_eq!(db.status(&a.target, "first")?["transfers"][0]["accepted"], false);
    db.resume(&a.target, "successor", id, false)?;
    assert_eq!(db.status(&a.target, "first")?["transfers"][0]["accepted"], true);
    assert_eq!(db.context("successor")?["next"], "finish API");
    assert!(db.update("first", &json!({"next":"bad"})).is_err());
    db.resume(&b.target, "second", id, true)?;
    assert_ne!(db.context("second")?["task"], "first");
    db.update("second", &json!({"next":"forked"}))?;
    assert_eq!(db.context("successor")?["next"], "finish API");
    db.continue_task("successor", "third", "ignore")?;
    assert_eq!(db.status(&a.target, "third")?["owner"], "third");
    assert_eq!(db.context("third")?["next"], "finish API");
    Ok(())
}
#[test]
fn archive_expiry_and_automatic_deduplication() -> Result<()> {
    let mut db = db();
    let mut s = sample(None, "first");
    let one = db.checkpoint(&s, None, true)?.unwrap();
    assert!(db.checkpoint(&s, None, true)?.is_none());
    s.body.push_str("update");
    // A changed secret is redacted before comparing snapshots.
    assert!(db.checkpoint(&s, None, true)?.is_none());
    s.body.push_str("\nNew work");
    let two = db.checkpoint(&s, None, true)?.unwrap();
    let id = two["handoff_id"].as_str().unwrap();
    db.archive(&s.target, id)?;
    assert!(db.resume(&s.target, "other", id, false).is_err());
    assert_eq!(db.list_handoffs(&s.target, false, Some("first"))?.len(), 2);
    assert_eq!(db.latest(&s.target, "first")?["handoff_id"], one["handoff_id"]);
    db.0.execute("UPDATE checkpoints SET stamp=0", [])?;
    db.prune_handoffs(14)?;
    assert!(db.list_handoffs(&s.target, true, None)?.is_empty());
    db.checkpoint(&s, None, false)?;
    db.clear("context")?;
    assert!(db.list_handoffs(&s.target, true, None)?.is_empty());
    Ok(())
}
#[test]
fn migrate_old_handoff_settings_and_search() -> Result<()> {
    let opts: Options = serde_json::from_str(r#"{"handoff":true}"#)?;
    assert_eq!(opts.checkpoints, Policy::default());
    let c = Connection::open_in_memory()?;
    c.execute_batch("CREATE TABLE sessions(id INTEGER PRIMARY KEY, source TEXT UNIQUE, provider TEXT, account TEXT, tree TEXT); INSERT INTO sessions(tree) VALUES('main'); CREATE TABLE tasks(pane TEXT PRIMARY KEY,task TEXT); CREATE TABLE context(task TEXT PRIMARY KEY,data TEXT); PRAGMA user_version=1;")?;
    let db = Db::init(c)?;
    assert_eq!(db.0.query_row("SELECT tree_id FROM sessions", [], |r| r.get::<_, Option<String>>(0))?, None);
    assert!(db.checkpoint(&sample(None, "x"), None, false)?.is_some());
    Ok(())
}
#[test]
fn git_verification_reports_dirty_files_and_branch_changes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let cwd = dir.path();
    let run = |args: &[&str]| crate::git::run(cwd, args).map_err(anyhow::Error::msg);
    run(&["init", "-b", "original"])?;
    std::fs::write(cwd.join("work.txt"), "start\n")?;
    run(&["add", "work.txt"])?;
    run(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.com",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "-m",
        "initial",
    ])?;
    std::fs::write(cwd.join("work.txt"), "one\n")?;
    let before = GitState::read(cwd);
    std::fs::write(cwd.join("work.txt"), "two\n")?;
    run(&["branch", "-m", "renamed"])?;
    let check = before.check(&GitState::read(cwd));
    assert_eq!(check["branch_changed"], true);
    assert_eq!(check["head_changed"], false);
    assert_eq!(check["changed_tracked_files"], json!(["work.txt"]));
    Ok(())
}
