use crate::types::{
    Action, DeviceModel, KeyId, KeyToken, Modifier, MouseButton, MouseTarget, ScrollDir,
};

/// The four rows on the face of the pad. `kp20` is not here: it is the thumb
/// key, which sits below the rows on the physical device.
const GRID_ROW_LENGTHS: [usize; 4] = [5, 5, 5, 4];
const GRID_ROW_KEYS: [KeyId; 19] = [
    KeyId::Kp01,
    KeyId::Kp02,
    KeyId::Kp03,
    KeyId::Kp04,
    KeyId::Kp05,
    KeyId::Kp06,
    KeyId::Kp07,
    KeyId::Kp08,
    KeyId::Kp09,
    KeyId::Kp10,
    KeyId::Kp11,
    KeyId::Kp12,
    KeyId::Kp13,
    KeyId::Kp14,
    KeyId::Kp15,
    KeyId::Kp16,
    KeyId::Kp17,
    KeyId::Kp18,
    KeyId::Kp19,
];

/// The Tartarus V2 Pro's face, row by row, left to right, as the keys sit on
/// the pad. Its keys carry the ids of the V2 keys that send the same thing
/// (see `keymap`), so the ids are not in reading order; this table is.
pub const V2_PRO_ROWS: [&[KeyId]; 5] = [
    &[
        KeyId::Kp21,
        KeyId::Kp01,
        KeyId::Kp02,
        KeyId::Kp03,
        KeyId::Kp04,
        KeyId::Kp05,
    ],
    &[
        KeyId::Kp06,
        KeyId::Kp07,
        KeyId::Kp08,
        KeyId::Kp09,
        KeyId::Kp10,
        KeyId::Kp22,
    ],
    &[
        KeyId::Kp11,
        KeyId::Kp12,
        KeyId::Kp13,
        KeyId::Kp14,
        KeyId::Kp15,
        KeyId::Kp23,
    ],
    &[
        KeyId::Kp16,
        KeyId::Kp17,
        KeyId::Kp18,
        KeyId::Kp19,
        KeyId::Kp24,
    ],
    &[KeyId::Kp25, KeyId::Kp26, KeyId::Kp27, KeyId::Kp20],
];

/// Where `id` sits on the V2 Pro's face: `(row, column)`, both from zero.
pub fn v2_pro_grid_position(id: KeyId) -> Option<(usize, usize)> {
    V2_PRO_ROWS.iter().enumerate().find_map(|(row, keys)| {
        keys.iter()
            .position(|candidate| *candidate == id)
            .map(|column| (row, column))
    })
}

/// The 1-based number of `id` counted along the V2 Pro's rows.
pub fn v2_pro_key_number(id: KeyId) -> Option<usize> {
    let (row, column) = v2_pro_grid_position(id)?;
    let before: usize = V2_PRO_ROWS[..row].iter().map(|keys| keys.len()).sum();
    Some(before + column + 1)
}

const POSITION_THUMB_KEY: &str = "thumb key";
const POSITION_THUMBSTICK: &str = "thumbstick";
const POSITION_THUMB_PAD: &str = "thumb pad";
const POSITION_THUMB_BUTTONS: &str = "thumb buttons";
const POSITION_ANALOG: &str = "analog stick";
const POSITION_WHEEL: &str = "wheel";
const POSITION_WHEEL_COLUMN: &str = "wheel column";

/// Keycap labels for the profile-switch actions. Short, because a cap is
/// narrow; the inspector spells out which profile.
const SWITCH_PROFILE_LABEL: &str = "Profile";
const NEXT_PROFILE_LABEL: &str = "Next";

/// The name shown as the inspector heading, for example `Key 07` or
/// `Thumb north`.
pub fn key_display_name(id: KeyId) -> String {
    match id {
        KeyId::Kp01 => String::from("Key 01"),
        KeyId::Kp02 => String::from("Key 02"),
        KeyId::Kp03 => String::from("Key 03"),
        KeyId::Kp04 => String::from("Key 04"),
        KeyId::Kp05 => String::from("Key 05"),
        KeyId::Kp06 => String::from("Key 06"),
        KeyId::Kp07 => String::from("Key 07"),
        KeyId::Kp08 => String::from("Key 08"),
        KeyId::Kp09 => String::from("Key 09"),
        KeyId::Kp10 => String::from("Key 10"),
        KeyId::Kp11 => String::from("Key 11"),
        KeyId::Kp12 => String::from("Key 12"),
        KeyId::Kp13 => String::from("Key 13"),
        KeyId::Kp14 => String::from("Key 14"),
        KeyId::Kp15 => String::from("Key 15"),
        KeyId::Kp16 => String::from("Key 16"),
        KeyId::Kp17 => String::from("Key 17"),
        KeyId::Kp18 => String::from("Key 18"),
        KeyId::Kp19 => String::from("Key 19"),
        KeyId::Kp20 => String::from("Key 20"),
        KeyId::Kp21 => String::from("Key 21"),
        KeyId::Kp22 => String::from("Key 22"),
        KeyId::Kp23 => String::from("Key 23"),
        KeyId::Kp24 => String::from("Key 24"),
        KeyId::Kp25 => String::from("Key 25"),
        KeyId::Kp26 => String::from("Key 26"),
        KeyId::Kp27 => String::from("Key 27"),
        KeyId::StickClick => String::from("Stick click"),
        KeyId::ThumbButton1 => String::from("Thumb button 1"),
        KeyId::ThumbButton2 => String::from("Thumb button 2"),
        KeyId::ThumbButton3 => String::from("Thumb button 3"),
        KeyId::WheelUp => String::from("Wheel up"),
        KeyId::WheelDown => String::from("Wheel down"),
        KeyId::WheelClick => String::from("Wheel click"),
        KeyId::Mode => String::from("Mode"),
        KeyId::ThumbN => String::from("Thumb north"),
        KeyId::ThumbNe => String::from("Thumb north-east"),
        KeyId::ThumbE => String::from("Thumb east"),
        KeyId::ThumbSe => String::from("Thumb south-east"),
        KeyId::ThumbS => String::from("Thumb south"),
        KeyId::ThumbSw => String::from("Thumb south-west"),
        KeyId::ThumbW => String::from("Thumb west"),
        KeyId::ThumbNw => String::from("Thumb north-west"),
        KeyId::AnalogUp => String::from("Analog up"),
        KeyId::AnalogDown => String::from("Analog down"),
        KeyId::AnalogLeft => String::from("Analog left"),
        KeyId::AnalogRight => String::from("Analog right"),
        KeyId::AnalogUpRight => String::from("Analog up-right"),
        KeyId::AnalogDownRight => String::from("Analog down-right"),
        KeyId::AnalogDownLeft => String::from("Analog down-left"),
        KeyId::AnalogUpLeft => String::from("Analog up-left"),
        KeyId::NagaGrid01 => String::from("Grid 1"),
        KeyId::NagaGrid02 => String::from("Grid 2"),
        KeyId::NagaGrid03 => String::from("Grid 3"),
        KeyId::NagaGrid04 => String::from("Grid 4"),
        KeyId::NagaGrid05 => String::from("Grid 5"),
        KeyId::NagaGrid06 => String::from("Grid 6"),
        KeyId::NagaGrid07 => String::from("Grid 7"),
        KeyId::NagaGrid08 => String::from("Grid 8"),
        KeyId::NagaGrid09 => String::from("Grid 9"),
        KeyId::NagaGrid10 => String::from("Grid 10"),
        KeyId::NagaGrid11 => String::from("Grid 11"),
        KeyId::NagaGrid12 => String::from("Grid 12"),
        KeyId::NagaTiltLeft => String::from("Tilt left"),
        KeyId::NagaTiltRight => String::from("Tilt right"),
        KeyId::NagaTopFront => String::from("Top front"),
        KeyId::NagaTopBack => String::from("Top back"),
        KeyId::NagaBottom => String::from("Underside"),
        KeyId::NagaEdgeFront => String::from("Edge front"),
        KeyId::NagaEdgeBack => String::from("Edge back"),
    }
}

/// The inspector heading for `id` on `model`. The V2 Pro numbers its keys
/// along its own rows, so the same id has a different number there.
pub fn key_display_name_for(model: Option<DeviceModel>, id: KeyId) -> String {
    if model == Some(DeviceModel::V2Pro) {
        if let Some(number) = v2_pro_key_number(id) {
            return format!("Key {number:02}");
        }
        if let Some(name) = v2_pro_stick_name(id) {
            return String::from(name);
        }
    }
    if model.is_some_and(DeviceModel::is_orbweaver) {
        match id {
            KeyId::Kp24 => return String::from("Key 20"),
            KeyId::Kp20 => return String::from("Thumb key"),
            _ => {}
        }
    }
    if model == Some(DeviceModel::Pro) {
        if let Some(name) = pro_stick_name(id) {
            return String::from(name);
        }
    }
    key_display_name(id)
}

/// Where `id` sits on `model`, shown under the inspector heading.
pub fn key_position_text_for(model: Option<DeviceModel>, id: KeyId) -> String {
    if model == Some(DeviceModel::V2Pro) {
        if let Some((row, column)) = v2_pro_grid_position(id) {
            return format!("row {} · key {}", row + 1, column + 1);
        }
        if id.is_stick() {
            return String::from(POSITION_THUMBSTICK);
        }
    }
    if model.is_some_and(DeviceModel::is_orbweaver) {
        match id {
            KeyId::Kp24 => return String::from("row 4 · key 5"),
            KeyId::Mode => return String::from("above the thumb pad"),
            _ => {}
        }
    }
    if model == Some(DeviceModel::Pro) && id.is_cardinal_thumb() {
        return String::from(POSITION_THUMBSTICK);
    }
    key_position_text(id)
}

/// `thumb buttons · 1 of 3`, counted from the top.
fn thumb_button_position(id: KeyId) -> String {
    let index = match id {
        KeyId::ThumbButton1 => 1,
        KeyId::ThumbButton2 => 2,
        _ => 3,
    };
    format!("{POSITION_THUMB_BUTTONS} · {index} of 3")
}

fn v2_pro_stick_name(id: KeyId) -> Option<&'static str> {
    match id {
        KeyId::AnalogUp => Some("Stick up"),
        KeyId::AnalogDown => Some("Stick down"),
        KeyId::AnalogLeft => Some("Stick left"),
        KeyId::AnalogRight => Some("Stick right"),
        KeyId::AnalogUpRight => Some("Stick up-right"),
        KeyId::AnalogDownRight => Some("Stick down-right"),
        KeyId::AnalogDownLeft => Some("Stick down-left"),
        KeyId::AnalogUpLeft => Some("Stick up-left"),
        KeyId::StickClick => Some("Stick click"),
        _ => None,
    }
}

fn pro_stick_name(id: KeyId) -> Option<&'static str> {
    match id {
        KeyId::ThumbN => Some("Stick up"),
        KeyId::ThumbS => Some("Stick down"),
        KeyId::ThumbW => Some("Stick left"),
        KeyId::ThumbE => Some("Stick right"),
        _ => None,
    }
}

/// Where the key sits on the device, shown under the inspector heading.
pub fn key_position_text(id: KeyId) -> String {
    if id == KeyId::Kp20 {
        return String::from(POSITION_THUMB_KEY);
    }
    if let Some(index) = GRID_ROW_KEYS.iter().position(|candidate| *candidate == id) {
        let mut remaining = index;
        for (row, length) in GRID_ROW_LENGTHS.iter().enumerate() {
            if remaining < *length {
                return format!("row {} · key {}", row + 1, remaining + 1);
            }
            remaining -= *length;
        }
    }
    if id.is_naga() {
        return String::from(match id {
            KeyId::NagaTiltLeft | KeyId::NagaTiltRight => POSITION_WHEEL,
            KeyId::NagaTopFront | KeyId::NagaTopBack => "behind the wheel",
            KeyId::NagaBottom => "underside",
            KeyId::NagaEdgeFront | KeyId::NagaEdgeBack => "left click edge",
            _ => "thumb grid",
        });
    }
    match id {
        KeyId::WheelUp | KeyId::WheelDown | KeyId::WheelClick => String::from(POSITION_WHEEL),
        KeyId::Mode => String::from(POSITION_WHEEL_COLUMN),
        id if id.is_analog() => String::from(POSITION_ANALOG),
        KeyId::StickClick => String::from(POSITION_THUMBSTICK),
        id if id.is_thumb_button() => thumb_button_position(id),
        id if id.is_v2_pro_only() => v2_pro_grid_position(id)
            .map(|(row, column)| format!("row {} · key {}", row + 1, column + 1))
            .unwrap_or_else(|| String::from(POSITION_THUMB_PAD)),
        _ => String::from(POSITION_THUMB_PAD),
    }
}

pub fn bind_label(action: Option<&Action>) -> String {
    match action {
        None => String::new(),
        Some(Action::Key { key, modifiers }) => key_combo_label(*key, modifiers),
        Some(Action::Macro { .. }) => String::from("Macro"),
        Some(Action::Mouse { target }) => mouse_label(target),
        Some(Action::SwitchProfile { .. }) => String::from(SWITCH_PROFILE_LABEL),
        Some(Action::NextProfile) => String::from(NEXT_PROFILE_LABEL),
        Some(Action::HoldRepeat { inner, .. }) => bind_label(Some(inner)),
        Some(Action::DpiUp) => String::from("DPI+"),
        Some(Action::DpiDown) => String::from("DPI-"),
        Some(Action::DpiCycle) => String::from("DPI ↻"),
        Some(Action::DpiClutch { dpi }) => format!("Clutch {dpi}"),
        Some(Action::ScrollModeToggle) => String::from("Scroll mode"),
    }
}

pub fn profile_row_order(ids: &[String]) -> Vec<String> {
    let mut ordered = Vec::with_capacity(ids.len());
    for shipped in crate::pack::all_shipped_ids() {
        if ids.iter().any(|id| id == shipped) {
            ordered.push(shipped.to_string());
        }
    }
    for id in ids {
        if !crate::pack::is_shipped(id) {
            ordered.push(id.clone());
        }
    }
    ordered
}

fn key_combo_label(key: KeyToken, modifiers: &[Modifier]) -> String {
    let mut parts: Vec<String> = modifiers.iter().map(|m| modifier_label(*m)).collect();
    parts.push(token_label(key));
    parts.join("+")
}

fn modifier_label(modifier: Modifier) -> String {
    match modifier {
        Modifier::Ctrl => String::from("Ctrl"),
        Modifier::Shift => String::from("Shift"),
        Modifier::Alt => String::from("Alt"),
        Modifier::Super => String::from("Super"),
        Modifier::CtrlR => String::from("CtrlR"),
        Modifier::ShiftR => String::from("ShiftR"),
        Modifier::AltR => String::from("AltR"),
        Modifier::SuperR => String::from("SuperR"),
    }
}

fn token_label(key: KeyToken) -> String {
    match key {
        KeyToken::A => String::from("A"),
        KeyToken::B => String::from("B"),
        KeyToken::C => String::from("C"),
        KeyToken::D => String::from("D"),
        KeyToken::E => String::from("E"),
        KeyToken::F => String::from("F"),
        KeyToken::G => String::from("G"),
        KeyToken::H => String::from("H"),
        KeyToken::I => String::from("I"),
        KeyToken::J => String::from("J"),
        KeyToken::K => String::from("K"),
        KeyToken::L => String::from("L"),
        KeyToken::M => String::from("M"),
        KeyToken::N => String::from("N"),
        KeyToken::O => String::from("O"),
        KeyToken::P => String::from("P"),
        KeyToken::Q => String::from("Q"),
        KeyToken::R => String::from("R"),
        KeyToken::S => String::from("S"),
        KeyToken::T => String::from("T"),
        KeyToken::U => String::from("U"),
        KeyToken::V => String::from("V"),
        KeyToken::W => String::from("W"),
        KeyToken::X => String::from("X"),
        KeyToken::Y => String::from("Y"),
        KeyToken::Z => String::from("Z"),
        KeyToken::Num0 => String::from("0"),
        KeyToken::Num1 => String::from("1"),
        KeyToken::Num2 => String::from("2"),
        KeyToken::Num3 => String::from("3"),
        KeyToken::Num4 => String::from("4"),
        KeyToken::Num5 => String::from("5"),
        KeyToken::Num6 => String::from("6"),
        KeyToken::Num7 => String::from("7"),
        KeyToken::Num8 => String::from("8"),
        KeyToken::Num9 => String::from("9"),
        KeyToken::F1 => String::from("F1"),
        KeyToken::F2 => String::from("F2"),
        KeyToken::F3 => String::from("F3"),
        KeyToken::F4 => String::from("F4"),
        KeyToken::F5 => String::from("F5"),
        KeyToken::F6 => String::from("F6"),
        KeyToken::F7 => String::from("F7"),
        KeyToken::F8 => String::from("F8"),
        KeyToken::F9 => String::from("F9"),
        KeyToken::F10 => String::from("F10"),
        KeyToken::F11 => String::from("F11"),
        KeyToken::F12 => String::from("F12"),
        KeyToken::Escape => String::from("Esc"),
        KeyToken::Tab => String::from("Tab"),
        KeyToken::Backspace => String::from("Bksp"),
        KeyToken::Enter => String::from("Enter"),
        KeyToken::Space => String::from("Space"),
        KeyToken::Insert => String::from("Ins"),
        KeyToken::Delete => String::from("Del"),
        KeyToken::Home => String::from("Home"),
        KeyToken::End => String::from("End"),
        KeyToken::PageUp => String::from("PgUp"),
        KeyToken::PageDown => String::from("PgDn"),
        KeyToken::Up => String::from("Up"),
        KeyToken::Down => String::from("Down"),
        KeyToken::Left => String::from("Left"),
        KeyToken::Right => String::from("Right"),
        KeyToken::Minus => String::from("-"),
        KeyToken::Equal => String::from("="),
        KeyToken::LeftBrace => String::from("["),
        KeyToken::RightBracket => String::from("]"),
        KeyToken::Backslash => String::from("\\"),
        KeyToken::Semicolon => String::from(";"),
        KeyToken::Apostrophe => String::from("'"),
        KeyToken::Grave => String::from("`"),
        KeyToken::Comma => String::from(","),
        KeyToken::Dot => String::from("."),
        KeyToken::Slash => String::from("/"),
        KeyToken::CapsLock => String::from("Caps"),
        KeyToken::NumLock => String::from("NumLk"),
        KeyToken::ScrollLock => String::from("ScrLk"),
        KeyToken::PrintScreen => String::from("PrtSc"),
        KeyToken::Pause => String::from("Pause"),
        KeyToken::VolumeUp => String::from("Vol+"),
        KeyToken::VolumeDown => String::from("Vol-"),
        KeyToken::Mute => String::from("Mute"),
        KeyToken::NumPad0 => String::from("Num0"),
        KeyToken::NumPad1 => String::from("Num1"),
        KeyToken::NumPad2 => String::from("Num2"),
        KeyToken::NumPad3 => String::from("Num3"),
        KeyToken::NumPad4 => String::from("Num4"),
        KeyToken::NumPad5 => String::from("Num5"),
        KeyToken::NumPad6 => String::from("Num6"),
        KeyToken::NumPad7 => String::from("Num7"),
        KeyToken::NumPad8 => String::from("Num8"),
        KeyToken::NumPad9 => String::from("Num9"),
        KeyToken::NumEnter => String::from("NumEnt"),
        KeyToken::NumPlus => String::from("Num+"),
        KeyToken::NumMinus => String::from("Num-"),
        KeyToken::NumSlash => String::from("Num/"),
        KeyToken::NumStar => String::from("Num*"),
        KeyToken::NumDot => String::from("Num."),
        KeyToken::LeftShift => String::from("Shift"),
        KeyToken::LeftCtrl => String::from("Ctrl"),
        KeyToken::LeftAlt => String::from("Alt"),
        KeyToken::F13 => String::from("F13"),
        KeyToken::F14 => String::from("F14"),
        KeyToken::F15 => String::from("F15"),
        KeyToken::F16 => String::from("F16"),
        KeyToken::F17 => String::from("F17"),
        KeyToken::F18 => String::from("F18"),
        KeyToken::F19 => String::from("F19"),
        KeyToken::F20 => String::from("F20"),
        KeyToken::F21 => String::from("F21"),
        KeyToken::F22 => String::from("F22"),
        KeyToken::F23 => String::from("F23"),
        KeyToken::F24 => String::from("F24"),
        KeyToken::LeftMeta => String::from("Super"),
        KeyToken::PlayPause => String::from("Play"),
        KeyToken::NextSong => String::from("Next"),
        KeyToken::PreviousSong => String::from("Prev"),
    }
}

fn mouse_label(target: &MouseTarget) -> String {
    match target {
        MouseTarget::Button {
            button: MouseButton::Left,
        } => String::from("M1"),
        MouseTarget::Button {
            button: MouseButton::Right,
        } => String::from("M2"),
        MouseTarget::Button {
            button: MouseButton::Middle,
        } => String::from("M3"),
        MouseTarget::Button {
            button: MouseButton::Back,
        } => String::from("M4"),
        MouseTarget::Button {
            button: MouseButton::Forward,
        } => String::from("M5"),
        MouseTarget::Scroll {
            scroll: ScrollDir::Up,
        } => String::from("Wheel+"),
        MouseTarget::Scroll {
            scroll: ScrollDir::Down,
        } => String::from("Wheel-"),
        MouseTarget::Scroll {
            scroll: ScrollDir::Left,
        } => String::from("Wheel←"),
        MouseTarget::Scroll {
            scroll: ScrollDir::Right,
        } => String::from("Wheel→"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::SHIPPED_IDS;
    use crate::types::{
        Action, Edge, KeyToken, MacroKind, MacroStep, Modifier, MouseButton, MouseTarget,
        ScrollDir, ALL_KEY_TOKENS,
    };

    #[test]
    fn bind_labels() {
        assert_eq!(bind_label(None), "");
        assert_eq!(
            bind_label(Some(&Action::Key {
                key: KeyToken::Q,
                modifiers: vec![]
            })),
            "Q"
        );
        assert_eq!(
            bind_label(Some(&Action::Key {
                key: KeyToken::C,
                modifiers: vec![Modifier::Ctrl]
            })),
            "Ctrl+C"
        );
        assert_eq!(
            bind_label(Some(&Action::Macro {
                steps: vec![MacroStep {
                    kind: MacroKind::Key {
                        key: KeyToken::Num1,
                        modifiers: vec![]
                    },
                    edge: Edge::Tap,
                    delay_ms: 0,
                }],
            })),
            "Macro"
        );
        assert_eq!(
            bind_label(Some(&Action::Mouse {
                target: MouseTarget::Button {
                    button: MouseButton::Left
                }
            })),
            "M1"
        );
        assert_eq!(
            bind_label(Some(&Action::Mouse {
                target: MouseTarget::Scroll {
                    scroll: ScrollDir::Up
                }
            })),
            "Wheel+"
        );
    }

    #[test]
    fn bare_modifier_keys_read_like_the_modifiers_do() {
        for (token, label) in [
            (KeyToken::CapsLock, "Caps"),
            (KeyToken::LeftShift, "Shift"),
            (KeyToken::LeftCtrl, "Ctrl"),
            (KeyToken::LeftAlt, "Alt"),
        ] {
            assert_eq!(
                bind_label(Some(&Action::Key {
                    key: token,
                    modifiers: vec![]
                })),
                label
            );
        }
    }

    #[test]
    fn numpad_keys_read_apart_from_the_main_block() {
        for (token, label) in [
            (KeyToken::NumPad1, "Num1"),
            (KeyToken::NumPad0, "Num0"),
            (KeyToken::NumEnter, "NumEnt"),
            (KeyToken::NumPlus, "Num+"),
            (KeyToken::NumMinus, "Num-"),
            (KeyToken::NumSlash, "Num/"),
            (KeyToken::NumStar, "Num*"),
            (KeyToken::NumDot, "Num."),
        ] {
            assert_eq!(
                bind_label(Some(&Action::Key {
                    key: token,
                    modifiers: vec![]
                })),
                label
            );
        }
        assert_ne!(
            bind_label(Some(&Action::Key {
                key: KeyToken::NumPad1,
                modifiers: vec![]
            })),
            bind_label(Some(&Action::Key {
                key: KeyToken::Num1,
                modifiers: vec![]
            })),
        );
    }

    #[test]
    fn every_key_has_a_short_label_of_its_own() {
        const KEYCAP_LABEL_MAX_CHARS: usize = 6;
        let mut seen = Vec::new();
        for token in ALL_KEY_TOKENS {
            let label = bind_label(Some(&Action::Key {
                key: *token,
                modifiers: vec![],
            }));
            let name = format!("{token:?}");
            // `token_label` has no catch-all arm, so the compiler already
            // forces a label per key. What it cannot check is that the label
            // fits a keycap and names one key only.
            assert!(!label.is_empty(), "{name} has no label");
            assert!(
                label.chars().count() <= KEYCAP_LABEL_MAX_CHARS,
                "{name} reads as {label:?}, too wide for a keycap"
            );
            seen.push((label, name));
        }
        // Only the three bare modifiers share a label with a modifier of the
        // same name, which is what the chips are meant to read like.
        let mut labels: Vec<&str> = seen.iter().map(|(label, _)| label.as_str()).collect();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), seen.len(), "two keys read the same");
    }

    #[test]
    fn lock_and_volume_keys_fit_a_keycap() {
        for (token, label) in [
            (KeyToken::NumLock, "NumLk"),
            (KeyToken::ScrollLock, "ScrLk"),
            (KeyToken::PrintScreen, "PrtSc"),
            (KeyToken::Pause, "Pause"),
            (KeyToken::VolumeUp, "Vol+"),
            (KeyToken::VolumeDown, "Vol-"),
            (KeyToken::Mute, "Mute"),
        ] {
            assert_eq!(
                bind_label(Some(&Action::Key {
                    key: token,
                    modifiers: vec![]
                })),
                label
            );
        }
    }

    #[test]
    fn switch_labels_are_short_enough_for_a_keycap() {
        assert_eq!(
            bind_label(Some(&Action::SwitchProfile {
                profile: "dota-2".into()
            })),
            "Profile"
        );
        assert_eq!(bind_label(Some(&Action::NextProfile)), "Next");
    }

    #[test]
    fn profile_list_order_is_pack_order() {
        let ids = vec!["path-of-exile".into(), "default".into(), "dota-2".into()];
        assert_eq!(
            profile_row_order(&ids),
            vec!["default", "dota-2", "path-of-exile"]
        );
        assert_eq!(SHIPPED_IDS[0], "default");
    }

    #[test]
    fn grid_keys_are_named_and_placed_by_row() {
        assert_eq!(key_display_name(KeyId::Kp01), "Key 01");
        assert_eq!(key_position_text(KeyId::Kp01), "row 1 · key 1");
        assert_eq!(key_display_name(KeyId::Kp07), "Key 07");
        assert_eq!(key_position_text(KeyId::Kp07), "row 2 · key 2");
        assert_eq!(key_display_name(KeyId::Kp15), "Key 15");
        assert_eq!(key_position_text(KeyId::Kp15), "row 3 · key 5");
        assert_eq!(key_display_name(KeyId::Kp19), "Key 19");
        assert_eq!(key_position_text(KeyId::Kp19), "row 4 · key 4");
    }

    #[test]
    fn thumb_key_is_named_as_the_thumb_key_not_row_five() {
        assert_eq!(key_display_name(KeyId::Kp20), "Key 20");
        assert_eq!(key_position_text(KeyId::Kp20), "thumb key");
    }

    #[test]
    fn wheel_and_mode_have_their_own_names() {
        assert_eq!(key_display_name(KeyId::WheelUp), "Wheel up");
        assert_eq!(key_display_name(KeyId::WheelDown), "Wheel down");
        assert_eq!(key_display_name(KeyId::WheelClick), "Wheel click");
        assert_eq!(key_display_name(KeyId::Mode), "Mode");
        assert_eq!(key_position_text(KeyId::WheelUp), "wheel");
        assert_eq!(key_position_text(KeyId::Mode), "wheel column");
    }

    #[test]
    fn thumb_directions_and_analog_are_distinguishable() {
        assert_eq!(key_display_name(KeyId::ThumbN), "Thumb north");
        assert_eq!(key_display_name(KeyId::ThumbSw), "Thumb south-west");
        assert_eq!(key_position_text(KeyId::ThumbN), "thumb pad");
        assert_eq!(key_display_name(KeyId::AnalogLeft), "Analog left");
        assert_eq!(key_position_text(KeyId::AnalogLeft), "analog stick");
    }

    #[test]
    fn every_key_id_has_a_unique_name_and_a_position() {
        let mut names = Vec::with_capacity(KeyId::ALL.len());
        for id in KeyId::ALL {
            let name = key_display_name(id);
            assert!(!name.is_empty(), "name for {id:?}");
            assert!(!key_position_text(id).is_empty(), "position for {id:?}");
            names.push(name);
        }
        let total = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), total, "two keys must not share a display name");
    }

    #[test]
    fn v2_pro_keys_are_numbered_along_its_own_rows() {
        let lengths: Vec<usize> = V2_PRO_ROWS.iter().map(|keys| keys.len()).collect();
        assert_eq!(lengths, vec![6, 6, 6, 5, 4]);
        let pro = Some(DeviceModel::V2Pro);
        assert_eq!(key_display_name_for(pro, KeyId::Kp21), "Key 01");
        assert_eq!(key_position_text_for(pro, KeyId::Kp21), "row 1 · key 1");
        assert_eq!(key_display_name_for(pro, KeyId::Kp01), "Key 02");
        assert_eq!(key_display_name_for(pro, KeyId::Kp22), "Key 12");
        assert_eq!(key_display_name_for(pro, KeyId::Kp20), "Key 27");
        assert_eq!(key_position_text_for(pro, KeyId::Kp20), "row 5 · key 4");
        assert_eq!(key_display_name_for(pro, KeyId::AnalogUp), "Stick up");
        assert_eq!(key_position_text_for(pro, KeyId::StickClick), "thumbstick");
        // Other models keep the names they always had.
        let v2 = Some(DeviceModel::V2);
        assert_eq!(key_display_name_for(v2, KeyId::Kp01), "Key 01");
        assert_eq!(key_position_text_for(v2, KeyId::Kp20), "thumb key");
    }

    #[test]
    fn the_orbweaver_numbers_its_last_face_key_twenty() {
        for model in [DeviceModel::Orbweaver, DeviceModel::OrbweaverChroma] {
            let pad = Some(model);
            assert_eq!(key_display_name_for(pad, KeyId::Kp24), "Key 20");
            assert_eq!(key_position_text_for(pad, KeyId::Kp24), "row 4 · key 5");
            assert_eq!(key_display_name_for(pad, KeyId::Kp20), "Thumb key");
            assert_eq!(key_position_text_for(pad, KeyId::Kp19), "row 4 · key 4");
            assert_eq!(
                key_position_text_for(pad, KeyId::Mode),
                "above the thumb pad"
            );
        }
    }

    #[test]
    fn v2_pro_thumb_buttons_are_named_and_placed() {
        let pro = Some(DeviceModel::V2Pro);
        assert_eq!(
            key_display_name_for(pro, KeyId::ThumbButton2),
            "Thumb button 2"
        );
        assert_eq!(
            key_position_text_for(pro, KeyId::ThumbButton3),
            "thumb buttons · 3 of 3"
        );
    }

    #[test]
    fn every_v2_pro_key_is_on_its_face_once() {
        let mut seen = Vec::new();
        for id in KeyId::ALL {
            let on_face = v2_pro_grid_position(id).is_some();
            let expected =
                DeviceModel::V2Pro.has_key(id) && !id.is_stick() && !id.is_thumb_button();
            assert_eq!(on_face, expected, "{id:?}");
            if on_face {
                seen.push(v2_pro_key_number(id).unwrap());
            }
        }
        seen.sort();
        assert_eq!(seen, (1..=27).collect::<Vec<_>>());
    }

    #[test]
    fn the_row_tables_agree_with_the_twenty_face_keys() {
        assert_eq!(GRID_ROW_LENGTHS.iter().sum::<usize>(), GRID_ROW_KEYS.len());
        assert!(
            !GRID_ROW_KEYS.contains(&KeyId::Kp20),
            "kp20 is the thumb key"
        );
        let face_keys = GRID_ROW_KEYS.len() + 1;
        assert_eq!(face_keys, 20, "the pad has twenty numbered keys");
    }
}
