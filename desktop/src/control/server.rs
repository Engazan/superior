//! The listener in the app. Each connection sends one request; the app
//! answers it on the UI thread.

use super::{same_token, Endpoint, Failure, Request, Response, MAX_LINE};
use futures::channel::mpsc::UnboundedSender;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

/// A request for the UI thread, with the channel for its answer.
pub struct Call {
    pub method: String,
    pub params: serde_json::Value,
    pub reply: mpsc::SyncSender<Response>,
}

/// Start the listener and write the endpoint file.
pub fn start(calls: UnboundedSender<Call>) -> io::Result<()> {
    write_endpoint(&listen(calls)?)
}

/// Listen on a free local port with a new token.
pub(super) fn listen(calls: UnboundedSender<Call>) -> io::Result<Endpoint> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let token = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    let endpoint = Endpoint { port: listener.local_addr()?.port(), token: token.clone() };
    thread::Builder::new().name("agent-control".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            let calls = calls.clone();
            let token = token.clone();
            let _ = thread::Builder::new().name("agent-control-call".into()).spawn(move || serve(stream, &token, &calls));
        }
    })?;
    Ok(endpoint)
}

fn write_endpoint(endpoint: &Endpoint) -> io::Result<()> {
    let path = super::endpoint_path();
    let dir = path.parent().expect("endpoint file has a folder");
    std::fs::create_dir_all(dir)?;
    let temp = dir.join(format!("control-{}.tmp", uuid::Uuid::new_v4()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // The token lets a process type into every terminal.
        options.mode(0o600);
    }
    let result = options
        .open(&temp)
        .and_then(|mut file| file.write_all(&serde_json::to_vec(endpoint)?))
        .and_then(|_| std::fs::rename(&temp, &path));
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

fn serve(stream: TcpStream, token: &str, calls: &UnboundedSender<Call>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let Ok(mut output) = stream.try_clone() else { return };
    let mut line = String::new();
    let read = BufReader::new(stream).take(MAX_LINE as u64).read_line(&mut line);
    let response = match read.map_err(|e| e.to_string()).and_then(|_| serde_json::from_str::<Request>(&line).map_err(|e| e.to_string())) {
        Err(error) => Response::Error(Failure::new("bad_request", error)),
        Ok(request) if !same_token(&request.token, token) => Response::Error(Failure::new("unauthorized", "The token is not valid.")),
        Ok(request) => {
            let (reply, answer) = mpsc::sync_channel(1);
            let call = Call { method: request.method, params: request.params, reply };
            if calls.unbounded_send(call).is_err() {
                Response::Error(Failure::new("unavailable", "Superior is closing."))
            } else {
                answer
                    .recv_timeout(Duration::from_secs(10))
                    .unwrap_or_else(|_| Response::Error(Failure::new("timeout", "Superior did not answer.")))
            }
        }
    };
    if let Ok(mut bytes) = serde_json::to_vec(&response) {
        bytes.push(b'\n');
        let _ = output.write_all(&bytes);
    }
}
