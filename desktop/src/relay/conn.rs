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

/// How often the app pings the relay. The relay also pings every 30 s.
const PING_EVERY: Duration = Duration::from_secs(20);
/// With no frame for this long, the connection is dead (for example after
/// the Mac slept or the network changed): drop it and connect again.
const SILENCE_LIMIT: Duration = Duration::from_secs(50);

/// How long the loop sleeps when there is nothing to read or send.
const IDLE: Duration = Duration::from_millis(15);

fn connect(url: &str, hello: &str) -> Result<Socket, String> {
    let parsed = url::Url::parse(url).map_err(|e| e.to_string())?;
    let host = parsed.host_str().ok_or("no host")?.to_string();
    let port = parsed.port_or_known_default().ok_or("no port")?;
    let tcp = TcpStream::connect((host.as_str(), port)).map_err(|e| format!("Cannot reach the relay: {e}"))?;
    tcp.set_nodelay(true).ok();
    let (mut ws, _) = tungstenite::client_tls_with_config(url, tcp, None, None).map_err(|e| format!("Relay handshake failed: {e}"))?;
    ws.send(Message::text(hello)).map_err(|e| e.to_string())?;
    // A read must never block, or queued frames wait for the next frame
    // from the relay. Set this on the socket that the TLS stream reads: a
    // read timeout on a `try_clone` copy does not reach it on Windows.
    let socket = match ws.get_ref() {
        tungstenite::stream::MaybeTlsStream::Plain(tcp) => tcp,
        tungstenite::stream::MaybeTlsStream::Rustls(tls) => tls.get_ref(),
        _ => return Err("Unsupported relay stream.".into()),
    };
    socket.set_nonblocking(true).map_err(|e| e.to_string())?;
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
        let mut last_seen = Instant::now();
        let mut last_ping = Instant::now();
        let reason = loop {
            let mut idle = false;
            match ws.read() {
                Ok(Message::Text(text)) => {
                    last_seen = Instant::now();
                    let _ = events.unbounded_send(Event::Frame(text.to_string()));
                }
                Ok(Message::Close(_)) => break "The relay closed the connection.".to_string(),
                Ok(_) => last_seen = Instant::now(),
                Err(e) if would_block(&e) => idle = true,
                Err(e) => break format!("Relay connection lost: {e}"),
            }
            if last_seen.elapsed() > SILENCE_LIMIT {
                break "The relay stopped answering.".to_string();
            }
            if last_ping.elapsed() > PING_EVERY {
                last_ping = Instant::now();
                if let Err(e) = ws.write(Message::Ping(Vec::new().into())) {
                    if !would_block(&e) {
                        break format!("Relay connection lost: {e}");
                    }
                }
            }
            let mut stop = false;
            loop {
                match commands.try_recv() {
                    Ok(Command::Frame(frame)) => {
                        idle = false;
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
            if idle {
                std::thread::sleep(IDLE);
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A frame queued while the relay sends nothing must still go out at
    /// once: the relay answers an invite only after it gets it.
    #[test]
    fn queued_frames_go_out_while_the_relay_is_quiet() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let relay = std::thread::spawn(move || {
            let (tcp, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(tcp).unwrap();
            let hello = ws.read().unwrap().into_text().unwrap().to_string();
            let invite = ws.read().unwrap().into_text().unwrap().to_string();
            (hello, invite)
        });
        let (commands, command_rx) = std::sync::mpsc::channel();
        let (events, mut event_rx) = futures::channel::mpsc::unbounded();
        let client = std::thread::spawn(move || run(url, "hello".into(), command_rx, events));
        assert!(matches!(futures::executor::block_on(futures::StreamExt::next(&mut event_rx)), Some(Event::Open)));
        let sent = Instant::now();
        commands.send(Command::Frame("invite".into())).unwrap();
        let (hello, invite) = relay.join().unwrap();
        assert_eq!((hello.as_str(), invite.as_str()), ("hello", "invite"));
        assert!(sent.elapsed() < Duration::from_secs(2), "the frame waited {:?}", sent.elapsed());
        commands.send(Command::Stop).unwrap();
        client.join().unwrap();
    }
}
