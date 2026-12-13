//! Keys pressed in the window: which key they bind to, and where they go.
//!
//! QML hands over Qt's key code, its modifier flags, and which text box (if
//! any) the key was typed into. The key code is turned into the same
//! [`KeyToken`] the iced window produced, so a binding made in either window
//! is the same binding.

use opensynapse_core::types::{KeyToken, Modifier, MouseTarget};
use serde_json::{json, Value};

/// Where a key press landed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyTarget {
    /// The "Type a combo" box: the key becomes the binding.
    Combo,
    /// The name box for a new profile: typing, never a binding.
    NewProfile,
    /// The name box of a profile being renamed: typing, never a binding.
    RenameProfile,
    /// Anywhere else. Only a key being recorded is taken from here.
    Window,
}

impl KeyTarget {
    pub fn from_name(name: &str) -> Self {
        match name {
            "combo" => KeyTarget::Combo,
            "new-profile" => KeyTarget::NewProfile,
            "rename-profile" => KeyTarget::RenameProfile,
            _ => KeyTarget::Window,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyCapture {
    SubmitRecord {
        key: KeyToken,
        modifiers: Vec<Modifier>,
    },
    SetBinding {
        key: KeyToken,
        modifiers: Vec<Modifier>,
    },
    Ignore,
}

pub fn capture_window_key(
    recording: bool,
    combo_focused: bool,
    token: Option<KeyToken>,
    modifiers: Vec<Modifier>,
) -> KeyCapture {
    let Some(key) = token else {
        return KeyCapture::Ignore;
    };
    if recording {
        return KeyCapture::SubmitRecord { key, modifiers };
    }
    if combo_focused {
        return KeyCapture::SetBinding { key, modifiers };
    }
    KeyCapture::Ignore
}

pub fn submit_record_key_params(key: KeyToken, modifiers: &[Modifier]) -> Value {
    json!({ "key": key, "modifiers": modifiers })
}

pub fn submit_record_mouse_params(target: &MouseTarget) -> Value {
    match target {
        MouseTarget::Button { button } => json!({ "button": button }),
        MouseTarget::Scroll { scroll } => json!({ "scroll": scroll }),
    }
}

// Qt's modifier flags (`Qt::KeyboardModifier`).
const QT_SHIFT: u32 = 0x0200_0000;
const QT_CONTROL: u32 = 0x0400_0000;
const QT_ALT: u32 = 0x0800_0000;
const QT_META: u32 = 0x1000_0000;
/// Set on every key of the numeric keypad.
const QT_KEYPAD: u32 = 0x2000_0000;

// Qt's key codes (`Qt::Key`) for the keys that are not plain characters.
pub const QT_KEY_ESCAPE: i32 = 0x0100_0000;
const QT_KEY_TAB: i32 = 0x0100_0001;
const QT_KEY_BACKTAB: i32 = 0x0100_0002;
const QT_KEY_BACKSPACE: i32 = 0x0100_0003;
const QT_KEY_RETURN: i32 = 0x0100_0004;
const QT_KEY_ENTER: i32 = 0x0100_0005;
const QT_KEY_INSERT: i32 = 0x0100_0006;
const QT_KEY_DELETE: i32 = 0x0100_0007;
const QT_KEY_PAUSE: i32 = 0x0100_0008;
const QT_KEY_PRINT: i32 = 0x0100_0009;
const QT_KEY_CLEAR: i32 = 0x0100_000b;
const QT_KEY_HOME: i32 = 0x0100_0010;
const QT_KEY_END: i32 = 0x0100_0011;
const QT_KEY_LEFT: i32 = 0x0100_0012;
const QT_KEY_UP: i32 = 0x0100_0013;
const QT_KEY_RIGHT: i32 = 0x0100_0014;
const QT_KEY_DOWN: i32 = 0x0100_0015;
const QT_KEY_PAGE_UP: i32 = 0x0100_0016;
const QT_KEY_PAGE_DOWN: i32 = 0x0100_0017;
const QT_KEY_CAPS_LOCK: i32 = 0x0100_0024;
const QT_KEY_NUM_LOCK: i32 = 0x0100_0025;
const QT_KEY_SCROLL_LOCK: i32 = 0x0100_0026;
const QT_KEY_F1: i32 = 0x0100_0030;
const QT_KEY_VOLUME_DOWN: i32 = 0x0100_0070;
const QT_KEY_VOLUME_MUTE: i32 = 0x0100_0071;
const QT_KEY_VOLUME_UP: i32 = 0x0100_0072;
const QT_KEY_MEDIA_PLAY: i32 = 0x0100_0080;
const QT_KEY_MEDIA_PREVIOUS: i32 = 0x0100_0082;
const QT_KEY_MEDIA_NEXT: i32 = 0x0100_0083;
const QT_KEY_MEDIA_PAUSE: i32 = 0x0100_0085;
const QT_KEY_MEDIA_TOGGLE: i32 = 0x0100_0086;

const F_KEYS: [KeyToken; 24] = [
    KeyToken::F1,
    KeyToken::F2,
    KeyToken::F3,
    KeyToken::F4,
    KeyToken::F5,
    KeyToken::F6,
    KeyToken::F7,
    KeyToken::F8,
    KeyToken::F9,
    KeyToken::F10,
    KeyToken::F11,
    KeyToken::F12,
    KeyToken::F13,
    KeyToken::F14,
    KeyToken::F15,
    KeyToken::F16,
    KeyToken::F17,
    KeyToken::F18,
    KeyToken::F19,
    KeyToken::F20,
    KeyToken::F21,
    KeyToken::F22,
    KeyToken::F23,
    KeyToken::F24,
];

const LETTERS: [KeyToken; 26] = [
    KeyToken::A,
    KeyToken::B,
    KeyToken::C,
    KeyToken::D,
    KeyToken::E,
    KeyToken::F,
    KeyToken::G,
    KeyToken::H,
    KeyToken::I,
    KeyToken::J,
    KeyToken::K,
    KeyToken::L,
    KeyToken::M,
    KeyToken::N,
    KeyToken::O,
    KeyToken::P,
    KeyToken::Q,
    KeyToken::R,
    KeyToken::S,
    KeyToken::T,
    KeyToken::U,
    KeyToken::V,
    KeyToken::W,
    KeyToken::X,
    KeyToken::Y,
    KeyToken::Z,
];

const DIGITS: [KeyToken; 10] = [
    KeyToken::Num0,
    KeyToken::Num1,
    KeyToken::Num2,
    KeyToken::Num3,
    KeyToken::Num4,
    KeyToken::Num5,
    KeyToken::Num6,
    KeyToken::Num7,
    KeyToken::Num8,
    KeyToken::Num9,
];

const NUMPAD_DIGITS: [KeyToken; 10] = [
    KeyToken::NumPad0,
    KeyToken::NumPad1,
    KeyToken::NumPad2,
    KeyToken::NumPad3,
    KeyToken::NumPad4,
    KeyToken::NumPad5,
    KeyToken::NumPad6,
    KeyToken::NumPad7,
    KeyToken::NumPad8,
    KeyToken::NumPad9,
];

/// The modifiers held, from Qt's flags.
pub fn qt_modifiers(flags: u32) -> Vec<Modifier> {
    let mut out = Vec::new();
    if flags & QT_CONTROL != 0 {
        out.push(Modifier::Ctrl);
    }
    if flags & QT_SHIFT != 0 {
        out.push(Modifier::Shift);
    }
    if flags & QT_ALT != 0 {
        out.push(Modifier::Alt);
    }
    if flags & QT_META != 0 {
        out.push(Modifier::Super);
    }
    out
}

/// A numpad key, which Qt marks with its keypad flag. With Num Lock off the
/// digits arrive as the navigation keys printed under them, so those count
/// as the digit too, the way the physical key did in the iced window.
fn qt_numpad_token(key: i32) -> Option<KeyToken> {
    match key {
        0x30..=0x39 => Some(NUMPAD_DIGITS[(key - 0x30) as usize]),
        QT_KEY_INSERT => Some(KeyToken::NumPad0),
        QT_KEY_END => Some(KeyToken::NumPad1),
        QT_KEY_DOWN => Some(KeyToken::NumPad2),
        QT_KEY_PAGE_DOWN => Some(KeyToken::NumPad3),
        QT_KEY_LEFT => Some(KeyToken::NumPad4),
        QT_KEY_CLEAR => Some(KeyToken::NumPad5),
        QT_KEY_RIGHT => Some(KeyToken::NumPad6),
        QT_KEY_HOME => Some(KeyToken::NumPad7),
        QT_KEY_UP => Some(KeyToken::NumPad8),
        QT_KEY_PAGE_UP => Some(KeyToken::NumPad9),
        QT_KEY_ENTER | QT_KEY_RETURN => Some(KeyToken::NumEnter),
        0x2b => Some(KeyToken::NumPlus),
        0x2d => Some(KeyToken::NumMinus),
        0x2f => Some(KeyToken::NumSlash),
        0x2a => Some(KeyToken::NumStar),
        0x2e | 0x2c | QT_KEY_DELETE => Some(KeyToken::NumDot),
        _ => None,
    }
}

/// The key a Qt key code binds to. Letters follow the user's layout, as
/// Qt reports them; a shifted symbol (`!`) binds to nothing, as it did in
/// the iced window, and so does a lone modifier.
pub fn qt_key_token(key: i32, flags: u32) -> Option<KeyToken> {
    if flags & QT_KEYPAD != 0 {
        if let Some(token) = qt_numpad_token(key) {
            return Some(token);
        }
    }
    match key {
        0x41..=0x5a => Some(LETTERS[(key - 0x41) as usize]),
        0x61..=0x7a => Some(LETTERS[(key - 0x61) as usize]),
        0x30..=0x39 => Some(DIGITS[(key - 0x30) as usize]),
        0x2d => Some(KeyToken::Minus),
        0x3d => Some(KeyToken::Equal),
        0x5b => Some(KeyToken::LeftBrace),
        0x5d => Some(KeyToken::RightBracket),
        0x5c => Some(KeyToken::Backslash),
        0x3b => Some(KeyToken::Semicolon),
        0x27 => Some(KeyToken::Apostrophe),
        0x60 => Some(KeyToken::Grave),
        0x2c => Some(KeyToken::Comma),
        0x2e => Some(KeyToken::Dot),
        0x2f => Some(KeyToken::Slash),
        0x20 => Some(KeyToken::Space),
        QT_KEY_ESCAPE => Some(KeyToken::Escape),
        QT_KEY_TAB | QT_KEY_BACKTAB => Some(KeyToken::Tab),
        QT_KEY_BACKSPACE => Some(KeyToken::Backspace),
        QT_KEY_RETURN | QT_KEY_ENTER => Some(KeyToken::Enter),
        QT_KEY_INSERT => Some(KeyToken::Insert),
        QT_KEY_DELETE => Some(KeyToken::Delete),
        QT_KEY_HOME => Some(KeyToken::Home),
        QT_KEY_END => Some(KeyToken::End),
        QT_KEY_PAGE_UP => Some(KeyToken::PageUp),
        QT_KEY_PAGE_DOWN => Some(KeyToken::PageDown),
        QT_KEY_UP => Some(KeyToken::Up),
        QT_KEY_DOWN => Some(KeyToken::Down),
        QT_KEY_LEFT => Some(KeyToken::Left),
        QT_KEY_RIGHT => Some(KeyToken::Right),
        QT_KEY_CAPS_LOCK => Some(KeyToken::CapsLock),
        QT_KEY_NUM_LOCK => Some(KeyToken::NumLock),
        QT_KEY_SCROLL_LOCK => Some(KeyToken::ScrollLock),
        QT_KEY_PRINT => Some(KeyToken::PrintScreen),
        QT_KEY_PAUSE => Some(KeyToken::Pause),
        QT_KEY_VOLUME_UP => Some(KeyToken::VolumeUp),
        QT_KEY_VOLUME_DOWN => Some(KeyToken::VolumeDown),
        QT_KEY_VOLUME_MUTE => Some(KeyToken::Mute),
        QT_KEY_MEDIA_PLAY | QT_KEY_MEDIA_PAUSE | QT_KEY_MEDIA_TOGGLE => Some(KeyToken::PlayPause),
        QT_KEY_MEDIA_NEXT => Some(KeyToken::NextSong),
        QT_KEY_MEDIA_PREVIOUS => Some(KeyToken::PreviousSong),
        _ if (QT_KEY_F1..QT_KEY_F1 + 24).contains(&key) => Some(F_KEYS[(key - QT_KEY_F1) as usize]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensynapse_core::types::{MouseButton, ScrollDir};

    #[test]
    fn recording_sends_submit_record_not_set_binding() {
        let capture = capture_window_key(true, false, Some(KeyToken::C), vec![Modifier::Ctrl]);
        assert_eq!(
            capture,
            KeyCapture::SubmitRecord {
                key: KeyToken::C,
                modifiers: vec![Modifier::Ctrl],
            }
        );
        assert_eq!(
            submit_record_key_params(KeyToken::C, &[Modifier::Ctrl]),
            json!({"key":"c","modifiers":["ctrl"]})
        );
        assert_eq!(
            capture_window_key(true, true, Some(KeyToken::C), vec![Modifier::Ctrl]),
            KeyCapture::SubmitRecord {
                key: KeyToken::C,
                modifiers: vec![Modifier::Ctrl],
            }
        );
    }

    #[test]
    fn type_a_combo_only_when_field_focused() {
        assert_eq!(
            capture_window_key(false, true, Some(KeyToken::Q), vec![]),
            KeyCapture::SetBinding {
                key: KeyToken::Q,
                modifiers: vec![],
            }
        );
        assert_eq!(
            capture_window_key(false, false, Some(KeyToken::Q), vec![]),
            KeyCapture::Ignore
        );
    }

    #[test]
    fn recording_mouse_uses_submit_record_params() {
        assert_eq!(
            submit_record_mouse_params(&MouseTarget::Button {
                button: MouseButton::Left
            }),
            json!({"button":"left"})
        );
        assert_eq!(
            submit_record_mouse_params(&MouseTarget::Scroll {
                scroll: ScrollDir::Up
            }),
            json!({"scroll":"up"})
        );
    }

    #[test]
    fn qt_keys_bind_like_the_iced_window() {
        assert_eq!(qt_key_token(0x41, 0), Some(KeyToken::A));
        assert_eq!(qt_key_token(0x41, QT_SHIFT), Some(KeyToken::A));
        assert_eq!(qt_key_token(0x31, 0), Some(KeyToken::Num1));
        assert_eq!(qt_key_token(0x31, QT_KEYPAD), Some(KeyToken::NumPad1));
        assert_eq!(qt_key_token(QT_KEY_END, QT_KEYPAD), Some(KeyToken::NumPad1));
        assert_eq!(qt_key_token(QT_KEY_END, 0), Some(KeyToken::End));
        assert_eq!(
            qt_key_token(QT_KEY_ENTER, QT_KEYPAD),
            Some(KeyToken::NumEnter)
        );
        assert_eq!(qt_key_token(QT_KEY_F1 + 12, 0), Some(KeyToken::F13));
        assert_eq!(
            qt_key_token(0x21, QT_SHIFT),
            None,
            "a shifted symbol binds nothing"
        );
        assert_eq!(qt_key_token(0x0100_0020, QT_SHIFT), None, "a lone Shift");
        assert_eq!(qt_key_token(QT_KEY_CAPS_LOCK, 0), Some(KeyToken::CapsLock));
        assert_eq!(
            qt_modifiers(QT_CONTROL | QT_SHIFT | QT_KEYPAD),
            vec![Modifier::Ctrl, Modifier::Shift]
        );
    }

    #[test]
    fn modifier_only_key_is_ignored() {
        assert_eq!(
            capture_window_key(true, false, None, vec![Modifier::Ctrl]),
            KeyCapture::Ignore
        );
    }
}
