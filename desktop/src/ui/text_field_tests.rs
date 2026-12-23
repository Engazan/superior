//! Tests of the text field keys.

use super::*;

fn typed(s: &'static str) -> Keystroke {
    let mut k = Keystroke::parse(s).unwrap();
    if k.key.chars().count() == 1 && !k.modifiers.platform && !k.modifiers.control && !k.modifiers.alt {
        k.key_char = Some(k.key.clone());
    }
    if k.key == "space" {
        k.key_char = Some(" ".into());
    }
    k
}

/// A clipboard for tests: reads and writes one string.
fn press(f: &mut TextField, key: &'static str, clip: &mut Option<String>) -> bool {
    f.edit(&typed(key), &mut |write| match write {
        Some(text) => {
            *clip = Some(text);
            None
        }
        None => clip.clone(),
    })
}

fn keys(f: &mut TextField, list: &[&'static str]) {
    let mut clip = None;
    for key in list {
        press(f, key, &mut clip);
    }
}

#[test]
fn edits_text() {
    let mut f = TextField::with_space('-');
    let mut clip = None;
    for key in ["a", "space", "b"] {
        assert!(press(&mut f, key, &mut clip));
    }
    assert_eq!(f.text, "a-b");
    press(&mut f, "backspace", &mut clip);
    assert_eq!(f.text, "a-");
    let mut clip = Some("x\ny".into());
    press(&mut f, "cmd-v", &mut clip);
    assert_eq!(f.text, "a-x");
    assert!(!press(&mut f, "cmd-k", &mut clip));
}

#[test]
fn edits_at_the_caret() {
    let mut f = TextField { text: "helo world".into(), ..TextField::default() };
    keys(&mut f, &["alt-left", "alt-left", "right", "right", "right", "l"]);
    assert_eq!(f.text, "hello world");
    keys(&mut f, &["cmd-right", "backspace"]);
    assert_eq!(f.text, "hello worl");
    keys(&mut f, &["home", "delete", "j"]);
    assert_eq!((f.text.as_str(), f.caret()), ("jello worl", 1));
    keys(&mut f, &["alt-right", "alt-backspace"]);
    assert_eq!(f.text, " worl");
    keys(&mut f, &["end", "cmd-backspace"]);
    assert_eq!((f.text.as_str(), f.caret.at.get()), ("", None));
}

#[test]
fn the_caret_counts_chars_and_follows_new_text() {
    let mut f = TextField { text: "žltý".into(), ..TextField::default() };
    keys(&mut f, &["left", "left", "x"]);
    assert_eq!(f.text, "žlxtý");
    f.text = "ab".into();
    f.caret.at.set(None);
    keys(&mut f, &["c"]);
    assert_eq!(f.text, "abc");
    f.text.clear();
    assert_eq!(f.caret(), 0);
}

#[test]
fn multiline_moves_between_lines() {
    let mut f = TextField { text: "one\ntwo".into(), ..TextField::multiline() };
    keys(&mut f, &["cmd-left", "x"]);
    assert_eq!(f.text, "one\nxtwo");
    keys(&mut f, &["up", "y"]);
    assert_eq!(f.text, "oyne\nxtwo");
    keys(&mut f, &["down", "down", "z"]);
    assert_eq!(f.text, "oyne\nxtwoz");
    let mut single = TextField { text: "ab".into(), ..TextField::default() };
    assert!(!press(&mut single, "up", &mut None));
}

#[test]
fn a_selection_is_replaced_deleted_copied_and_cut() {
    let mut f = TextField { text: "hello world".into(), ..TextField::default() };
    keys(&mut f, &["alt-left", "shift-alt-left", "shift-alt-left"]);
    assert_eq!(f.selected_text().as_deref(), Some("hello "));
    keys(&mut f, &["x"]);
    assert_eq!(f.text, "xworld");
    keys(&mut f, &["shift-cmd-right", "backspace"]);
    assert_eq!(f.text, "x");
    f.text = "abc def".into();
    let mut clip = None;
    press(&mut f, "cmd-a", &mut clip);
    press(&mut f, "cmd-c", &mut clip);
    assert_eq!((clip.as_deref(), f.text.as_str()), (Some("abc def"), "abc def"));
    keys(&mut f, &["home", "shift-right", "shift-right"]);
    press(&mut f, "cmd-x", &mut clip);
    assert_eq!((clip.as_deref(), f.text.as_str()), (Some("ab"), "c def"));
    keys(&mut f, &["shift-end", "left"]);
    assert_eq!((f.selection(), f.caret()), (None, 0));
}

#[test]
fn a_secret_is_not_copied() {
    let mut f = TextField { text: "token".into(), ..TextField::secret() };
    let mut clip = None;
    press(&mut f, "cmd-a", &mut clip);
    assert!(!press(&mut f, "cmd-c", &mut clip));
    assert_eq!(clip, None);
}
