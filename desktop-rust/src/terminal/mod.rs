//! One terminal tab: a PTY process driven by `alacritty_terminal`, rendered with GPUI.

mod colors;
mod element;
mod keys;
mod snapshot;

use crate::agents::ProcessSpec;
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::Scroll;
use alacritty_terminal::index::{Column, Line, Point as GridPoint, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::test::TermSize;
use alacritty_terminal::term::{Config, TermMode};
use alacritty_terminal::{tty, Term};
use futures::channel::mpsc::{unbounded, UnboundedReceiver, UnboundedSender};
use futures::StreamExt;
use gpui::{
    px, App, ClipboardItem, Context, FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, Pixels, Point, ScrollDelta, ScrollWheelEvent, SharedString, Task, Window,
};
use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub use element::{Clear, Copy, Paste, TerminalStyle};

/// Output this recent counts as "working" when the title says nothing.
const IDLE_AFTER: Duration = Duration::from_millis(600);
/// Output this soon after a keystroke is the echo, not work.
const ECHO_WINDOW: Duration = Duration::from_millis(150);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    Working,
    Idle,
    Exited,
}

/// Agent CLIs animate a spinner at the start of their title while a turn runs
/// (Claude ◐◑◒◓ or braille, Codex braille); Claude marks an idle prompt with ✳.
/// Port of `desktop/src/renderer/src/agentTitle.ts`.
pub fn activity_from_title(title: &str) -> Option<Activity> {
    let first = title.trim_start().chars().next()? as u32;
    if (0x2800..=0x28ff).contains(&first) || (0x25d0..=0x25d3).contains(&first) {
        Some(Activity::Working)
    } else if first == 0x2733 {
        Some(Activity::Idle)
    } else {
        None
    }
}

#[derive(Clone)]
pub struct Listener(UnboundedSender<Event>);

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        let _ = self.0.unbounded_send(event);
    }
}

/// Grid geometry measured during prepaint; used for resize and mouse hit tests.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub origin: Point<Pixels>,
    pub cell_width: Pixels,
    pub line_height: Pixels,
    pub cols: usize,
    pub rows: usize,
}

pub struct Terminal {
    pub title: SharedString,
    pub exited: Option<i32>,
    pub style: TerminalStyle,
    term: Arc<FairMutex<Term<Listener>>>,
    sender: EventLoopSender,
    layout: Rc<RefCell<Layout>>,
    focus: FocusHandle,
    selecting: bool,
    title_activity: Option<Activity>,
    last_output: Option<Instant>,
    last_input: Option<Instant>,
    /// Bumped on every screen change (output, resize, title).
    pub generation: u64,
    _events: Task<()>,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// A started PTY process, before it is bound to a GPUI entity.
pub struct Spawned {
    term: Arc<FairMutex<Term<Listener>>>,
    sender: EventLoopSender,
    events: UnboundedReceiver<Event>,
    title: String,
    cols: usize,
    rows: usize,
}

/// Start the process. Fails when the shell cannot be spawned.
pub fn spawn(spec: ProcessSpec, cwd: std::path::PathBuf) -> anyhow::Result<Spawned> {
    let (cols, rows) = (100usize, 30usize);
    let window_size = WindowSize { num_lines: rows as u16, num_cols: cols as u16, cell_width: 8, cell_height: 16 };
    let (tx, events) = unbounded();
    let listener = Listener(tx);
    let term = Arc::new(FairMutex::new(Term::new(Config::default(), &TermSize::new(cols, rows), listener.clone())));
    let options = tty::Options {
        shell: Some(tty::Shell::new(spec.program, spec.args)),
        working_directory: Some(cwd),
        drain_on_exit: true,
        env: spec.env,
        #[cfg(windows)]
        escape_args: true,
    };
    let pty = tty::new(&options, window_size, NEXT_ID.fetch_add(1, Ordering::Relaxed))?;
    let event_loop = EventLoop::new(term.clone(), listener, pty, true, false)?;
    let sender = event_loop.channel();
    event_loop.spawn();
    Ok(Spawned { term, sender, events, title: spec.title, cols, rows })
}

impl Terminal {
    pub fn new(spawned: Spawned, style: TerminalStyle, cx: &mut Context<Self>) -> Self {
        let Spawned { term, sender, events: mut rx, title, cols, rows } = spawned;
        let style_for_options = style.clone();
        let events = cx.spawn(async move |this, cx| {
            while let Some(first) = rx.next().await {
                // Coalesce bursts of output into one repaint.
                let mut batch = vec![first];
                while let Ok(more) = rx.try_recv() {
                    batch.push(more);
                }
                let alive = this.update(cx, |this, cx| {
                    for event in batch {
                        this.handle_event(event, cx);
                    }
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        });

        let mut this = Self {
            title: title.into(),
            exited: None,
            style,
            term,
            sender,
            layout: Rc::new(RefCell::new(Layout {
                origin: Point::default(),
                cell_width: px(8.0),
                line_height: px(16.0),
                cols,
                rows,
            })),
            focus: cx.focus_handle(),
            selecting: false,
            title_activity: None,
            last_output: None,
            last_input: None,
            generation: 0,
            _events: events,
        };
        this.set_style(style_for_options);
        this
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// Working while the agent's title spinner runs, or while output keeps arriving.
    pub fn activity(&self) -> Activity {
        if self.exited.is_some() {
            return Activity::Exited;
        }
        if let Some(from_title) = self.title_activity {
            return from_title;
        }
        match self.last_output {
            Some(t) if t.elapsed() < IDLE_AFTER => Activity::Working,
            _ => Activity::Idle,
        }
    }

    fn write(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        let bytes = bytes.into();
        if !bytes.is_empty() {
            let _ = self.sender.send(Msg::Input(bytes));
        }
    }

    fn window_size(&self) -> WindowSize {
        let l = *self.layout.borrow();
        WindowSize {
            num_lines: l.rows as u16,
            num_cols: l.cols as u16,
            cell_width: f32::from(l.cell_width) as u16,
            cell_height: f32::from(l.line_height) as u16,
        }
    }

    fn handle_event(&mut self, event: Event, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        match event {
            Event::Title(title) => {
                self.title_activity = activity_from_title(&title);
                self.title = title.into();
            }
            Event::Wakeup => {
                let now = Instant::now();
                if self.last_input.is_none_or(|t| now.duration_since(t) > ECHO_WINDOW) {
                    self.last_output = Some(now);
                }
            }
            Event::PtyWrite(text) => self.write(text.into_bytes()),
            Event::ClipboardStore(_, text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
            Event::ClipboardLoad(_, format) => {
                let text = cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default();
                self.write(format(&text).into_bytes());
            }
            Event::TextAreaSizeRequest(format) => self.write(format(self.window_size()).into_bytes()),
            Event::ColorRequest(index, format) => {
                let rgb = colors::resolve_index(index, self.term.lock().colors());
                self.write(format(rgb).into_bytes());
            }
            Event::ChildExit(status) => self.exited = Some(status.code().unwrap_or(-1)),
            Event::Exit => self.exited = self.exited.or(Some(0)),
            _ => {}
        }
    }

    /// Called from prepaint when the measured grid size changes.
    fn resize(&mut self, layout: Layout) {
        let changed = {
            let current = self.layout.borrow();
            current.cols != layout.cols || current.rows != layout.rows
        };
        *self.layout.borrow_mut() = layout;
        if changed {
            self.term.lock().resize(TermSize::new(layout.cols, layout.rows));
            let _ = self.sender.send(Msg::Resize(self.window_size()));
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let mode = *self.term.lock().mode();
        if let Some(bytes) = keys::to_esc(&event.keystroke, mode, self.style.option_as_meta) {
            {
                let mut term = self.term.lock();
                term.scroll_display(Scroll::Bottom);
                term.selection = None;
            }
            self.last_input = Some(Instant::now());
            self.write(bytes);
            cx.stop_propagation();
            cx.notify();
        }
    }

    /// Cmd+V: text as is; an image is saved to a file and its path pasted.
    pub fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else { return };
        match item.text().filter(|t| !t.is_empty()) {
            Some(text) => self.paste_text(&text),
            None => {
                if let Some(path) = crate::attachments::save_clipboard_image(&item) {
                    self.paste_text(&crate::attachments::quote_paths(&[path]));
                }
            }
        }
    }

    /// Dropped files: their paths, quoted for the shell.
    pub fn paste_paths(&mut self, paths: &[std::path::PathBuf]) {
        self.paste_text(&crate::attachments::quote_paths(paths));
    }

    /// Send text as a paste (bracketed when the program asked for it).
    pub fn paste_text(&mut self, text: &str) {
        let bracketed = self.term.lock().mode().contains(TermMode::BRACKETED_PASTE);
        let text = if bracketed {
            format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', ""))
        } else {
            text.replace("\r\n", "\r").replace('\n', "\r")
        };
        self.write(text.into_bytes());
    }

    /// Type `text` as one prompt and press Enter (used by the chat view).
    /// Each file goes first as its own paste, so agents attach images.
    pub fn submit(&mut self, files: &[std::path::PathBuf], text: &str, cx: &mut Context<Self>) {
        for file in files {
            self.paste_text(&crate::attachments::quote_paths(std::slice::from_ref(file)));
        }
        let text = text.replace('\x1b', "").replace("\r\n", "\n");
        let bracketed = self.term.lock().mode().contains(TermMode::BRACKETED_PASTE);
        // Bracketed, so agents see attached image paths as pasted files.
        let body = if bracketed {
            format!("\x1b[200~{text}\x1b[201~")
        } else {
            text.replace('\n', " ")
        };
        self.last_input = Some(Instant::now());
        self.write(body.into_bytes());
        // A separate Enter, so the agent does not take it as part of the paste.
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(120)).await;
            let _ = this.update(cx, |this, _| this.write(&b"\r"[..]));
        })
        .detach();
    }

    /// Text typed on a paired phone.
    pub fn input(&mut self, text: &str) {
        self.last_input = Some(Instant::now());
        self.write(text.as_bytes().to_vec());
    }

    /// Grid size: (columns, rows).
    pub fn size(&self) -> (usize, usize) {
        let l = self.layout.borrow();
        (l.cols, l.rows)
    }

    /// The visible screen as ANSI text, for a phone to redraw.
    pub fn snapshot(&self) -> String {
        snapshot::render(&self.term.lock())
    }

    /// Esc: stops the agent's current turn.
    pub fn interrupt(&mut self) {
        self.write(&b"\x1b"[..]);
    }

    /// Apply a new style; history size and default cursor go to the grid.
    pub fn set_style(&mut self, style: TerminalStyle) {
        let config = Config {
            scrolling_history: style.scrollback,
            default_cursor_style: alacritty_terminal::vte::ansi::CursorStyle { shape: style.cursor, blinking: false },
            ..Config::default()
        };
        self.term.lock().set_options(config);
        self.style = style;
    }

    pub fn copy(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.term.lock().selection_to_string().filter(|t| !t.is_empty()) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        // Ctrl-L lets the shell redraw its prompt on a clean screen.
        self.write(&b"\x0c"[..]);
        cx.notify();
    }

    fn on_scroll(&mut self, event: &ScrollWheelEvent, _: &mut Window, cx: &mut Context<Self>) {
        let line_height = self.layout.borrow().line_height;
        let lines = match event.delta {
            ScrollDelta::Lines(p) => p.y.round() as i32,
            ScrollDelta::Pixels(p) => (f32::from(p.y) / f32::from(line_height)).round() as i32,
        };
        if lines == 0 {
            return;
        }
        let mut term = self.term.lock();
        if term.mode().contains(TermMode::ALT_SCREEN) {
            // Full-screen apps (vim, less, agent TUIs) get arrow keys instead.
            let key: &[u8] = if lines > 0 { b"\x1bOA" } else { b"\x1bOB" };
            let bytes: Vec<u8> = key.repeat(lines.unsigned_abs() as usize);
            drop(term);
            self.write(bytes);
        } else {
            term.scroll_display(Scroll::Delta(lines));
        }
        cx.notify();
    }

    fn grid_point(&self, position: Point<Pixels>) -> (GridPoint, Side) {
        let l = *self.layout.borrow();
        let x = f32::from(position.x - l.origin.x).max(0.0);
        let y = f32::from(position.y - l.origin.y).max(0.0);
        let cw = f32::from(l.cell_width).max(1.0);
        let col = ((x / cw) as usize).min(l.cols.saturating_sub(1));
        let row = ((y / f32::from(l.line_height).max(1.0)) as usize).min(l.rows.saturating_sub(1));
        let side = if x % cw > cw / 2.0 { Side::Right } else { Side::Left };
        let offset = self.term.lock().grid().display_offset() as i32;
        (GridPoint::new(Line(row as i32 - offset), Column(col)), side)
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus);
        let (point, side) = self.grid_point(event.position);
        let kind = match event.click_count {
            2 => SelectionType::Semantic,
            3 => SelectionType::Lines,
            _ => SelectionType::Simple,
        };
        self.term.lock().selection = Some(Selection::new(kind, point, side));
        self.selecting = true;
        cx.notify();
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selecting || event.pressed_button != Some(MouseButton::Left) {
            self.selecting = false;
            return;
        }
        let (point, side) = self.grid_point(event.position);
        if let Some(selection) = self.term.lock().selection.as_mut() {
            selection.update(point, side);
        }
        cx.notify();
    }

    fn on_mouse_up(&mut self, cx: &mut Context<Self>) {
        self.selecting = false;
        let mut term = self.term.lock();
        if term.selection.as_ref().is_some_and(|s| s.is_empty()) {
            term.selection = None;
        }
        let copied = self.style.copy_on_select.then(|| term.selection_to_string()).flatten().filter(|t| !t.is_empty());
        drop(term);
        if let Some(text) = copied {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_spinners() {
        assert_eq!(activity_from_title("◐ Claude Code"), Some(Activity::Working));
        assert_eq!(activity_from_title("⠋ codex"), Some(Activity::Working));
        assert_eq!(activity_from_title("✳ Claude Code"), Some(Activity::Idle));
        assert_eq!(activity_from_title("zsh"), None);
        assert_eq!(activity_from_title(""), None);
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        // Ends the PTY loop; dropping the PTY hangs up the child process.
        let _ = self.sender.send(Msg::Shutdown);
    }
}

pub fn focus(terminal: &gpui::Entity<Terminal>, window: &mut Window, cx: &mut App) {
    window.focus(terminal.read(cx).focus_handle());
}
