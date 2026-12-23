//! Translate GPUI keystrokes into the bytes a terminal application expects.

use alacritty_terminal::term::TermMode;
use gpui::Keystroke;

/// xterm modifier parameter: 1 + shift + 2*alt + 4*ctrl.
fn modifier_param(k: &Keystroke) -> u8 {
    1 + k.modifiers.shift as u8 + 2 * k.modifiers.alt as u8 + 4 * k.modifiers.control as u8
}

fn csi(k: &Keystroke, final_byte: char, app_cursor: bool) -> String {
    let m = modifier_param(k);
    if m > 1 {
        format!("\x1b[1;{m}{final_byte}")
    } else if app_cursor {
        format!("\x1bO{final_byte}")
    } else {
        format!("\x1b[{final_byte}")
    }
}

fn tilde(k: &Keystroke, code: u8) -> String {
    let m = modifier_param(k);
    if m > 1 {
        format!("\x1b[{code};{m}~")
    } else {
        format!("\x1b[{code}~")
    }
}

/// Returns `None` for keys the app handles itself (Cmd shortcuts, bare modifiers).
pub fn to_esc(k: &Keystroke, mode: TermMode, option_as_meta: bool) -> Option<Vec<u8>> {
    let m = &k.modifiers;
    if m.platform || m.function && k.key.len() == 1 {
        return None;
    }
    let app_cursor = mode.contains(TermMode::APP_CURSOR);
    let alt_meta = m.alt && (option_as_meta || !cfg!(target_os = "macos"));
    let named = match k.key.as_str() {
        "enter" if m.shift || m.alt => Some("\x1b\r".to_string()),
        "enter" => Some("\r".into()),
        "tab" if m.shift => Some("\x1b[Z".into()),
        "tab" => Some("\t".into()),
        "escape" => Some("\x1b".into()),
        "backspace" if m.control => Some("\x08".into()),
        "backspace" if m.alt => Some("\x1b\x7f".into()),
        "backspace" => Some("\x7f".into()),
        "space" if m.control => Some("\0".into()),
        "up" => Some(csi(k, 'A', app_cursor)),
        "down" => Some(csi(k, 'B', app_cursor)),
        "right" if m.alt && !m.shift && !m.control => Some("\x1bf".into()),
        "left" if m.alt && !m.shift && !m.control => Some("\x1bb".into()),
        "right" => Some(csi(k, 'C', app_cursor)),
        "left" => Some(csi(k, 'D', app_cursor)),
        "home" => Some(csi(k, 'H', app_cursor)),
        "end" => Some(csi(k, 'F', app_cursor)),
        "insert" => Some(tilde(k, 2)),
        "delete" => Some(tilde(k, 3)),
        "pageup" => Some(tilde(k, 5)),
        "pagedown" => Some(tilde(k, 6)),
        "f1" => Some("\x1bOP".into()),
        "f2" => Some("\x1bOQ".into()),
        "f3" => Some("\x1bOR".into()),
        "f4" => Some("\x1bOS".into()),
        "f5" => Some(tilde(k, 15)),
        "f6" => Some(tilde(k, 17)),
        "f7" => Some(tilde(k, 18)),
        "f8" => Some(tilde(k, 19)),
        "f9" => Some(tilde(k, 20)),
        "f10" => Some(tilde(k, 21)),
        "f11" => Some(tilde(k, 23)),
        "f12" => Some(tilde(k, 24)),
        _ => None,
    };
    if let Some(seq) = named {
        return Some(seq.into_bytes());
    }

    if m.control && k.key.chars().count() == 1 {
        let c = k.key.chars().next()?.to_ascii_lowercase();
        let byte = match c {
            'a'..='z' => c as u8 - b'a' + 1,
            '@' | '2' => 0,
            '[' | '3' => 0x1b,
            '\\' | '4' => 0x1c,
            ']' | '5' => 0x1d,
            '^' | '6' => 0x1e,
            '_' | '-' | '7' => 0x1f,
            '/' => 0x1f,
            '8' => 0x7f,
            _ => return None,
        };
        let mut out = if alt_meta { vec![0x1b] } else { Vec::new() };
        out.push(byte);
        return Some(out);
    }

    if alt_meta && k.key.chars().count() == 1 {
        let c = if m.shift { k.key.to_uppercase() } else { k.key.clone() };
        return Some(format!("\x1b{c}").into_bytes());
    }

    let typed = k.key_char.clone().or_else(|| (k.key == "space").then(|| " ".to_string()))?;
    Some(typed.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(s: &'static str) -> Keystroke {
        let mut k = Keystroke::parse(s).unwrap();
        if k.key_char.is_none() && k.key.chars().count() == 1 && !k.modifiers.control && !k.modifiers.platform {
            k.key_char = Some(if k.modifiers.shift { k.key.to_uppercase() } else { k.key.clone() });
        }
        k
    }

    fn esc(s: &'static str) -> Option<Vec<u8>> {
        to_esc(&key(s), TermMode::empty(), true)
    }

    #[test]
    fn control_letters() {
        assert_eq!(esc("ctrl-c"), Some(vec![3]));
        assert_eq!(esc("ctrl-a"), Some(vec![1]));
    }

    #[test]
    fn arrows_and_modifiers() {
        assert_eq!(esc("up"), Some(b"\x1b[A".to_vec()));
        assert_eq!(to_esc(&key("up"), TermMode::APP_CURSOR, false), Some(b"\x1bOA".to_vec()));
        assert_eq!(esc("shift-up"), Some(b"\x1b[1;2A".to_vec()));
        assert_eq!(esc("ctrl-delete"), Some(b"\x1b[3;5~".to_vec()));
    }

    #[test]
    fn enter_variants() {
        assert_eq!(esc("enter"), Some(b"\r".to_vec()));
        assert_eq!(esc("shift-enter"), Some(b"\x1b\r".to_vec()));
    }

    #[test]
    fn platform_shortcuts_are_ignored() {
        assert_eq!(esc("cmd-v"), None);
    }

    #[test]
    fn meta_and_plain_text() {
        assert_eq!(esc("alt-b"), Some(b"\x1bb".to_vec()));
        assert_eq!(esc("x"), Some(b"x".to_vec()));
    }
}
