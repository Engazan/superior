//! The relay WebSocket on its own thread. It only moves JSON frames: the
//! app thread does the protocol and the encryption. Reconnects with backoff.

use futures::channel::mpsc::UnboundedSender;
use std::io::ErrorKind;
use std::net::TcpStream;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};

pub enum Command {
    /// A JSON frame to send (the `v: 1` field is added by the caller).
    Frame(String),
    Stop,
}

pub enum Event {
    /// Connected; the first frame (host.hello) is already sent.
    Open,
    Frame(String),
    Closed(String),
}

type Socket = WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>>;

fn connect(url: &str, hello: &str) -> Result<Socket, String> {
    let parsed = url::Url::parse(url).map_err(|e| e.to_string())?;
    let host = parsed.host_str().ok_or("no host")?.to_string();
    let port = parsed.port_or_known_default().ok_or("no port")?;
    let tcp = TcpStream::connect((host.as_str(), port)).map_err(|e| format!("Cannot reach the relay: {e}"))?;
    tcp.set_nodelay(true).ok();
    let control = tcp.try_clone().map_err(|e| e.to_string())?;
    let (mut ws, _) = tungstenite::client_tls_with_config(url, tcp, None, None).map_err(|e| format!("Relay handshake failed: {e}"))?;
    // Short reads let the loop also send queued frames.
    control.set_read_timeout(Some(Duration::from_millis(40))).ok();
    ws.send(Message::text(hello)).map_err(|e| e.to_string())?;
    Ok(ws)
}

fn would_block(e: &tungstenite::Error) -> bool {
    matches!(e, tungstenite::Error::Io(io) if matches!(io.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut))
}

/// Run until `Stop`. `hello` is sent first on every connection.
pub fn run(url: String, hello: String, commands: Receiver<Command>, events: UnboundedSender<Event>) {
    let mut delay = Duration::from_secs(1);
    loop {
        let mut ws = match connect(&url, &hello) {
            Ok(ws) => {
                delay = Duration::from_secs(1);
                let _ = events.unbounded_send(Event::Open);
                ws
            }
            Err(err) => {
                let _ = events.unbounded_send(Event::Closed(err));
                if wait(&commands, delay) {
                    return;
                }
                delay = (delay * 2).min(Duration::from_secs(30));
                continue;
            }
        };
        let reason = loop {
            match ws.read() {
                Ok(Message::Text(text)) => {
                    let _ = events.unbounded_send(Event::Frame(text.to_string()));
                }
                Ok(Message::Close(_)) => break "The relay closed the connection.".to_string(),
                Ok(_) => {}
                Err(e) if would_block(&e) => {}
                Err(e) => break format!("Relay connection lost: {e}"),
            }
            let mut stop = false;
            loop {
                match commands.try_recv() {
                    Ok(Command::Frame(frame)) => {
                        if let Err(e) = ws.write(Message::text(frame)) {
                            if !would_block(&e) {
                                break;
                            }
                        }
                    }
                    Ok(Command::Stop) | Err(TryRecvError::Disconnected) => {
                        stop = true;
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                }
            }
            if stop {
                let _ = ws.close(None);
                let _ = ws.flush();
                return;
            }
            if let Err(e) = ws.flush() {
                if !would_block(&e) {
                    break format!("Relay connection lost: {e}");
                }
            }
        };
        let _ = events.unbounded_send(Event::Closed(reason));
        if wait(&commands, delay) {
            return;
        }
        delay = (delay * 2).min(Duration::from_secs(30));
    }
}

/// Sleep for `delay` unless a Stop arrives; frames queued meanwhile are dropped.
fn wait(commands: &Receiver<Command>, delay: Duration) -> bool {
    let until = Instant::now() + delay;
    while Instant::now() < until {
        match commands.recv_timeout(Duration::from_millis(100)) {
            Ok(Command::Stop) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return true,
            _ => {}
        }
    }
    false
}
