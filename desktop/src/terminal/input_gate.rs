//! The user's unfinished input in a terminal. Text that an agent or the app
//! types into a pane waits while the user writes, so it never lands in the
//! middle of their draft. Adapted from herdr-core's `Gate` (Apache-2.0).

use std::time::{Duration, Instant};

/// Quiet time after the user's last key before typed text goes in.
pub const QUIET: Duration = Duration::from_secs(3);
/// Longest wait for an unfinished draft, from the user's last key.
pub const DRAFT_WAIT: Duration = Duration::from_secs(60);
/// Pause between pasted text and its Enter, and after the user's Enter.
pub const PASTE_GAP: Duration = Duration::from_millis(200);

#[derive(Default)]
pub struct InputGate {
    last_key: Option<Instant>,
    /// Characters of the draft: typed and pasted, minus Backspace.
    draft: usize,
    /// The last key sent the draft (Enter) or cleared it (Ctrl-C, Ctrl-U).
    ended: bool,
}

impl InputGate {
    /// How long typed text must still wait.
    pub fn hold(&self) -> Duration {
        let Some(at) = self.last_key else { return Duration::ZERO };
        let hold = if self.ended {
            PASTE_GAP
        } else if self.draft > 0 {
            DRAFT_WAIT
        } else {
            QUIET
        };
        hold.saturating_sub(at.elapsed())
    }

    pub fn has_draft(&self) -> bool {
        self.draft > 0
    }

    /// The bytes of one key the user pressed.
    pub fn key(&mut self, bytes: &[u8]) {
        self.last_key = Some(Instant::now());
        match bytes {
            b"\r" | b"\n" | [0x03] | [0x15] => self.end(),
            [0x7f] | [0x08] => {
                self.ended = false;
                self.draft = self.draft.saturating_sub(1);
            }
            [0x1b, b'[', rest @ ..] if rest.ends_with(b"u") => self.csi_u(&rest[..rest.len() - 1]),
            // Arrows, function keys and Alt combinations type no text.
            [0x1b, ..] => self.ended = false,
            _ => {
                let typed = std::str::from_utf8(bytes).map_or(0, |s| s.chars().filter(|c| !c.is_control()).count());
                if typed > 0 {
                    self.ended = false;
                    self.draft += typed;
                }
            }
        }
    }

    /// Text the user pasted or dropped.
    pub fn paste(&mut self, text: &str) {
        self.last_key = Some(Instant::now());
        self.ended = false;
        self.draft += text.chars().filter(|c| !c.is_control()).count();
    }

    /// Text typed on a phone: its Enter, Backspace and characters count.
    pub fn typed(&mut self, text: &str) {
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                // A key sequence (arrow, function key): skip to its final byte.
                if chars.peek() == Some(&'[') {
                    chars.next();
                    while chars.next_if(|c| !('\x40'..='\x7e').contains(c)).is_some() {}
                    chars.next();
                }
                continue;
            }
            let mut buf = [0; 4];
            self.key(c.encode_utf8(&mut buf).as_bytes());
        }
    }

    /// The user sent their own text with Enter (the chat view).
    pub fn sent(&mut self) {
        self.last_key = Some(Instant::now());
        self.end();
    }

    fn end(&mut self) {
        self.draft = 0;
        self.ended = true;
    }

    /// A kitty keyboard protocol key: `code[:alt];mods[:event]`.
    fn csi_u(&mut self, body: &[u8]) {
        let Ok(body) = std::str::from_utf8(body) else { return };
        let mut params = body.split(';');
        let code = params.next().and_then(|p| p.split(':').next()?.parse::<u32>().ok());
        let mut mods = params.next().unwrap_or("").split(':');
        let modifiers = mods.next().filter(|s| !s.is_empty()).unwrap_or("1").parse::<u32>().unwrap_or(1);
        // A key release types nothing.
        if mods.next() == Some("3") {
            return;
        }
        let Some(code) = code else { return };
        let modifiers = modifiers.saturating_sub(1) & !0xc0;
        match (code, modifiers + 1) {
            (13 | 3 | 21, 1) | (99 | 117, 5) => self.end(),
            (8 | 127, 1) => {
                self.ended = false;
                self.draft = self.draft.saturating_sub(1);
            }
            (32.., 1 | 2) if char::from_u32(code).is_some_and(|c| !c.is_control()) && !(0xe000..=0xf8ff).contains(&code) => {
                self.ended = false;
                self.draft += 1;
            }
            _ => self.ended = false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_the_draft_and_ends_it() {
        let mut gate = InputGate::default();
        assert_eq!(gate.hold(), Duration::ZERO);
        for key in ["h", "é", "y"] {
            gate.key(key.as_bytes());
        }
        assert!(gate.has_draft());
        assert!(gate.hold() > QUIET, "a draft holds longer than the quiet time");
        gate.key(b"\x7f");
        gate.key(b"\x1b[D");
        assert!(gate.has_draft());
        gate.key(b"\r");
        assert!(!gate.has_draft());
        assert!(gate.hold() <= PASTE_GAP);
    }

    #[test]
    fn backspace_to_empty_leaves_only_the_quiet_time() {
        let mut gate = InputGate::default();
        gate.key(b"a");
        gate.key(b"\x7f");
        assert!(!gate.has_draft());
        let hold = gate.hold();
        assert!(hold > PASTE_GAP && hold <= QUIET);
    }

    #[test]
    fn ctrl_c_and_ctrl_u_clear_the_draft() {
        for clear in [&[0x03u8][..], &[0x15], b"\x1b[99;5u", b"\x1b[117;5u"] {
            let mut gate = InputGate::default();
            gate.paste("long text");
            gate.key(clear);
            assert!(!gate.has_draft(), "{clear:?}");
        }
    }

    #[test]
    fn kitty_keys_count_and_releases_do_not() {
        let mut gate = InputGate::default();
        gate.key(b"\x1b[97u");
        gate.key(b"\x1b[97;1:3u");
        assert!(gate.has_draft());
        gate.key(b"\x1b[127u");
        assert!(!gate.has_draft());
        gate.key(b"\x1b[65;2u");
        gate.key(b"\x1b[13u");
        assert!(!gate.has_draft());
    }

    #[test]
    fn phone_text_counts_like_keys() {
        let mut gate = InputGate::default();
        gate.typed("fix it\x1b[A");
        assert!(gate.has_draft());
        gate.typed("\r");
        assert!(!gate.has_draft());
        gate.sent();
        assert!(gate.hold() <= PASTE_GAP);
    }
}
