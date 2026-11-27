//! Keys by name: the one table between a [`KeyCode`] and the name a script,
//! a settings file or a test writes it by (the code's own name: `KeyW`,
//! `Digit1`, `ShiftLeft`, `F5`), and the label a player reads on a menu
//! (`W`, `1`, `Left Shift`, `F5`).

use winit::keyboard::KeyCode;

macro_rules! table {
    ($($key:ident)*) => {
        /// Every key with a name, by its code's name.
        const KEYS: &[(KeyCode, &str)] = &[$((KeyCode::$key, stringify!($key))),*];
    };
}

table! {
    KeyA KeyB KeyC KeyD KeyE KeyF KeyG KeyH KeyI KeyJ KeyK KeyL KeyM
    KeyN KeyO KeyP KeyQ KeyR KeyS KeyT KeyU KeyV KeyW KeyX KeyY KeyZ
    Digit0 Digit1 Digit2 Digit3 Digit4 Digit5 Digit6 Digit7 Digit8 Digit9
    F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12
    F13 F14 F15 F16 F17 F18 F19 F20 F21 F22 F23 F24
    Space Enter Escape Tab Backspace Delete Insert Home End PageUp PageDown
    ArrowUp ArrowDown ArrowLeft ArrowRight
    ShiftLeft ShiftRight ControlLeft ControlRight AltLeft AltRight SuperLeft SuperRight
    CapsLock NumLock ScrollLock PrintScreen Pause ContextMenu
    Minus Equal BracketLeft BracketRight Backslash Semicolon Quote Comma Period Slash Backquote
    IntlBackslash
    Numpad0 Numpad1 Numpad2 Numpad3 Numpad4 Numpad5 Numpad6 Numpad7 Numpad8 Numpad9
    NumpadAdd NumpadSubtract NumpadMultiply NumpadDivide NumpadDecimal NumpadEnter
}

/// The key named `name` (its code's name, exactly: `KeyW`, not `w`).
pub fn by_name(name: &str) -> Option<KeyCode> {
    KEYS.iter().find(|(_, n)| *n == name).map(|(k, _)| *k)
}

/// The name of `key` that [`by_name`] reads back; `None` for a key the
/// table does not name.
pub fn name(key: KeyCode) -> Option<&'static str> {
    KEYS.iter().find(|(k, _)| *k == key).map(|(_, n)| *n)
}

/// `key` as a player reads it on a menu: the name without `Key` or
/// `Digit`, a side first (`Left Shift`, `Right Ctrl`), `Esc` for Escape.
/// A key the table does not name is written as winit names it.
pub fn label(key: KeyCode) -> String {
    let Some(name) = name(key) else {
        return format!("{key:?}");
    };
    if name == "Escape" {
        return "Esc".to_owned();
    }
    for (end, side) in [("Left", "Left "), ("Right", "Right ")] {
        if let Some(base) = name
            .strip_suffix(end)
            .filter(|b| !b.is_empty() && *b != "Arrow")
        {
            let base = if base == "Control" { "Ctrl" } else { base };
            return format!("{side}{base}");
        }
    }
    for prefix in ["Key", "Digit"] {
        if let Some(rest) = name.strip_prefix(prefix).filter(|r| r.len() == 1) {
            return rest.to_owned();
        }
    }
    name.to_owned()
}
