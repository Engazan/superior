//! Exercise the real installer with disposable account folders only.
use std::process::Command;

#[test]
fn cli_routes_guides_to_the_selected_account() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_superior"))
            .env("HOME", root)
            .env("SUPERIOR_AGENT_PROVIDER", "codex")
            .env("CODEX_HOME", root.join("custom codex"))
            .env("CLAUDE_CONFIG_DIR", root.join("claude"))
            .env("GEMINI_CLI_HOME", root.join("gemini"))
            .arg("skill")
            .args(args)
            .output()
            .unwrap()
    };
    let preview = run(&["print", "superior-handoff"]);
    assert!(String::from_utf8_lossy(&preview.stdout).contains("superior handoff resume"));
    assert!(!run(&["install", "--codex", "--claude"]).status.success());
    assert_eq!(root.read_dir().unwrap().count(), 0);
    for (flags, folder) in [
        (&["install"][..], "custom codex"),
        (&["install", "--claude"], "claude"),
        (&["install", "--gemini"], "gemini/.gemini"),
    ] {
        let out = run(flags);
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let skills = root.join(folder).join("skills");
        assert_eq!(skills.read_dir().unwrap().count(), 8);
        assert!(std::fs::read(skills.join("superior-handoff/SKILL.md")).unwrap().starts_with(&preview.stdout));
    }
    let custom = root.join("custom codex/skills/superior/SKILL.md");
    std::fs::write(&custom, "my guide").unwrap();
    assert!(!run(&["install", "--codex"]).status.success());
    assert_eq!(std::fs::read_to_string(custom).unwrap(), "my guide");
    assert!(!root.join(".agents").exists());
}
