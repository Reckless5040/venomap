//! The Razer Naga mice.

use super::{Caps, DeviceKind, DeviceSpec, ExtraInput, Family, HidDecoder, NormalModeHint};
use crate::keymap::{KeyMap, NAGA_TILT_LEFT_CODE, NAGA_TILT_RIGHT_CODE};
use crate::types::{DeviceModel, KeyId, Zone};

pub const USB_PID_NAGA_LEFT_HANDED: u16 = 0x008d;

/// Interface 0 is the mouse: motion, clicks and wheel on its evdev node,
/// which is never held, and the tilt bits in byte 0 of its HID report.
const MOUSE_INTERFACE: u8 = 0;
/// Interface 1 carries the buttons behind the wheel and the underside
/// button, interface 2 the thumb grid.
const GRAB_INTERFACES: &[u8] = &[1, 2];

const HID_TILT_LEFT: u8 = 0x40;
const HID_TILT_RIGHT: u8 = 0x20;

pub const LEFT_HANDED_SPEC: DeviceSpec = DeviceSpec {
    model: DeviceModel::NagaLeftHanded,
    pids: &[USB_PID_NAGA_LEFT_HANDED],
    name: "Naga Left-Handed",
    kind: DeviceKind::Mouse,
    family: Family::Naga,
    has_key: KeyId::is_naga,
    keymap: KeyMap::naga_left_handed,
    // Without driver mode the mouse plays its onboard keymap, and the tilt
    // and some grid buttons send nothing at all.
    needs_driver_mode: true,
    extra_input: Some(ExtraInput {
        interface: MOUSE_INTERFACE,
        decoder: tilt_decoder,
    }),
    normal_mode_hint: NormalModeHint::UnknownKey,
    grab_interfaces: Some(GRAB_INTERFACES),
    caps: Caps {
        stick: false,
        dpi_max: Some(20000),
        poll_rates: &[125, 500, 1000],
        zones: &[Zone::Logo, Zone::Scroll, Zone::Grid],
    },
    default_profile: "naga-default",
};

fn tilt_decoder() -> Box<dyn HidDecoder> {
    Box::<TiltDecoder>::default()
}

/// Turns interface 0's reports into tilt edges. Byte 0 holds the button
/// bits; the tilt is two of them, which the kernel's mouse driver drops.
#[derive(Default)]
pub struct TiltDecoder {
    left: bool,
    right: bool,
}

impl HidDecoder for TiltDecoder {
    fn decode(&mut self, report: &[u8]) -> Vec<(u16, i32)> {
        let Some(&bits) = report.first() else {
            return Vec::new();
        };
        let mut edges = Vec::new();
        for (held, mask, code) in [
            (&mut self.left, HID_TILT_LEFT, NAGA_TILT_LEFT_CODE),
            (&mut self.right, HID_TILT_RIGHT, NAGA_TILT_RIGHT_CODE),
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
        let mut d = TiltDecoder::default();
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
            assert!(DeviceModel::NagaLeftHanded.has_key(key));
        }
    }
}
