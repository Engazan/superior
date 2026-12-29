//! One terminal tab: a PTY process driven by `alacritty_terminal`, rendered with GPUI.

pub(crate) mod agent_activity;
mod agent_rules;
mod colors;
pub mod daemon;
mod element;
pub mod input_gate;
mod keys;
mod scroll;
mod selection;
mod snapshot;
mod sprites;
#[cfg(windows)]
mod windows_clipboard;

use crate::agents::Provider;
use crate::output_links::{plain_links, OutputLink};
use agent_activity::AgentActivity;
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::grid::{Dimensions, Grid, Scroll};
use alacritty_terminal::index::{Column, Line, Point as GridPoint, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::{Config, TermMode};
use alacritty_terminal::Term;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender};
use futures::StreamExt;
use gpui::{
    px, AnyWindowHandle, App, ClipboardItem, Context, EventEmitter, FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent, SharedString, Task, Window,
};
use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

pub use element::{Clear, Copy, InterruptProcess, Paste, TerminalStyle};

/// Output this recent counts as "working" when the title says nothing.
const IDLE_AFTER: Duration = Duration::from_millis(600);
/// Output this soon after a keystroke is the echo, not work.
const ECHO_WINDOW: Duration = Duration::from_millis(150);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Activity {
    Working,
    Waiting,
    Done,
    #[default]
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

fn codex_thread_from_title(title: &str) -> Option<Uuid> {
    let mut parts = title.rsplit(|c: char| c.is_whitespace() || matches!(c, '·' | '—' | '|'))
        .filter(|part| !part.is_empty());
    let id = Uuid::parse_str(parts.next()?).ok()?;
    (parts.next() == Some("codex")).then_some(id)
}

enum TerminalEvent {
    Vte(Event),
    ReplayFinished,
    Exited(i32),
}

#[derive(Clone)]
struct Listener {
    events: UnboundedSender<TerminalEvent>,
    live: Arc<AtomicBool>,
}

impl Listener {
    fn new(events: UnboundedSender<TerminalEvent>) -> Self {
        Self { events, live: Arc::new(AtomicBool::new(false)) }
    }

    fn finish_replay(&self) {
        self.live.store(true, Ordering::Relaxed);
    }
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        match event {
            // The daemon answers protocol queries even when the window is detached.
            Event::PtyWrite(_) | Event::TextAreaSizeRequest(_) | Event::ColorRequest(..) => return,
            // Historical output must never act on the clipboard.
            Event::ClipboardStore(..) | Event::ClipboardLoad(..) if !self.live.load(Ordering::Relaxed) => return,
            _ => {}
        }
        let _ = self.events.unbounded_send(TerminalEvent::Vte(event));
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
    pub codex_thread: Option<Uuid>,
    pub style: TerminalStyle,
    term: Arc<FairMutex<Term<Listener>>>,
    connection: Option<daemon::Connection>,
    requested_size: Option<WindowSize>,
    initial_title: SharedString,
    layout: Rc<RefCell<Layout>>,
    focus: FocusHandle,
    selecting: bool,
    /// The last mouse selection, kept when output drops it from the grid.
    kept: Option<selection::Kept>,
    pressed_link: Option<OutputLink>,
    /// The cell of the last click sent to an app with mouse reporting on.
    reported_press: Option<(usize, usize)>,
    scroll: scroll::ScrollAccumulator,
    title_activity: Option<Activity>,
    last_output: Option<Instant>,
    last_input: Option<Instant>,
    /// The user's unfinished input; typed text from agents waits for it.
    pub gate: input_gate::InputGate,
    /// Text from an agent goes in: the user's keys wait in `held`.
    delivering: bool,
    held: Vec<u8>,
    replay_finished: bool,
    /// Bumped on every screen change (output, resize, title).
    pub generation: u64,
    _events: Task<()>,
}

pub(crate) struct OpenLink {
    pub link: OutputLink,
    pub window: AnyWindowHandle,
}

impl EventEmitter<OpenLink> for Terminal {}

/// A connected terminal before it is bound to a GPUI entity.
pub struct Spawned {
    term: Arc<FairMutex<Term<Listener>>>,
    connection: Option<daemon::Connection>,
    events: UnboundedReceiver<TerminalEvent>,
    title: String,
}

impl Spawned {
    pub fn offline(title: String, scrollback: usize) -> Self {
        let (tx, events) = futures::channel::mpsc::unbounded();
        let term = daemon::client_grid(scrollback, Listener::new(tx));
        Self { term, connection: None, events, title }
    }

    pub fn endpoint(&self) -> Option<daemon::Endpoint> {
        self.connection.as_ref().map(|connection| connection.endpoint.clone())
    }

    pub fn stop(&self) {
        if let Some(connection) = &self.connection {
            connection.stop();
        }
    }
}

impl Terminal {
    pub fn new(spawned: Spawned, style: TerminalStyle, cx: &mut Context<Self>) -> Self {
        let Spawned { term, connection, events: mut rx, title } = spawned;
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
                        match event {
                            TerminalEvent::Vte(event) => this.handle_event(event, cx),
                            TerminalEvent::ReplayFinished => this.replay_finished = true,
                            TerminalEvent::Exited(code) => {
                                this.exited = Some(code);
                                this.generation = this.generation.wrapping_add(1);
                            }
                        }
                    }
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        });

        let initial_title: SharedString = title.into();
        let mut this = Self {
            title: initial_title.clone(),
            initial_title,
            exited: connection.is_none().then_some(-1),
            codex_thread: None,
            style,
            term,
            connection,
            requested_size: None,
            layout: Rc::new(RefCell::new(Layout {
                origin: Point::default(),
                cell_width: px(8.0),
                line_height: px(16.0),
                cols: 100,
                rows: 30,
            })),
            focus: cx.focus_handle(),
            selecting: false,
            kept: None,
            pressed_link: None,
            reported_press: None,
            scroll: scroll::ScrollAccumulator::default(),
            title_activity: None,
            last_output: None,
            last_input: None,
            gate: Default::default(),
            delivering: false,
            held: Vec::new(),
            replay_finished: false,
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

    pub(crate) fn update_agent_activity(&self, provider: Provider, tracker: &mut AgentActivity) {
        tracker.note_input(self.last_input);
        if !self.replay_finished || self.exited.is_some() || !tracker.should_inspect(self.generation) {
            return;
        }
        let screen = agent_activity::live_screen(&self.term.lock());
        tracker.observe(agent_rules::detect(provider, &self.title, &screen));
        tracker.note_limit(agent_rules::limit_reached(&screen));
    }

    fn write(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        let bytes = bytes.into();
        if let Some(connection) = self.connection.as_ref().filter(|_| !bytes.is_empty()) {
            connection.input(bytes);
        }
    }

    fn window_size(&self) -> WindowSize {
        let l = *self.layout.borrow();
        WindowSize {
            num_lines: l.rows.clamp(1, 2000) as u16,
            num_cols: l.cols.clamp(2, 2000) as u16,
            cell_width: f32::from(l.cell_width) as u16,
            cell_height: f32::from(l.line_height) as u16,
        }
    }

    fn handle_event(&mut self, event: Event, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        match event {
            Event::Title(title) => {
                self.title_activity = activity_from_title(&title);
                if let Some(id) = codex_thread_from_title(&title) {
                    self.codex_thread = Some(id);
                }
                self.title = title.into();
            }
            Event::Wakeup => {
                let now = Instant::now();
                if self.last_input.is_none_or(|t| now.duration_since(t) > ECHO_WINDOW) {
                    self.last_output = Some(now);
                }
            }
            Event::ResetTitle => {
                self.title = self.initial_title.clone();
                self.title_activity = None;
            }
            Event::ClipboardStore(_, text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
            Event::ClipboardLoad(_, format) => {
                let text = cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default();
                self.write(format(&text).into_bytes());
            }
            _ => {}
        }
    }

    /// Called from prepaint when the measured grid size changes.
    fn resize(&mut self, layout: Layout) {
        *self.layout.borrow_mut() = layout;
        let size = self.window_size();
        if self.requested_size.is_none_or(|last| {
            (last.num_cols, last.num_lines, last.cell_width, last.cell_height)
                != (size.num_cols, size.num_lines, size.cell_width, size.cell_height)
        }) {
            self.requested_size = Some(size);
            if let Some(connection) = &self.connection {
                connection.resize(size);
            }
        }
    }

    pub fn stop(&self) {
        if let Some(connection) = &self.connection {
            connection.stop();
        }
    }

    pub(crate) fn set_dark(&self, dark: bool) {
        if let Some(connection) = &self.connection {
            connection.set_dark(dark);
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let mode = *self.term.lock().mode();
        if let Some(bytes) = keys::to_esc(&event.keystroke, mode, self.style.option_as_meta) {
            self.send_key(bytes, cx);
        }
    }

    fn send_key(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        {
            let mut term = self.term.lock();
            term.scroll_display(Scroll::Bottom);
            term.selection = None;
        }
        self.kept = None;
        self.last_input = Some(Instant::now());
        self.gate.key(&bytes);
        if self.delivering {
            self.held.extend_from_slice(&bytes);
        } else {
            self.write(bytes);
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// Paste text or save a clipboard image and paste its path.
    pub fn paste(&mut self, cx: &mut Context<Self>) {
        #[cfg(windows)]
        if let Some(text) = windows_clipboard::read_text().filter(|text| !text.is_empty()) {
            self.paste_text(&text);
            return;
        }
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

    /// The user pastes text (bracketed when the program asked for it).
    pub fn paste_text(&mut self, text: &str) {
        self.gate.paste(text);
        self.write_paste(text);
    }

    fn write_paste(&mut self, text: &str) {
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
        self.gate.sent();
        for file in files {
            self.write_paste(&crate::attachments::quote_paths(std::slice::from_ref(file)));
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
            cx.background_executor().timer(input_gate::PASTE_GAP).await;
            let _ = this.update(cx, |this, _| this.write(&b"\r"[..]));
        })
        .detach();
    }

    /// Text typed on a paired phone.
    pub fn input(&mut self, text: &str) {
        self.last_input = Some(Instant::now());
        self.gate.typed(text);
        if self.delivering {
            self.held.extend_from_slice(text.as_bytes());
        } else {
            self.write(text.as_bytes().to_vec());
        }
    }

    /// Keys from an agent (`superior agent keys`): no draft, no hold.
    pub fn agent_keys(&mut self, text: &str) {
        self.write(text.as_bytes().to_vec());
    }

    /// Type text from an agent or the app as one prompt and press Enter.
    /// The caller waits until `gate.hold()` is zero. The user's keys in the
    /// meantime wait and go in after the Enter.
    pub fn deliver(&mut self, text: &str, cx: &mut Context<Self>) {
        let text = text.replace("\x1b[201~", "").replace('\x1b', "").replace("\r\n", "\n");
        let bracketed = self.term.lock().mode().contains(TermMode::BRACKETED_PASTE);
        let body = if bracketed { format!("\x1b[200~{text}\x1b[201~") } else { text.replace('\n', " ") };
        self.delivering = true;
        self.write(body.into_bytes());
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(input_gate::PASTE_GAP).await;
            let _ = this.update(cx, |this, _| {
                this.write(&b"\r"[..]);
                this.delivering = false;
                let held = std::mem::take(&mut this.held);
                if !held.is_empty() {
                    this.write(held);
                }
            });
        })
        .detach();
    }

    /// When output last arrived (not the echo of a key).
    pub fn last_output(&self) -> Option<Instant> {
        self.last_output
    }

    /// Grid size: (columns, rows).
    pub fn size(&self) -> (usize, usize) {
        let term = self.term.lock();
        (term.columns(), term.screen_lines())
    }

    /// The visible screen as ANSI text, for a phone to redraw.
    pub fn snapshot(&self) -> String {
        snapshot::render(&self.term.lock())
    }

    /// The last `lines` lines as plain text, for another agent to read.
    pub fn text(&self, lines: usize, history: bool) -> String {
        snapshot::plain_text(&self.term.lock(), lines, history)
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

    fn copy(&mut self, window: &Window, cx: &mut Context<Self>) {
        let live = self.term.lock().selection_to_string().filter(|t| !t.is_empty());
        // Output can drop the selection from the grid; its text stays copyable.
        let text = live.or_else(|| self.kept.as_ref().and_then(|k| k.text.clone()));
        if let Some(text) = text {
            copy_text(text, window, cx);
        }
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        // Ctrl-L lets the shell redraw its prompt on a clean screen.
        self.write(&b"\x0c"[..]);
        cx.notify();
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let layout = *self.layout.borrow();
        let lines = self.scroll.lines(event.delta, event.touch_phase, layout.line_height);
        if lines == 0 {
            return;
        }
        let mut term = self.term.lock();
        let mode = *term.mode();
        let up = lines > 0;
        let sequence = if !event.modifiers.shift && mode.intersects(TermMode::MOUSE_MODE) {
            let (col, row, _) = layout.hit_cell(event.position, &*term);
            scroll::mouse_report(mode, event.modifiers, scroll::wheel_button(up), true, col + 1, row + 1)
        } else if !event.modifiers.shift
            && mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL)
        {
            Some(scroll::arrow(mode, up).to_vec())
        } else {
            term.scroll_display(Scroll::Delta(lines));
            None
        };
        drop(term);
        if let Some(sequence) = sequence {
            self.write(sequence.repeat(lines.unsigned_abs() as usize));
        }
        cx.notify();
    }

    fn grid_point(&self, position: Point<Pixels>) -> (GridPoint, Side) {
        let term = self.term.lock();
        let (col, row, side) = self.layout.borrow().hit_cell(position, &*term);
        let offset = term.grid().display_offset() as i32;
        (GridPoint::new(Line(row as i32 - offset), Column(col)), side)
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let open_link = if cfg!(target_os = "macos") {
            event.modifiers.platform
        } else {
            event.modifiers.control
        };
        self.pressed_link = (open_link && event.click_count == 1)
            .then(|| self.link_at(event.position))
            .flatten();
        if self.pressed_link.is_some() {
            self.selecting = false;
            return;
        }
        // An app with mouse reporting on (a TUI such as Codex) gets the click.
        // Shift keeps the local text selection, as in other terminals.
        if !event.modifiers.shift && event.click_count == 1 {
            if let Some(cell) = self.report_mouse(event.position, event.modifiers, scroll::LEFT_BUTTON, true) {
                self.reported_press = Some(cell);
                self.selecting = false;
                self.kept = None;
                self.term.lock().selection = None;
                cx.notify();
                return;
            }
        }
        let (point, side) = self.grid_point(event.position);
        let kind = match event.click_count {
            2 => SelectionType::Semantic,
            3 => SelectionType::Lines,
            _ => SelectionType::Simple,
        };
        let mut term = self.term.lock();
        let kept = selection::Kept::new(&term, kind, point, side);
        term.selection = kept.selection(&term).or(Some(Selection::new(kind, point, side)));
        drop(term);
        self.kept = Some(kept);
        self.selecting = true;
        cx.notify();
    }

    fn link_at(&self, position: Point<Pixels>) -> Option<OutputLink> {
        let term = self.term.lock();
        let grid = term.grid();
        let (col, row, _) = self.layout.borrow().hit_cell(position, &*term);
        let point = GridPoint::new(Line(row as i32 - grid.display_offset() as i32), Column(col));
        grid_link_at(grid, point)
    }

    /// Sends a mouse event to the app if it turned on mouse reporting.
    /// Returns the reported cell, or `None` if the app does not want it.
    fn report_mouse(
        &mut self,
        position: Point<Pixels>,
        modifiers: gpui::Modifiers,
        button: u8,
        pressed: bool,
    ) -> Option<(usize, usize)> {
        let term = self.term.lock();
        let mode = *term.mode();
        let wanted = if button & scroll::MOTION != 0 {
            TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION
        } else {
            TermMode::MOUSE_MODE
        };
        if !mode.intersects(wanted) {
            return None;
        }
        let (col, row, _) = self.layout.borrow().hit_cell(position, &*term);
        drop(term);
        let report = scroll::mouse_report(mode, modifiers, button, pressed, col + 1, row + 1)?;
        self.write(report);
        Some((col, row))
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(last) = self.reported_press {
            if event.pressed_button != Some(MouseButton::Left) {
                self.reported_press = None;
                return;
            }
            let cell = {
                let term = self.term.lock();
                let (col, row, _) = self.layout.borrow().hit_cell(event.position, &*term);
                (col, row)
            };
            if cell != last {
                let button = scroll::LEFT_BUTTON + scroll::MOTION;
                if self.report_mouse(event.position, event.modifiers, button, true).is_some() {
                    self.reported_press = Some(cell);
                }
            }
            return;
        }
        if !self.selecting || event.pressed_button != Some(MouseButton::Left) {
            self.selecting = false;
            return;
        }
        let (point, side) = self.grid_point(event.position);
        let mut term = self.term.lock();
        if let Some(kept) = self.kept.as_mut() {
            // Built again each move: a redraw may have dropped it.
            kept.extend(&term, point, side);
            term.selection = kept.selection(&term);
        } else if let Some(selection) = term.selection.as_mut() {
            selection.update(point, side);
        }
        drop(term);
        cx.notify();
    }

    fn on_mouse_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(link) = self.pressed_link.take() {
            if self.link_at(event.position).as_ref() == Some(&link) {
                cx.emit(OpenLink { link, window: window.window_handle() });
            }
            return;
        }
        if self.reported_press.take().is_some() {
            self.report_mouse(event.position, event.modifiers, scroll::LEFT_BUTTON, false);
            return;
        }
        let was_selecting = std::mem::take(&mut self.selecting);
        let mut term = self.term.lock();
        if was_selecting && term.selection.is_none() {
            term.selection = self.kept.as_ref().and_then(|k| k.selection(&term));
        }
        if term.selection.as_ref().is_some_and(|s| s.is_empty()) {
            term.selection = None;
        }
        let text = term.selection_to_string().filter(|t| !t.is_empty());
        drop(term);
        if was_selecting {
            match (self.kept.as_mut(), &text) {
                (Some(kept), Some(_)) => kept.text = text.clone(),
                _ => self.kept = None,
            }
        }
        let copied = text.filter(|_| self.style.copy_on_select);
        if let Some(text) = copied {
            copy_text(text, window, cx);
        }
        cx.notify();
    }
}

fn grid_link_at(grid: &Grid<Cell>, point: GridPoint) -> Option<OutputLink> {
    let cell = &grid[point];
    if let Some(link) = cell.hyperlink() {
        return OutputLink::parse(link.uri(), true);
    }
    // A displayed link can span several rows in a narrow pane.
    let last_column = Column(grid.columns() - 1);
    let top = -(grid.history_size() as i32);
    let bottom = grid.screen_lines() as i32 - 1;
    let mut start = point.line.0;
    let mut end = start;
    while start > top
        && point.line.0 - start < 16
        && grid[Line(start - 1)][last_column]
            .flags
            .contains(Flags::WRAPLINE)
    {
        start -= 1;
    }
    while end < bottom
        && end - point.line.0 < 16
        && grid[Line(end)][last_column].flags.contains(Flags::WRAPLINE)
    {
        end += 1;
    }
    let mut text = String::new();
    let mut index = None;
    let mut previous = 0;
    for line in start..=end {
        for col in 0..grid.columns() {
            let cell = &grid[Line(line)][Column(col)];
            if cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            let spacer = cell.flags.contains(Flags::WIDE_CHAR_SPACER);
            if line == point.line.0 && col == point.column.0 {
                index = Some(if spacer { previous } else { text.len() });
            }
            if !spacer {
                previous = text.len();
                text.push(cell.c);
                if let Some(zerowidth) = cell.zerowidth() {
                    text.extend(zerowidth);
                }
            }
        }
    }
    let index = index?;
    let link = plain_links(&text)
        .find(|(range, _)| range.contains(&index))
        .map(|(_, link)| link);
    link
}

#[cfg(windows)]
fn copy_text(text: String, window: &Window, cx: &mut Context<Terminal>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let written = HasWindowHandle::window_handle(window).ok().is_some_and(|handle| match handle.as_raw() {
        RawWindowHandle::Win32(handle) => windows_clipboard::write_text(handle.hwnd.get() as _, &text).is_ok(),
        _ => false,
    });
    if !written {
        // Another app held the clipboard for too long; let GPUI try once more.
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }
}

#[cfg(not(windows))]
fn copy_text(text: String, _: &Window, cx: &mut Context<Terminal>) {
    cx.write_to_clipboard(ClipboardItem::new_string(text));
}

impl Layout {
    fn hit_cell(&self, position: Point<Pixels>, grid: &impl Dimensions) -> (usize, usize, Side) {
        let x = f32::from(position.x - self.origin.x).max(0.0);
        let y = f32::from(position.y - self.origin.y).max(0.0);
        let cw = f32::from(self.cell_width).max(1.0);
        let col = ((x / cw) as usize).min(grid.columns().saturating_sub(1));
        let row = ((y / f32::from(self.line_height).max(1.0)) as usize)
            .min(grid.screen_lines().saturating_sub(1));
        let side = if x % cw > cw / 2.0 { Side::Right } else { Side::Left };
        (col, row, side)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_link_can_wrap_across_rows() {
        let mut grid = Grid::<Cell>::new(3, 10, 0);
        for (index, ch) in "  https://example.test/a".chars().enumerate() {
            grid[Line((index / 10) as i32)][Column(index % 10)].c = ch;
        }
        grid[Line(0)][Column(9)].flags.insert(Flags::WRAPLINE);
        grid[Line(1)][Column(9)].flags.insert(Flags::WRAPLINE);
        let expected = OutputLink::parse("https://example.test/a", false).unwrap();
        for point in [GridPoint::new(Line(0), Column(2)), GridPoint::new(Line(2), Column(2))] {
            assert_eq!(grid_link_at(&grid, point).as_ref(), Some(&expected));
        }
        assert_eq!(grid_link_at(&grid, GridPoint::new(Line(2), Column(8))), None);
    }

    #[test]
    fn terminal_osc_link_uses_the_destination_instead_of_the_label() {
        use alacritty_terminal::term::cell::Hyperlink;

        let mut grid = Grid::<Cell>::new(2, 8, 0);
        let point = GridPoint::new(Line(0), Column(0));
        grid[point].c = 'X';
        grid[point].set_hyperlink(Some(Hyperlink::new(Some("manual"), "https://example.test/guide".into())));
        assert_eq!(grid_link_at(&grid, point), OutputLink::parse("https://example.test/guide", true));
    }

    #[test]
    fn title_spinners() {
        assert_eq!(activity_from_title("◐ Claude Code"), Some(Activity::Working));
        assert_eq!(activity_from_title("⠋ codex"), Some(Activity::Working));
        assert_eq!(activity_from_title("✳ Claude Code"), Some(Activity::Idle));
        assert_eq!(activity_from_title("zsh"), None);
        assert_eq!(activity_from_title(""), None);
    }

    #[test]
    fn codex_title_reports_an_exact_thread_id() {
        let id = Uuid::new_v4();
        assert_eq!(codex_thread_from_title(&format!("⠋ codex | {id}")), Some(id));
        assert_eq!(codex_thread_from_title(&format!("shell | {id}")), None);
        assert_eq!(codex_thread_from_title("codex | Named conversation"), None);
    }
}

pub fn focus(terminal: &gpui::Entity<Terminal>, window: &mut Window, cx: &mut App) {
    let handle = terminal.read(cx).focus_handle().clone();
    window.focus(&handle, cx);
}
