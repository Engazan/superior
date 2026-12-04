#![cfg(unix)]

#[path = "../src/terminal/daemon/wire.rs"]
#[allow(dead_code)]
mod wire;

use serde_json::json;
use std::io::{BufRead, BufReader};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use wire::Frame;

struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn output_until(socket: &mut TcpStream, find: impl Fn(&str) -> bool) -> String {
    let mut output = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        match Frame::read_from(socket).expect("daemon frame") {
            Frame::Output(data) => output.extend_from_slice(&data),
            Frame::Exit(code) => panic!("terminal exited early with code {code}"),
            _ => {}
        }
        let text = String::from_utf8_lossy(&output);
        if find(&text) {
            return text.into_owned();
        }
    }
    panic!("expected terminal output did not arrive");
}

#[test]
fn reconnects_to_the_same_shell_and_stops_it_explicitly() {
    let token = [23; 32];
    let path = std::env::temp_dir();
    let mut daemon = Daemon(
        Command::new(env!("CARGO_BIN_EXE_superior"))
            .arg("--terminal-daemon")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    serde_json::to_writer(
        daemon.0.stdin.take().unwrap(),
        &json!({
            "token": token,
            "cwd": path,
            "spec": {
                "program": "/bin/sh",
                "args": ["-c", r#"
                printf 'original-pid=%s\n' "$$"
                while IFS= read -r line; do
                    printf 'answer=%s:%s\n' "$$" "$line"
                    if [ "$line" = 'detached' ]; then
                        sleep 0.2
                        printf 'output-while-detached\n'
                    fi
                done
            "#],
                "env": {},
                "title": "test shell"
            }
        }),
    )
    .unwrap();
    let mut ready = String::new();
    BufReader::new(daemon.0.stdout.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    let port = serde_json::from_str::<Result<u16, String>>(&ready)
        .unwrap()
        .unwrap();
    assert!(wire::connect(port, &[7; 32]).is_err());

    let connect = || {
        let socket = wire::connect(port, &token).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        socket
    };
    let mut first = connect();
    let initial = output_until(&mut first, |text| {
        text.contains("original-pid=") && text.contains('\n')
    });
    let pid = initial
        .split("original-pid=")
        .nth(1)
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .trim();
    Frame::write_input(&mut first, b"detached\n").unwrap();
    drop(first);

    let mut second = connect();
    let restored = output_until(&mut second, |text| text.contains("output-while-detached"));
    assert!(restored.contains(&format!("original-pid={pid}")));
    assert!(restored.contains(&format!("answer={pid}:detached")));
    let size = alacritty_terminal::event::WindowSize {
        num_lines: 40,
        num_cols: 120,
        cell_width: 8,
        cell_height: 16,
    };
    Frame::Resize(size).write_to(&mut second).unwrap();
    loop {
        if let Frame::Resize(actual) = Frame::read_from(&mut second).unwrap() {
            if actual.num_cols == 120 && actual.num_lines == 40 {
                break;
            }
        }
    }
    Frame::write_input(&mut second, b"reattached\n").unwrap();
    output_until(&mut second, |text| {
        text.contains(&format!("answer={pid}:reattached"))
    });
    Frame::Stop.write_to(&mut second).unwrap();
    loop {
        if let Frame::Exit(_) = Frame::read_from(&mut second).unwrap() {
            break;
        }
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = daemon.0.try_wait().unwrap() {
            assert!(status.success());
            break;
        }
        assert!(Instant::now() < deadline, "terminal daemon did not exit");
        std::thread::sleep(Duration::from_millis(10));
    }
}
