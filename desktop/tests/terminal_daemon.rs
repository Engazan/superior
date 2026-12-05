#[path = "../src/terminal/daemon/wire.rs"]
#[allow(dead_code)]
mod wire;

use serde_json::json;
use std::io::{BufRead, BufReader};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use wire::Frame;

#[cfg(windows)]
#[test]
fn desktop_binary_uses_the_windows_gui_subsystem() {
    use std::{
        fs::File,
        io::{Read, Seek, SeekFrom},
    };

    let mut exe = File::open(env!("CARGO_BIN_EXE_superior")).unwrap();
    exe.seek(SeekFrom::Start(0x3c)).unwrap();
    let mut pe_offset = [0; 4];
    exe.read_exact(&mut pe_offset).unwrap();
    exe.seek(SeekFrom::Start(u32::from_le_bytes(pe_offset).into()))
        .unwrap();
    let mut pe_signature = [0; 4];
    exe.read_exact(&mut pe_signature).unwrap();
    assert_eq!(&pe_signature, b"PE\0\0");

    // Skip the COFF header, then read the Subsystem field in the optional header.
    exe.seek(SeekFrom::Current(20 + 68)).unwrap();
    let mut subsystem = [0; 2];
    exe.read_exact(&mut subsystem).unwrap();
    const IMAGE_SUBSYSTEM_WINDOWS_GUI: u16 = 2;
    assert_eq!(u16::from_le_bytes(subsystem), IMAGE_SUBSYSTEM_WINDOWS_GUI);
}

#[cfg(windows)]
#[test]
fn desktop_binary_contains_the_windows_application_icon() {
    use std::{ffi::OsStr, os::windows::ffi::OsStrExt, ptr};
    use windows_sys::Win32::{
        Foundation::FreeLibrary,
        System::LibraryLoader::{FindResourceW, LoadLibraryExW, LOAD_LIBRARY_AS_DATAFILE},
    };

    let exe: Vec<u16> = OsStr::new(env!("CARGO_BIN_EXE_superior"))
        .encode_wide()
        .chain(Some(0))
        .collect();
    // Load the executable as data so the test only reads its resources.
    let module = unsafe { LoadLibraryExW(exe.as_ptr(), ptr::null_mut(), LOAD_LIBRARY_AS_DATAFILE) };
    assert!(
        !module.is_null(),
        "could not read superior.exe resources: {}",
        std::io::Error::last_os_error()
    );

    const APP_ICON_ID: usize = 1;
    const RT_GROUP_ICON: usize = 14;
    // Win32 represents integer resource identifiers as pointer values.
    let has_icon = unsafe {
        let icon = FindResourceW(
            module,
            APP_ICON_ID as *const u16,
            RT_GROUP_ICON as *const u16,
        );
        FreeLibrary(module);
        !icon.is_null()
    };
    assert!(has_icon, "superior.exe is missing icon resource 1");
}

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

fn start_daemon(
    token: [u8; 32],
    cwd: &std::path::Path,
    spec: serde_json::Value,
    dark: bool,
) -> (Daemon, u16) {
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
        &json!({ "token": token, "cwd": cwd, "spec": spec, "dark": dark }),
    )
    .unwrap();
    let mut ready = String::new();
    BufReader::new(daemon.0.stdout.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    let port = serde_json::from_str::<Result<u16, String>>(&ready)
        .unwrap()
        .unwrap();
    (daemon, port)
}

fn connect(port: u16, token: &[u8; 32]) -> TcpStream {
    let socket = wire::connect(port, token).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    socket
}

#[test]
fn terminal_interrupt_byte_stops_the_foreground_process() {
    let (spec, ready) = if cfg!(windows) {
        (
            json!({
                "program": "ping.exe",
                "args": ["-t", "127.0.0.1"],
                "env": {},
                "title": "Interrupt test",
            }),
            "127.0.0.1",
        )
    } else {
        (
            json!({
                "program": "/bin/sh",
                "args": ["-c", "printf 'ready for interrupt\\n'; exec /bin/sleep 60"],
                "env": {},
                "title": "Interrupt test",
            }),
            "ready for interrupt",
        )
    };
    let token = [26; 32];
    let (_daemon, port) = start_daemon(token, &std::env::temp_dir(), spec, true);
    let mut socket = connect(port, &token);
    output_until(&mut socket, |text| text.contains(ready));
    Frame::write_input(&mut socket, b"\x03").unwrap();

    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if matches!(Frame::read_from(&mut socket).unwrap(), Frame::Exit(_)) {
            return;
        }
    }
    panic!("the foreground process did not exit after Ctrl+C");
}

#[cfg(unix)]
#[test]
fn reconnects_to_the_same_shell_and_stops_it_explicitly() {
    let token = [23; 32];
    let path = std::env::temp_dir();
    let (mut daemon, port) = start_daemon(
        token,
        &path,
        json!({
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
        }),
        true,
    );
    assert!(wire::connect(port, &[7; 32]).is_err());

    let mut first = connect(port, &token);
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

    let mut second = connect(port, &token);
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

#[cfg(unix)]
#[test]
fn terminal_color_queries_use_the_current_window_appearance() {
    let token = [25; 32];
    let (_daemon, port) = start_daemon(
        token,
        &std::env::temp_dir(),
        json!({
            "program": "/bin/sh",
            "args": ["-c", r#"
                stty -echo -icanon
                query() {
                    printf '\033]%s;?\007' "$1"
                    reply=$(dd bs=1 count=24 2>/dev/null)
                    printf 'reply=%s\n' "$reply"
                }
                query 10
                query 11
                while IFS= read -r line; do
                    case "$line" in
                        override) printf '\033]11;#abcdef\007' ;;
                        reset) printf '\033]111\007' ;;
                    esac
                    query 11
                done
            "#],
            "env": {},
            "title": "Color query test"
        }),
        false,
    );
    let mut socket = connect(port, &token);
    let light = output_until(&mut socket, |text| {
        text.contains("reply=\x1b]11;rgb:ffff/ffff/ffff\x07")
    });
    assert!(light.contains("reply=\x1b]10;rgb:1717/1b1b/2222\x07"));

    Frame::Appearance(true).write_to(&mut socket).unwrap();
    Frame::write_input(&mut socket, b"override\n").unwrap();
    output_until(&mut socket, |text| {
        text.contains("reply=\x1b]11;rgb:abab/cdcd/efef\x07")
    });
    Frame::write_input(&mut socket, b"reset\n").unwrap();
    output_until(&mut socket, |text| {
        text.contains("reply=\x1b]11;rgb:1212/1717/1f1f\x07")
    });
}

#[test]
fn a_short_preset_keeps_output_available_until_the_window_attaches() {
    let dir = std::env::temp_dir().join(format!("superior preset {}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("file with spaces.txt"), "preset output").unwrap();
    let spec = if cfg!(windows) {
        json!({
            "program": "cmd.exe",
            "args": ["/d", "/s", "/c", r#""set "SUPERIOR_TEST_VALUE=quoted value"&& set SUPERIOR_TEST_VALUE&& type "file with spaces.txt"""#],
            "windows_verbatim_args": true,
            "env": {},
            "title": "Short preset",
        })
    } else {
        json!({
            "program": "/bin/sh",
            "args": ["-l", "-c", r#"cat "file with spaces.txt""#],
            "env": {},
            "title": "Short preset",
        })
    };
    let token = [24; 32];
    let (_daemon, port) = start_daemon(token, &dir, spec, true);
    std::thread::sleep(Duration::from_millis(350));

    let mut socket = connect(port, &token);
    let mut output = Vec::new();
    let exit_code = loop {
        match Frame::read_from(&mut socket).unwrap() {
            Frame::Output(data) => output.extend_from_slice(&data),
            Frame::Exit(code) => break code,
            _ => {}
        }
    };
    std::fs::remove_dir_all(dir).unwrap();
    let output = String::from_utf8_lossy(&output);
    assert_eq!(exit_code, 0, "{output}");
    assert!(output.contains("preset output"), "{output}");
    if cfg!(windows) {
        assert!(
            output.contains("SUPERIOR_TEST_VALUE=quoted value"),
            "{output}"
        );
    }
}
