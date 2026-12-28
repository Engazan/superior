//! Exercise the real CLI against a disposable control endpoint, never the running desktop.
#![cfg(any(target_os = "linux", target_os = "macos"))]
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[test]
fn proposals_use_the_calling_pane_and_cannot_request_approval() {
    let dir = tempfile::tempdir().unwrap();
    let config = if cfg!(target_os = "macos") {
        dir.path().join("Library/Application Support")
    } else {
        dir.path().join(".config")
    };
    let store = config.join("superior-rust");
    std::fs::create_dir_all(&store).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::fs::write(store.join("control.json"), json!({"port":port,"token":"test"}).to_string()).unwrap();
    let command = || {
        let mut c = Command::new(env!("CARGO_BIN_EXE_superior"));
        c.env("HOME", dir.path())
            .env("XDG_CONFIG_HOME", &config)
            .env("SUPERIOR_WORKSPACE_ID", "tree")
            .env("SUPERIOR_PANE_ID", "pane")
            .env("SUPERIOR_PROJECT_TOKEN", "pane-key");
        c
    };
    let denied = command().args(["skills", "approve", "1"]).output().unwrap();
    assert_eq!(denied.status.code(), Some(2));
    let mut child = command().args(["memory", "propose"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let data = json!({"title":"Build","body":"Test first","category":"Solutions","caller":"other","workspace":"other"});
    writeln!(child.stdin.take().unwrap(), "{data}").unwrap();
    let start = Instant::now();
    let mut stream = loop {
        if let Ok((s, _)) = listener.accept() {
            break s;
        }
        assert!(child.try_wait().unwrap().is_none() && start.elapsed() < Duration::from_secs(8));
        std::thread::sleep(Duration::from_millis(10));
    };
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line).unwrap();
    let request: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(request["method"], "intelligence");
    assert_eq!(
        request["params"],
        json!({"caller":"pane","workspace":"tree","key":"pane-key","feature":"memory","action":"propose","data":data})
    );
    writeln!(stream, "{}", json!({"ok":{"pending":1}})).unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    assert_eq!(serde_json::from_slice::<Value>(&result.stdout).unwrap(), json!({"pending":1}));
}
