//! The Razer Naga mice.

use super::{Caps, DeviceKind, DeviceSpec, ExtraInput, Family, HidDecoder, NormalModeHint};
use crate::keymap::{KeyMap, NAGA_TILT_LEFT_CODE, NAGA_TILT_RIGHT_CODE};
use crate::types::{DeviceModel, KeyId, SidePlate, Zone};

pub const USB_PID_NAGA_LEFT_HANDED: u16 = 0x008d;
pub const USB_PID_NAGA_V3_PRO_WIRED: u16 = 0x00e7;
pub const USB_PID_NAGA_V3_PRO_RECEIVER: u16 = 0x00e8;

/// Interface 0 is the mouse: motion, clicks and wheel on its evdev node,
/// which is never held, and the tilt bits in byte 0 of its HID report.
const MOUSE_INTERFACE: u8 = 0;
/// Interface 1 carries the buttons behind the wheel and the underside
/// button, interface 2 the thumb grid.
const GRAB_INTERFACES: &[u8] = &[1, 2];

const HID_TILT_LEFT: u8 = 0x40;
const HID_TILT_RIGHT: u8 = 0x20;
/// The Naga V3 Pro reports a side plate swap on interface 1, as
/// `05 0e <plate>` (see docs/captures/naga-v3-pro-plates.log).
const SIDE_PLATE_INTERFACE: u8 = 1;
const SIDE_PLATE_REPORT: [u8; 2] = [0x05, 0x0e];
/// The Naga V3 Pro has the same two tilt bits the other way round.
const V3_PRO_HID_TILT_LEFT: u8 = 0x20;
const V3_PRO_HID_TILT_RIGHT: u8 = 0x40;

pub const LEFT_HANDED_SPEC: DeviceSpec = DeviceSpec {
    model: DeviceModel::NagaLeftHanded,
    layout_model: DeviceModel::NagaLeftHanded,
    pids: &[USB_PID_NAGA_LEFT_HANDED],
    name: "Naga Left-Handed",
    kind: DeviceKind::Mouse,
    family: Family::Naga,
    has_key: left_handed_has_key,
    keymap: KeyMap::naga_left_handed,
    // Without driver mode the mouse plays its onboard keymap, and the tilt
    // and some grid buttons send nothing at all.
    needs_driver_mode: true,
    extra_input: Some(ExtraInput {
        interface: MOUSE_INTERFACE,
        decoder: tilt_decoder,
    }),
    side_plate_interface: None,
    normal_mode_hint: NormalModeHint::UnknownKey,
    grab_interfaces: Some(GRAB_INTERFACES),
    caps: Caps {
        stick: false,
        dpi_max: Some(20000),
        poll_rates: &[125, 500, 1000],
        zones: &[Zone::Logo, Zone::Scroll, Zone::Grid],
        grid_on_matrix: false,
        scroll_mode: false,
        battery: false,
        effects: super::ALL_EFFECTS,
        single_color: false,
    },
    default_profile: "naga-default",
};

/// The Naga V3 Pro with its 12-button side plate. In driver mode every
/// button reports as a key of its own: the grid on interface 2, the left
/// click's edge and the buttons behind the wheel on interface 1, and the
/// tilt as bits of interface 0's report (see `NAGA_V3_PRO_KEYS`).
pub const V3_PRO_SPEC: DeviceSpec = DeviceSpec {
    model: DeviceModel::NagaV3Pro,
    layout_model: DeviceModel::NagaV3Pro,
    pids: &[USB_PID_NAGA_V3_PRO_WIRED, USB_PID_NAGA_V3_PRO_RECEIVER],
    name: "Naga V3 Pro",
    kind: DeviceKind::Mouse,
    family: Family::Naga,
    has_key: v3_pro_has_key,
    keymap: KeyMap::naga_v3_pro,
    // Without driver mode the edge buttons change DPI, the front button
    // behind the wheel switches scroll mode and the back one sends nothing,
    // all inside the mouse, so none of them can be remapped.
    needs_driver_mode: true,
    extra_input: Some(ExtraInput {
        interface: MOUSE_INTERFACE,
        decoder: v3_pro_tilt_decoder,
    }),
    // The grid sends the same keys in either mode, and the other buttons
    // send nothing in normal mode, so there is nothing to notice it by.
    side_plate_interface: Some(SIDE_PLATE_INTERFACE),
    normal_mode_hint: NormalModeHint::None,
    grab_interfaces: Some(GRAB_INTERFACES),
    caps: Caps {
        stick: false,
        dpi_max: Some(50000),
        poll_rates: &[125, 500, 1000],
        zones: &[Zone::Logo, Zone::Scroll, Zone::Grid],
        grid_on_matrix: true,
        scroll_mode: true,
        battery: true,
        effects: super::ALL_EFFECTS,
        single_color: false,
    },
    default_profile: "naga-v3-pro-default",
};

/// What a side plate report says: `Some(Some(plate))` when a plate went
/// on, `Some(None)` when the plate came off, `None` when the report is
/// about something else.
pub fn side_plate_report(report: &[u8]) -> Option<Option<SidePlate>> {
    if report.len() < 3 || report[..2] != SIDE_PLATE_REPORT {
        return None;
    }
    Some(match report[2] {
        0x01 => Some(SidePlate::Two),
        0x04 => Some(SidePlate::Six),
        0x03 => Some(SidePlate::Twelve),
        _ => None,
    })
}

fn left_handed_has_key(key: KeyId) -> bool {
    key.is_naga() && !key.is_naga_edge()
}

fn v3_pro_has_key(key: KeyId) -> bool {
    key.is_naga() && key != KeyId::NagaBottom
}

fn tilt_decoder() -> Box<dyn HidDecoder> {
    Box::new(TiltDecoder::new(HID_TILT_LEFT, HID_TILT_RIGHT))
}

fn v3_pro_tilt_decoder() -> Box<dyn HidDecoder> {
    Box::new(TiltDecoder::new(
        V3_PRO_HID_TILT_LEFT,
        V3_PRO_HID_TILT_RIGHT,
    ))
}

/// Turns interface 0's reports into tilt edges. Byte 0 holds the button
/// bits; the tilt is two of them, which the kernel's mouse driver drops.
pub struct TiltDecoder {
    left: bool,
    right: bool,
    left_mask: u8,
    right_mask: u8,
}

impl TiltDecoder {
    pub fn new(left_mask: u8, right_mask: u8) -> Self {
        Self {
            left: false,
            right: false,
            left_mask,
            right_mask,
        }
    }
}

impl HidDecoder for TiltDecoder {
    fn decode(&mut self, report: &[u8]) -> Vec<(u16, i32)> {
        let Some(&bits) = report.first() else {
            return Vec::new();
        };
        let mut edges = Vec::new();
        for (held, mask, code) in [
            (&mut self.left, self.left_mask, NAGA_TILT_LEFT_CODE),
            (&mut self.right, self.right_mask, NAGA_TILT_RIGHT_CODE),
        ] {
            let now = bits & mask != 0;
            if now != *held {
                *held = now;
                edges.push((code, i32::from(now)));
            }
        }
        edges
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tilt_bits_become_presses_and_releases() {
        let mut d = TiltDecoder::new(HID_TILT_LEFT, HID_TILT_RIGHT);
        assert_eq!(d.decode(&[0x40, 0, 0, 0]), vec![(NAGA_TILT_LEFT_CODE, 1)]);
        assert!(
            d.decode(&[0x41, 0, 0, 0]).is_empty(),
            "a click is not a tilt"
        );
        assert_eq!(d.decode(&[0x01, 0, 0, 0]), vec![(NAGA_TILT_LEFT_CODE, 0)]);
        assert_eq!(d.decode(&[0x20]), vec![(NAGA_TILT_RIGHT_CODE, 1)]);
        assert_eq!(d.decode(&[0x00]), vec![(NAGA_TILT_RIGHT_CODE, 0)]);
        assert!(d.decode(&[]).is_empty());
    }

    #[test]
    fn the_grid_and_top_buttons_resolve_from_their_driver_mode_codes() {
        let map = KeyMap::naga_left_handed();
        assert_eq!(map.get(1, 2, 1), Some(KeyId::NagaGrid01));
        assert_eq!(map.get(1, 13, 1), Some(KeyId::NagaGrid12));
        assert_eq!(map.get(1, 183, 1), Some(KeyId::NagaTopFront));
        assert_eq!(map.get(1, 184, 1), Some(KeyId::NagaTopBack));
        assert_eq!(map.get(1, 105, 1), Some(KeyId::NagaBottom));
        assert_eq!(map.get(1, 14, 1), None, "normal-mode Backspace is unknown");
    }

    #[test]
    fn the_tartarus_has_none_of_the_naga_keys() {
        for key in KeyId::ALL.into_iter().filter(|key| key.is_naga()) {
            for model in DeviceModel::TARTARUS {
                assert!(!model.has_key(key), "{model:?} {key:?}");
            }
            assert_eq!(
                DeviceModel::NagaLeftHanded.has_key(key),
                !key.is_naga_edge()
            );
            assert_eq!(
                DeviceModel::NagaV3Pro.has_key(key),
                key != KeyId::NagaBottom
            );
        }
    }

    #[test]
    fn side_plate_swaps_are_read_from_their_report() {
        // Recorded: off, then the six, the two and the twelve going on.
        let report = |plate: u8| {
            let mut r = [0u8; 16];
            r[..3].copy_from_slice(&[0x05, 0x0e, plate]);
            r
        };
        assert_eq!(side_plate_report(&report(0x00)), Some(None));
        assert_eq!(side_plate_report(&report(0x04)), Some(Some(SidePlate::Six)));
        assert_eq!(side_plate_report(&report(0x01)), Some(Some(SidePlate::Two)));
        assert_eq!(
            side_plate_report(&report(0x03)),
            Some(Some(SidePlate::Twelve))
        );
        // A DPI change report, and a driver-mode key report, are not swaps.
        assert_eq!(side_plate_report(&[0x05, 0x02, 0x0c, 0x80]), None);
        assert_eq!(side_plate_report(&[0x01, 0x00, 0x68]), None);
        assert_eq!(side_plate_report(&[0x05]), None);
    }

    #[test]
    fn each_plate_has_its_own_grid_keys() {
        assert!(SidePlate::Twelve.has(KeyId::NagaGrid12));
        assert!(SidePlate::Six.has(KeyId::NagaGrid06));
        assert!(!SidePlate::Six.has(KeyId::NagaGrid07));
        assert!(!SidePlate::Two.has(KeyId::NagaGrid01));
        // The other buttons stay whatever the plate.
        for plate in SidePlate::ALL {
            assert!(plate.has(KeyId::NagaEdgeFront));
            assert!(plate.has(KeyId::NagaTiltLeft));
        }
    }

    #[test]
    fn the_v3_pro_tilt_bits_are_the_other_way_round() {
        let mut d = TiltDecoder::new(V3_PRO_HID_TILT_LEFT, V3_PRO_HID_TILT_RIGHT);
        // Recorded: 0x20 while tilting left, 0x40 while tilting right.
        assert_eq!(d.decode(&[0x20, 0, 0, 0]), vec![(NAGA_TILT_LEFT_CODE, 1)]);
        assert_eq!(d.decode(&[0x00]), vec![(NAGA_TILT_LEFT_CODE, 0)]);
        assert_eq!(d.decode(&[0x40]), vec![(NAGA_TILT_RIGHT_CODE, 1)]);
        assert_eq!(
            d.decode(&[0x41]),
            vec![],
            "a left click alongside changes nothing"
        );
        assert_eq!(d.decode(&[0x00]), vec![(NAGA_TILT_RIGHT_CODE, 0)]);
    }

    #[test]
    fn the_v3_pro_buttons_resolve_from_their_recorded_codes() {
        let map = KeyMap::naga_v3_pro();
        assert_eq!(map.get(1, 2, 1), Some(KeyId::NagaGrid01));
        assert_eq!(map.get(1, 13, 1), Some(KeyId::NagaGrid12));
        assert_eq!(map.get(1, 183, 1), Some(KeyId::NagaEdgeFront));
        assert_eq!(map.get(1, 184, 1), Some(KeyId::NagaEdgeBack));
        assert_eq!(map.get(1, 98, 1), Some(KeyId::NagaTopFront));
        assert_eq!(map.get(1, 188, 1), Some(KeyId::NagaTopBack));
        // The F15 and F16 the tilt sends come on the pointer's node, which
        // is not held, so the map does not need them.
        assert_eq!(map.get(1, 185, 1), None);
    }
}
