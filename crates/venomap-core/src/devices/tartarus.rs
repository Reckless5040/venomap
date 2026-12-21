//! The Razer Tartarus keypads: V2, Pro and V2 Pro.

use super::{Caps, DeviceKind, DeviceSpec, ExtraInput, Family, HidDecoder, NormalModeHint};
use crate::constants::{USB_PID_TARTARUS_PRO, USB_PID_TARTARUS_V2, USB_PID_TARTARUS_V2_PRO};
use crate::keymap::{v2_pro_thumb_code_from_vendor, KeyMap, V2_PRO_THUMB_REPORT_ID};
use crate::types::{DeviceModel, KeyId};
use std::collections::BTreeSet;

/// The V2 Pro's interface 1 carries the thumb button reports in driver mode.
const V2_PRO_THUMB_INTERFACE: u8 = 1;
/// The V2 Pro's boot keyboard: keys arrive here only in normal mode.
const V2_PRO_BOOT_KEYBOARD_INTERFACE: u8 = 2;

pub const V2_SPEC: DeviceSpec = DeviceSpec {
    model: DeviceModel::V2,
    layout_model: DeviceModel::V2,
    pids: &[USB_PID_TARTARUS_V2],
    name: "Tartarus V2",
    kind: DeviceKind::Keypad,
    family: Family::Tartarus,
    has_key: v2_and_pro_has_key,
    keymap: KeyMap::v2_and_pro,
    needs_driver_mode: false,
    extra_input: None,
    side_plate_interface: None,
    normal_mode_hint: NormalModeHint::None,
    grab_interfaces: None,
    caps: Caps::KEYPAD,
    default_profile: "default",
};

pub const PRO_SPEC: DeviceSpec = DeviceSpec {
    model: DeviceModel::Pro,
    layout_model: DeviceModel::Pro,
    pids: &[USB_PID_TARTARUS_PRO],
    name: "Tartarus Pro",
    ..V2_SPEC
};

pub const V2_PRO_SPEC: DeviceSpec = DeviceSpec {
    model: DeviceModel::V2Pro,
    layout_model: DeviceModel::V2Pro,
    pids: &[USB_PID_TARTARUS_V2_PRO],
    name: "Tartarus V2 Pro",
    kind: DeviceKind::Keypad,
    family: Family::Tartarus,
    has_key: v2_pro_has_key,
    keymap: KeyMap::v2_pro,
    needs_driver_mode: true,
    extra_input: Some(ExtraInput {
        interface: V2_PRO_THUMB_INTERFACE,
        decoder: thumb_decoder,
    }),
    side_plate_interface: None,
    normal_mode_hint: NormalModeHint::KeysOnInterface(V2_PRO_BOOT_KEYBOARD_INTERFACE),
    grab_interfaces: None,
    caps: Caps {
        stick: true,
        ..Caps::KEYPAD
    },
    default_profile: "default",
};

// The V2's thumb pad and the Pro's stick both send four plain directions and
// no diagonals.
fn v2_and_pro_has_key(key: KeyId) -> bool {
    !key.is_naga()
        && !key.is_analog()
        && !key.is_v2_pro_only()
        && (!key.is_thumb() || key.is_cardinal_thumb())
}

fn v2_pro_has_key(key: KeyId) -> bool {
    !key.is_naga()
        && !key.is_thumb()
        && !matches!(
            key,
            KeyId::WheelUp | KeyId::WheelDown | KeyId::WheelClick | KeyId::Mode
        )
}

fn thumb_decoder() -> Box<dyn HidDecoder> {
    Box::<ThumbDecoder>::default()
}

/// The V2 Pro's three thumb buttons, read from interface 1 in driver mode.
#[derive(Default)]
pub struct ThumbDecoder {
    held: BTreeSet<u8>,
}

impl HidDecoder for ThumbDecoder {
    fn decode(&mut self, report: &[u8]) -> Vec<(u16, i32)> {
        decode_thumb_report(&mut self.held, report)
    }
}

/// Turns one interface 1 report into thumb button edges, as
/// `(code, value)` pairs: releases first, then presses. `held` is the set of
/// vendor codes held after the previous report, and is updated. Reports that
/// are not the thumb report (the analog key depth reports, for one) change
/// nothing.
pub fn decode_thumb_report(held: &mut BTreeSet<u8>, report: &[u8]) -> Vec<(u16, i32)> {
    if report.first() != Some(&V2_PRO_THUMB_REPORT_ID) {
        return Vec::new();
    }
    let now: BTreeSet<u8> = report[1..]
        .iter()
        .copied()
        .filter(|vendor| v2_pro_thumb_code_from_vendor(*vendor).is_some())
        .collect();
    let mut edges = Vec::new();
    for vendor in held.difference(&now) {
        if let Some(code) = v2_pro_thumb_code_from_vendor(*vendor) {
            edges.push((code, 0));
        }
    }
    for vendor in now.difference(held) {
        if let Some(code) = v2_pro_thumb_code_from_vendor(*vendor) {
            edges.push((code, 1));
        }
    }
    *held = now;
    edges
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::{
        V2_PRO_THUMB_BUTTON_1_CODE, V2_PRO_THUMB_BUTTON_2_CODE, V2_PRO_THUMB_BUTTON_3_CODE,
    };

    fn report(codes: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; 48];
        out[0] = 0x04;
        out[1..=codes.len()].copy_from_slice(codes);
        out
    }

    #[test]
    fn captured_presses_and_releases_decode() {
        let mut held = BTreeSet::new();
        // Recorded from a real V2 Pro in driver mode: thumb 1, 2, 3 in turn.
        assert_eq!(
            decode_thumb_report(&mut held, &report(&[0x01])),
            vec![(V2_PRO_THUMB_BUTTON_1_CODE, 1)]
        );
        assert_eq!(
            decode_thumb_report(&mut held, &report(&[])),
            vec![(V2_PRO_THUMB_BUTTON_1_CODE, 0)]
        );
        assert_eq!(
            decode_thumb_report(&mut held, &report(&[0x67])),
            vec![(V2_PRO_THUMB_BUTTON_2_CODE, 1)]
        );
        assert_eq!(
            decode_thumb_report(&mut held, &report(&[0x68])),
            vec![
                (V2_PRO_THUMB_BUTTON_2_CODE, 0),
                (V2_PRO_THUMB_BUTTON_3_CODE, 1)
            ]
        );
    }

    #[test]
    fn two_buttons_held_together_release_one_at_a_time() {
        let mut held = BTreeSet::new();
        decode_thumb_report(&mut held, &report(&[0x67]));
        assert_eq!(
            decode_thumb_report(&mut held, &report(&[0x67, 0x68])),
            vec![(V2_PRO_THUMB_BUTTON_3_CODE, 1)]
        );
        assert_eq!(
            decode_thumb_report(&mut held, &report(&[0x68])),
            vec![(V2_PRO_THUMB_BUTTON_2_CODE, 0)]
        );
    }

    #[test]
    fn other_reports_and_unknown_codes_are_ignored() {
        let mut held = BTreeSet::new();
        // An analog key depth report and a keyboard report, as captured.
        let mut depth = vec![0u8; 48];
        depth[..4].copy_from_slice(&[0x0b, 0x1f, 0x0a, 0x78]);
        assert!(decode_thumb_report(&mut held, &depth).is_empty());
        let mut keys = vec![0u8; 48];
        keys[..3].copy_from_slice(&[0x01, 0x00, 0x10]);
        assert!(decode_thumb_report(&mut held, &keys).is_empty());
        assert!(decode_thumb_report(&mut held, &report(&[0x55])).is_empty());
        assert!(held.is_empty());
    }
}
