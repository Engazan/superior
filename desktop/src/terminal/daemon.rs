//! A local helper owns the PTY. The window is a detachable client.
mod wire;

use super::{colors, Listener, Spawned, TerminalEvent};
use crate::agents::ProcessSpec;
use crate::theme;
use alacritty_terminal::event::{Event, EventListener, OnResize, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{test::TermSize, Config};
use alacritty_terminal::tty::{self, EventedPty, EventedReadWrite};
use alacritty_terminal::vte::ansi::Processor;
use alacritty_terminal::Term;
use anyhow::{anyhow, Context as _};
use futures::channel::mpsc::unbounded;
use polling::{Event as PollEvent, PollMode, Poller};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;
#[cfg(windows)]
use std::time::Instant;
use uuid::Uuid;
use wire::Frame;

const INITIAL_SIZE: WindowSize = WindowSize {
    num_lines: 30,
    num_cols: 100,
    cell_width: 8,
    cell_height: 16,
};
const REPLAY_LIMIT: usize = 8 * 1024 * 1024;
pub const ARG: &str = "--terminal-daemon";

#[derive(Clone, Serialize, Deserialize)]
pub struct Endpoint {
    port: u16,
    token: [u8; 32],
    // Older daemons disconnect when they receive an unknown frame.
    #[serde(default)]
    supports_appearance: bool,
    /// Separate from the token used to attach to the terminal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) project_key: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Start {
    spec: ProcessSpec,
    cwd: PathBuf,
    token: [u8; 32],
    #[serde(default = "theme::is_dark")]
    dark: bool,
}

pub fn start(spec: ProcessSpec, cwd: PathBuf, scrollback: usize) -> anyhow::Result<Spawned> {
    let title = spec.title.clone();
    let project_key = spec.env.get(crate::control::ENV_PROJECT_KEY).cloned();
    let mut token = [0; 32];
    token[..16].copy_from_slice(Uuid::new_v4().as_bytes());
    token[16..].copy_from_slice(Uuid::new_v4().as_bytes());
    let request = serde_json::to_vec(&Start {
        spec,
        cwd,
        token,
        dark: theme::is_dark(),
    })?;
    let mut command = Command::new(std::env::current_exe()?);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    let mut child = command
        .arg(ARG)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let attached = (|| {
        child
            .stdin
            .take()
            .context("missing daemon input")?
            .write_all(&request)?;
        let stdout = child.stdout.take().context("missing daemon output")?;
        let (send, receive) = mpsc::sync_channel(1);
        thread::Builder::new().spawn(move || {
            let mut line = String::new();
            let response = BufReader::new(stdout).read_line(&mut line).map(|_| line);
            let _ = send.send(response);
        })?;
        let ready = receive.recv_timeout(wire::TIMEOUT)??;
        let port =
            serde_json::from_str::<Result<u16, String>>(&ready)?.map_err(|error| anyhow!(error))?;
        attach(
            Endpoint {
                port,
                token,
                project_key,
                supports_appearance: true,
            },
            title,
            scrollback,
        )
    })();
    if attached.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    } else {
        thread::spawn(move || {
            let _ = child.wait();
        });
    }
    attached
}

enum CommandToDaemon {
    Input(Cow<'static, [u8]>),
    Resize(WindowSize),
    Appearance(bool),
    Stop(mpsc::SyncSender<()>),
}

pub(super) struct Connection {
    pub(super) endpoint: Endpoint,
    socket: TcpStream,
    commands: mpsc::Sender<CommandToDaemon>,
}

impl Connection {
    pub(super) fn input(&self, bytes: Cow<'static, [u8]>) {
        let _ = self.commands.send(CommandToDaemon::Input(bytes));
    }

    pub(super) fn resize(&self, size: WindowSize) {
        let _ = self.commands.send(CommandToDaemon::Resize(size));
    }

    pub(super) fn set_dark(&self, dark: bool) {
        if self.endpoint.supports_appearance {
            let _ = self.commands.send(CommandToDaemon::Appearance(dark));
        }
    }

    pub(super) fn stop(&self) {
        let (send, receive) = mpsc::sync_channel(1);
        if self.commands.send(CommandToDaemon::Stop(send)).is_ok() {
            let _ = receive.recv_timeout(Duration::from_millis(250));
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}

/// Attach several saved terminals at once: (key, endpoint, title) → key
/// and terminal, for those that still run. One by one, each ended daemon
/// would cost a connect timeout, and start-up waits for all of them.
pub fn attach_all(saved: Vec<(String, Endpoint, String)>, scrollback: usize) -> std::collections::HashMap<String, Spawned> {
    thread::scope(|scope| {
        let tasks: Vec<_> = saved
            .into_iter()
            .map(|(key, endpoint, title)| scope.spawn(move || (key, attach(endpoint, title, scrollback).ok())))
            .collect();
        tasks.into_iter().filter_map(|task| task.join().ok()).filter_map(|(key, spawned)| Some((key, spawned?))).collect()
    })
}

pub fn attach(endpoint: Endpoint, title: String, scrollback: usize) -> anyhow::Result<Spawned> {
    let socket = wire::connect(endpoint.port, &endpoint.token)?;
    let mut input = socket.try_clone()?;
    let mut output = socket.try_clone()?;
    if endpoint.supports_appearance {
        Frame::Appearance(theme::is_dark()).write_to(&mut input)?;
    }
    let (commands, requests) = mpsc::channel();
    thread::spawn(move || {
        for command in requests {
            let result = match command {
                CommandToDaemon::Input(bytes) => Frame::write_input(&mut input, &bytes),
                CommandToDaemon::Resize(size) => Frame::Resize(size).write_to(&mut input),
                CommandToDaemon::Appearance(dark) => Frame::Appearance(dark).write_to(&mut input),
                CommandToDaemon::Stop(done) => {
                    let _ = Frame::Stop.write_to(&mut input);
                    let _ = done.send(());
                    break;
                }
            };
            if result.is_err() {
                let _ = input.shutdown(Shutdown::Both);
                break;
            }
        }
    });
    let (tx, events) = unbounded();
    let listener = Listener::new(tx.clone());
    let term = client_grid(scrollback, listener.clone());
    let grid = term.clone();
    thread::spawn(move || {
        let mut parser: Processor = Processor::new();
        let mut exit_code = -1;
        while let Ok(frame) = Frame::read_from(&mut output) {
            match frame {
                Frame::Output(data) => {
                    let mut grid = grid.lock();
                    parser.advance(&mut *grid, &data);
                    // The client receives ordered output, with no PTY sync timer of its own.
                    if parser.sync_bytes_count() > 0 {
                        parser.stop_sync(&mut *grid);
                    }
                }
                Frame::Resize(size) => grid.lock().resize(term_size(size)),
                Frame::Ready => {
                    listener.finish_replay();
                    let _ = tx.unbounded_send(TerminalEvent::ReplayFinished);
                }
                Frame::Exit(code) => {
                    exit_code = code;
                    break;
                }
                _ => break,
            }
            listener.send_event(Event::Wakeup);
        }
        let _ = tx.unbounded_send(TerminalEvent::Exited(exit_code));
        let _ = output.shutdown(Shutdown::Both);
    });
    Ok(Spawned {
        term,
        connection: Some(Connection {
            endpoint,
            socket,
            commands,
        }),
        events,
        title,
    })
}

pub(super) fn client_grid(scrollback: usize, listener: Listener) -> Arc<FairMutex<Term<Listener>>> {
    let config = Config { scrolling_history: scrollback, ..Config::default() };
    Arc::new(FairMutex::new(Term::new(config, &term_size(INITIAL_SIZE), listener)))
}

fn term_size(size: WindowSize) -> TermSize {
    TermSize::new(size.num_cols.into(), size.num_lines.into())
}

#[derive(Clone)]
struct DaemonListener(mpsc::Sender<Event>);

impl EventListener for DaemonListener {
    fn send_event(&self, event: Event) {
        if matches!(
            event,
            Event::ChildExit(_)
                | Event::PtyWrite(_)
                | Event::ColorRequest(..)
                | Event::TextAreaSizeRequest(_)
        ) {
            let _ = self.0.send(event);
        }
    }
}

struct Replay {
    history: VecDeque<(Frame, usize)>,
    bytes: usize,
    first_size: WindowSize,
    client: Option<Client>,
    exit_code: Option<i32>,
}

struct Client {
    id: Uuid,
    socket: TcpStream,
    frames: mpsc::SyncSender<Frame>,
    finished: mpsc::Receiver<()>,
}

impl Replay {
    fn new() -> Self {
        Self {
            history: VecDeque::new(),
            bytes: 0,
            first_size: INITIAL_SIZE,
            client: None,
            exit_code: None,
        }
    }

    fn send(&mut self, frame: Frame) {
        if let Some(client) = &self.client {
            if client.frames.try_send(frame.clone()).is_err() {
                let _ = client.socket.shutdown(Shutdown::Both);
                self.client = None;
            }
        }
        let bytes = match &frame {
            Frame::Output(data) => data.len() + 16,
            Frame::Exit(code) => {
                self.exit_code = Some(*code);
                return;
            }
            _ => 32,
        };
        self.history.push_back((frame, bytes));
        self.bytes += bytes;
        while self.bytes > REPLAY_LIMIT {
            if let Some((frame, bytes)) = self.history.pop_front() {
                self.bytes -= bytes;
                if let Frame::Resize(size) = frame {
                    self.first_size = size;
                }
            }
        }
    }
}

struct RecordingPty<P> {
    pty: P,
    replay: Arc<Mutex<Replay>>,
    term: Arc<FairMutex<Term<DaemonListener>>>,
    size: Arc<Mutex<WindowSize>>,
    #[cfg(windows)]
    drain_deadline: Option<Instant>,
}

impl<P: EventedPty> Read for RecordingPty<P> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = self.pty.reader().read(buffer)?;
        // ConPTY delivers output on a separate thread. An empty read just
        // after child exit can mean that the last bytes are still in flight.
        #[cfg(windows)]
        let read = {
            let mut read = read;
            if let Some(deadline) = self.drain_deadline {
                while read == 0 && !buffer.is_empty() && Instant::now() < deadline {
                    thread::sleep(Duration::from_millis(5));
                    read = self.pty.reader().read(buffer)?;
                }
            }
            read
        };
        if read > 0 {
            self.replay
                .lock()
                .unwrap()
                .send(Frame::Output(buffer[..read].into()));
        }
        Ok(read)
    }
}

impl<P: EventedPty> EventedReadWrite for RecordingPty<P> {
    type Reader = Self;
    type Writer = P::Writer;

    unsafe fn register(
        &mut self,
        poller: &Arc<Poller>,
        event: PollEvent,
        mode: PollMode,
    ) -> io::Result<()> {
        self.pty.register(poller, event, mode)
    }

    fn reregister(
        &mut self,
        poller: &Arc<Poller>,
        event: PollEvent,
        mode: PollMode,
    ) -> io::Result<()> {
        self.pty.reregister(poller, event, mode)
    }

    fn deregister(&mut self, poller: &Arc<Poller>) -> io::Result<()> {
        self.pty.deregister(poller)
    }

    fn reader(&mut self) -> &mut Self::Reader {
        self
    }
    fn writer(&mut self) -> &mut Self::Writer {
        self.pty.writer()
    }
}

impl<P: EventedPty> EventedPty for RecordingPty<P> {
    fn next_child_event(&mut self) -> Option<tty::ChildEvent> {
        let event = self.pty.next_child_event();
        #[cfg(windows)]
        if event.is_some() {
            self.drain_deadline = Some(Instant::now() + Duration::from_millis(250));
        }
        event
    }
}

impl<P: OnResize> OnResize for RecordingPty<P> {
    fn on_resize(&mut self, size: WindowSize) {
        let mut current = self.size.lock().unwrap();
        if (
            current.num_cols,
            current.num_lines,
            current.cell_width,
            current.cell_height,
        ) == (
            size.num_cols,
            size.num_lines,
            size.cell_width,
            size.cell_height,
        ) {
            return;
        }
        *current = size;
        drop(current);
        self.term.lock().resize(term_size(size));
        self.replay.lock().unwrap().send(Frame::Resize(size));
        self.pty.on_resize(size);
    }
}

fn serve_client(
    mut socket: TcpStream,
    replay: Arc<Mutex<Replay>>,
    pty: EventLoopSender,
    attached: mpsc::SyncSender<()>,
) -> io::Result<()> {
    let mut output = socket.try_clone()?;
    let (send, receive) = mpsc::sync_channel(256);
    let (done, finished) = mpsc::channel();
    let id = Uuid::new_v4();
    let (initial_size, initial, exit_code) = {
        let mut replay = replay.lock().unwrap();
        let client = Client {
            id,
            socket: socket.try_clone()?,
            frames: send,
            finished,
        };
        if let Some(old) = replay.client.replace(client) {
            let _ = old.socket.shutdown(Shutdown::Both);
        }
        (
            replay.first_size,
            replay
                .history
                .iter()
                .map(|(frame, _)| frame.clone())
                .collect::<Vec<_>>(),
            replay.exit_code,
        )
    };
    thread::spawn(move || {
        let result = (|| -> io::Result<()> {
            Frame::Resize(initial_size).write_to(&mut output)?;
            for frame in initial {
                frame.write_to(&mut output)?;
            }
            Frame::Ready.write_to(&mut output)?;
            if let Some(code) = exit_code {
                return Frame::Exit(code).write_to(&mut output);
            }
            for frame in receive {
                frame.write_to(&mut output)?;
                if matches!(frame, Frame::Exit(_)) {
                    break;
                }
            }
            Ok(())
        })();
        if result.is_err() || output.shutdown(Shutdown::Write).is_err() {
            let _ = output.shutdown(Shutdown::Both);
        }
        let _ = done.send(());
    });
    let _ = attached.try_send(());
    while let Ok(frame) = Frame::read_from(&mut socket) {
        let message = match frame {
            Frame::Input(input) => Msg::Input(input.to_vec().into()),
            Frame::Resize(size) => Msg::Resize(size),
            Frame::Appearance(dark) => {
                let replay = replay.lock().unwrap();
                if replay.client.as_ref().is_some_and(|client| client.id == id) {
                    theme::set_dark(dark);
                }
                continue;
            }
            Frame::Stop => Msg::Shutdown,
            _ => break,
        };
        let stop = matches!(message, Msg::Shutdown);
        if pty.send(message).is_err() {
            break;
        }
        if stop {
            // A shell may ignore hangup. Exiting the helper still closes its PTY.
            thread::spawn(|| {
                thread::sleep(wire::TIMEOUT);
                std::process::exit(0);
            });
            return Ok(());
        }
    }
    let mut replay = replay.lock().unwrap();
    if replay.client.as_ref().is_some_and(|client| client.id == id) {
        replay.client = None;
    }
    Ok(())
}

pub fn run() -> anyhow::Result<()> {
    let start: Start = serde_json::from_reader(io::stdin().lock())?;
    // The PTY can query its colors before a window attaches.
    theme::set_dark(start.dark);
    let replay = Arc::new(Mutex::new(Replay::new()));
    let size = Arc::new(Mutex::new(INITIAL_SIZE));
    let (sender, events) = mpsc::channel();
    let stop_responder = sender.clone();
    let listener = DaemonListener(sender);
    let term = Arc::new(FairMutex::new(Term::new(
        Config {
            scrolling_history: 0,
            ..Config::default()
        },
        &term_size(INITIAL_SIZE),
        listener.clone(),
    )));
    let options = tty::Options {
        shell: Some(tty::Shell::new(start.spec.program, start.spec.args)),
        working_directory: Some(start.cwd),
        drain_on_exit: true,
        env: start.spec.env,
        #[cfg(windows)]
        escape_args: !start.spec.windows_verbatim_args,
    };
    let listener_socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let pty = match tty::new(&options, INITIAL_SIZE, 1) {
        Ok(pty) => pty,
        Err(error) => {
            println!(
                "{}",
                serde_json::to_string(&Err::<u16, _>(error.to_string()))?
            );
            return Ok(());
        }
    };
    let pty = RecordingPty {
        pty,
        replay: replay.clone(),
        term: term.clone(),
        size: size.clone(),
        #[cfg(windows)]
        drain_deadline: None,
    };
    let event_loop = EventLoop::new(term.clone(), listener, pty, true, false)?;
    let pty_sender = event_loop.channel();
    let io_thread = event_loop.spawn();
    let replies = pty_sender.clone();
    let responder = thread::spawn(move || {
        let mut exit = 0;
        for event in events {
            let text = match event {
                Event::ChildExit(status) => {
                    exit = status.code().unwrap_or(-1);
                    continue;
                }
                Event::Exit => break,
                Event::PtyWrite(text) => text,
                Event::ColorRequest(index, format) => {
                    format(colors::resolve_index(index, term.lock().colors()))
                }
                Event::TextAreaSizeRequest(format) => format(*size.lock().unwrap()),
                _ => continue,
            };
            let _ = replies.send(Msg::Input(text.into_bytes().into()));
        }
        exit
    });
    let port = listener_socket.local_addr()?.port();
    let server_replay = replay.clone();
    let (attached, wait_for_attachment) = mpsc::sync_channel(1);
    thread::spawn(move || {
        for mut socket in listener_socket.incoming().flatten() {
            if wire::authenticate(&mut socket, &start.token).is_err() {
                continue;
            }
            let replay = server_replay.clone();
            let pty = pty_sender.clone();
            let attached = attached.clone();
            thread::spawn(move || {
                let _ = serve_client(socket, replay, pty, attached);
            });
        }
    });
    println!("{}", serde_json::to_string(&Ok::<_, String>(port))?);
    io::stdout().flush()?;
    // Dropping the returned loop releases the PTY after its final output.
    drop(io_thread.join());
    let _ = stop_responder.send(Event::Exit);
    let exit = responder.join().unwrap_or(-1);
    replay.lock().unwrap().send(Frame::Exit(exit));
    // A short preset can finish before the window connects. Keep its final
    // output and exit status available for the first attachment.
    let _ = wait_for_attachment.recv_timeout(wire::TIMEOUT);
    let client = replay.lock().unwrap().client.take();
    if let Some(client) = client {
        let _ = client.finished.recv_timeout(wire::TIMEOUT);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ended_daemons_are_skipped_together() {
        // Ports that nothing listens on, like daemons that ended with a restart.
        let saved: Vec<_> = (0..6)
            .map(|i| {
                let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
                (i.to_string(), Endpoint { port, token: [0; 32], supports_appearance: true, project_key: None }, String::new())
            })
            .collect();
        let started = std::time::Instant::now();
        assert!(attach_all(saved, 100).is_empty());
        // One by one this took up to 6 × 2 s on Windows.
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
    }
}
