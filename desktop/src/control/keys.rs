//! Logical key names for `superior agent keys`, as terminal bytes.

/// Bytes for one key name: `enter`, `esc`, `tab`, `backspace`, `space`,
/// `up`, `down`, `left`, `right`, `ctrl+<letter>` or one character.
pub fn bytes(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    let named = match lower.as_str() {
        "enter" | "return" => "\r",
        "esc" | "escape" => "\x1b",
        "tab" => "\t",
        "backspace" => "\x7f",
        "space" => " ",
        "up" => "\x1b[A",
        "down" => "\x1b[B",
        "right" => "\x1b[C",
        "left" => "\x1b[D",
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.into());
    }
    if let Some(letter) = lower.strip_prefix("ctrl+") {
        let mut chars = letter.chars();
        return match (chars.next(), chars.next()) {
            (Some(c @ 'a'..='z'), None) => Some(((c as u8 - b'a' + 1) as char).to_string()),
            _ => None,
        };
    }
    let mut chars = name.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if !c.is_control() => Some(c.to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::bytes;

    #[test]
    fn key_names() {
        assert_eq!(bytes("Enter").as_deref(), Some("\r"));
        assert_eq!(bytes("esc").as_deref(), Some("\x1b"));
        assert_eq!(bytes("ctrl+c").as_deref(), Some("\x03"));
        assert_eq!(bytes("up").as_deref(), Some("\x1b[A"));
        assert_eq!(bytes("y").as_deref(), Some("y"));
        assert_eq!(bytes("2").as_deref(), Some("2"));
        assert_eq!(bytes("ctrl+1"), None);
        assert_eq!(bytes("hello"), None);
    }
}
