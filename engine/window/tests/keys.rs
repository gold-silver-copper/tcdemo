//! Keys by name: the one table scripts, settings and menus read keys by.
// Tests may panic: that is how they fail.
#![allow(clippy::panic, clippy::unwrap_used)]

use window::KeyCode;
use window::keys::{by_name, label, name};

/// Every key a script, a settings file or a menu may name, as its code is
/// written (written out here, not read from the table): each reads as
/// the key of that name and back.
#[test]
fn every_named_key_reads_back_as_itself() {
    let mut names: Vec<String> = ('A'..='Z').map(|c| format!("Key{c}")).collect();
    names.extend((0..=9).map(|n| format!("Digit{n}")));
    names.extend((1..=24).map(|n| format!("F{n}")));
    names.extend((0..=9).map(|n| format!("Numpad{n}")));
    let more = [
        "Space",
        "Enter",
        "Escape",
        "Tab",
        "Backspace",
        "Delete",
        "Insert",
        "Home",
        "End",
        "PageUp",
        "PageDown",
        "ArrowUp",
        "ArrowDown",
        "ArrowLeft",
        "ArrowRight",
        "ShiftLeft",
        "ShiftRight",
        "ControlLeft",
        "ControlRight",
        "AltLeft",
        "AltRight",
        "SuperLeft",
        "SuperRight",
        "CapsLock",
        "Minus",
        "Equal",
        "BracketLeft",
        "BracketRight",
        "Backslash",
        "Semicolon",
        "Quote",
        "Comma",
        "Period",
        "Slash",
        "Backquote",
        "NumpadAdd",
        "NumpadSubtract",
        "NumpadMultiply",
        "NumpadDivide",
        "NumpadDecimal",
        "NumpadEnter",
    ];
    names.extend(more.map(String::from));
    for n in &names {
        let key = by_name(n).unwrap_or_else(|| panic!("{n} is not a key"));
        assert_eq!(format!("{key:?}"), *n, "{n} is another key");
        assert_eq!(name(key), Some(n.as_str()));
    }
}

/// A name is the code's own, exactly: no other spelling is a key.
#[test]
fn only_the_codes_own_name_is_a_key() {
    for n in [
        "W", "keyW", "Keyw", "KeyWW", "Key", "Key1", "Key@", "Digit", "DigitA", "Digit10", "F0",
        "F25", "F01", "F+1", "space", "Return", "Shift", "Meta", "Numpad", "", " KeyW",
    ] {
        assert_eq!(by_name(n), None, "{n:?}");
    }
}

/// A key as a player reads it on a menu (each label written out by hand).
#[test]
fn a_key_is_labelled_as_it_is_printed_on_it() {
    for (key, want) in [
        (KeyCode::KeyW, "W"),
        (KeyCode::Digit7, "7"),
        (KeyCode::Escape, "Esc"),
        (KeyCode::Space, "Space"),
        (KeyCode::ShiftLeft, "Left Shift"),
        (KeyCode::ControlRight, "Right Ctrl"),
        (KeyCode::AltLeft, "Left Alt"),
        (KeyCode::SuperRight, "Right Super"),
        (KeyCode::ArrowLeft, "ArrowLeft"),
        (KeyCode::BracketLeft, "Left Bracket"),
        (KeyCode::F11, "F11"),
        (KeyCode::Numpad3, "Numpad3"),
        (KeyCode::PageDown, "PageDown"),
        // A key the table does not name: as winit names it.
        (KeyCode::AudioVolumeUp, "AudioVolumeUp"),
    ] {
        assert_eq!(label(key), want, "{key:?}");
    }
}
