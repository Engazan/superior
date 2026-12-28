use super::*;
use crate::agents::Provider;
use history::{Cancel, Source};
use std::io::Write;
use std::sync::atomic::Ordering;
fn db() -> Db {
    Db::init(Connection::open_in_memory().unwrap()).unwrap()
}
fn all() -> Options {
    Options { since: Some(1), memory: true, skills: true, handoff: true }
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
    let mut src =
        Source { path: f.path().into(), provider: Provider::Gemini, account: "default".into(), tree: "main".into() };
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
