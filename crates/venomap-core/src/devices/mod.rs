//! Every device Venomap supports, described in one place.
//!
//! Adding a device means: a `DeviceModel` variant, its `KeyId`s, a key map
//! (which evdev code each key sends), and a [`DeviceSpec`] in [`spec`]. A
//! device whose keys only arrive on a hidraw node also gets a
//! [`HidDecoder`]. The daemon, the validator and the window read the spec;
//! none of them names a model.

pub mod naga;
pub mod orbweaver;
pub mod pro_click;
pub mod tartarus;

use crate::constants::USB_VID_RAZER;
use crate::keymap::KeyMap;
use crate::types::{DeviceModel, KeyId, LightingEffect, Zone};

/// What the device is, which decides how the window draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    Keypad,
    Mouse,
}

/// Devices that share a key layout family. Shipped game profiles are made
/// for one family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Tartarus,
    Naga,
    ProClick,
    Orbweaver,
}

/// How the daemon notices that a device in driver mode fell back to normal
/// mode (a USB reset, a resume), so it can set driver mode again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalModeHint {
    /// No way to tell, or no driver mode.
    None,
    /// Keys arrive on this interface only in normal mode.
    KeysOnInterface(u8),
    /// In normal mode the device sends codes its key map does not list.
    UnknownKey,
}

/// Turns the raw reports of one hidraw node into key edges, as
/// `(evdev code, value)` pairs, for keys the device does not send through
/// evdev. The codes are the ones the device's key map lists.
pub trait HidDecoder: Send {
    fn decode(&mut self, report: &[u8]) -> Vec<(u16, i32)>;
}

/// A hidraw node the daemon reads next to the evdev nodes.
#[derive(Clone, Copy)]
pub struct ExtraInput {
    /// The USB interface whose hidraw node carries the reports.
    pub interface: u8,
    pub decoder: fn() -> Box<dyn HidDecoder>,
}

impl std::fmt::Debug for ExtraInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExtraInput")
            .field("interface", &self.interface)
            .finish_non_exhaustive()
    }
}

/// Every lighting effect, in the order the window lists them.
pub const ALL_EFFECTS: &[LightingEffect] = &[
    LightingEffect::Static,
    LightingEffect::Wave,
    LightingEffect::Spectrum,
    LightingEffect::Breath,
    LightingEffect::Reactive,
    LightingEffect::Starlight,
    LightingEffect::None,
];

/// What a device can do beyond sending keys.
#[derive(Debug, Clone, Copy)]
pub struct Caps {
    /// A thumbstick that reports as a gamepad stick.
    pub stick: bool,
    /// The highest DPI, for a device whose DPI can be set.
    pub dpi_max: Option<u16>,
    /// The polling rates the device takes, in Hz. Empty: not settable.
    pub poll_rates: &'static [u16],
    /// The zones the device is lit in. Empty: lit as a whole.
    pub zones: &'static [Zone],
    /// Whether OpenRazer lights the `Grid` zone through the device's own
    /// lighting matrix (the Naga V2 and V3 Pro) rather than a "right side"
    /// zone of its own (the Naga Left-Handed).
    pub grid_on_matrix: bool,
    /// Whether the scroll wheel switches between tactile and free spin
    /// through OpenRazer.
    pub scroll_mode: bool,
    /// Whether the device runs on a battery OpenRazer can read.
    pub battery: bool,
    /// The lighting effects the window offers for the device.
    pub effects: &'static [LightingEffect],
    /// Whether the backlight has one fixed colour.
    pub single_color: bool,
}

impl Caps {
    pub const KEYPAD: Caps = Caps {
        stick: false,
        dpi_max: None,
        poll_rates: &[],
        zones: &[],
        grid_on_matrix: false,
        scroll_mode: false,
        battery: false,
        effects: ALL_EFFECTS,
        single_color: false,
    };

    /// `effect` if the device has it, otherwise a steady light, so a profile
    /// made for another device still lights this one.
    pub fn nearest_effect(&self, effect: LightingEffect) -> LightingEffect {
        if self.effects.contains(&effect) {
            effect
        } else {
            LightingEffect::Static
        }
    }

    /// The zones in the order they must be lit. A grid on the lighting
    /// matrix goes first: OpenRazer's matrix effects on these mice paint
    /// every LED, logo and wheel included, so the logo and wheel are lit
    /// after it to keep their own colours.
    pub fn lighting_order(&self) -> impl Iterator<Item = Zone> + '_ {
        let matrix_first = self.grid_on_matrix;
        let first = self
            .zones
            .iter()
            .copied()
            .filter(move |zone| matrix_first && *zone == Zone::Grid);
        let rest = self
            .zones
            .iter()
            .copied()
            .filter(move |zone| !(matrix_first && *zone == Zone::Grid));
        first.chain(rest)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DeviceSpec {
    pub model: DeviceModel,
    /// The model whose own layout in a profile this one uses: itself, or
    /// the pad it shares every key with.
    pub layout_model: DeviceModel,
    /// The USB product ids the device comes as, such as wired and through
    /// a wireless receiver. The first is the one named when the device is
    /// not plugged in.
    pub pids: &'static [u16],
    pub name: &'static str,
    pub kind: DeviceKind,
    pub family: Family,
    /// Whether the device physically has a key.
    pub has_key: fn(KeyId) -> bool,
    pub keymap: fn() -> KeyMap,
    /// Needs OpenRazer's driver mode (`device_mode` `03 00`) while the
    /// daemon holds it, for keys that only report that way.
    pub needs_driver_mode: bool,
    pub extra_input: Option<ExtraInput>,
    /// The USB interface whose hidraw node reports side plate swaps, on a
    /// mouse with swappable side plates.
    pub side_plate_interface: Option<u8>,
    pub normal_mode_hint: NormalModeHint,
    /// The USB interfaces whose evdev nodes the daemon holds. `None` holds
    /// every node the device has. An empty list holds nothing: the daemon
    /// only notices the device come and go, for lighting and performance.
    pub grab_interfaces: Option<&'static [u8]>,
    pub caps: Caps,
    /// The shipped profile a device falls back to: with nothing applied yet,
    /// and after its active profile is deleted.
    pub default_profile: &'static str,
}

/// Every supported device.
pub fn all() -> &'static [DeviceSpec] {
    &REGISTRY
}

static REGISTRY: [DeviceSpec; 8] = [
    tartarus::V2_SPEC,
    tartarus::PRO_SPEC,
    tartarus::V2_PRO_SPEC,
    naga::LEFT_HANDED_SPEC,
    naga::V3_PRO_SPEC,
    pro_click::V2_SPEC,
    orbweaver::SPEC,
    orbweaver::CHROMA_SPEC,
];

pub fn spec(model: DeviceModel) -> &'static DeviceSpec {
    REGISTRY
        .iter()
        .find(|spec| spec.model == model)
        .expect("every DeviceModel has a spec")
}

pub fn from_usb(vid: u16, pid: u16) -> Option<&'static DeviceSpec> {
    if vid != USB_VID_RAZER {
        return None;
    }
    REGISTRY.iter().find(|spec| spec.pids.contains(&pid))
}

impl DeviceSpec {
    /// Whether the daemon holds none of the device's input nodes.
    pub fn holds_nothing(&self) -> bool {
        self.grab_interfaces.is_some_and(<[u8]>::is_empty)
    }

    /// Whether the device has any key to remap.
    pub fn has_keys(&self) -> bool {
        KeyId::ALL.into_iter().any(self.has_key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_model_has_exactly_one_spec_with_unique_pids() {
        for model in DeviceModel::ALL {
            assert_eq!(REGISTRY.iter().filter(|s| s.model == model).count(), 1);
        }
        for spec in &REGISTRY {
            assert!(!spec.pids.is_empty(), "{:?}", spec.model);
            for pid in spec.pids {
                let owners = REGISTRY.iter().filter(|s| s.pids.contains(pid)).count();
                assert_eq!(owners, 1, "{pid:04x}");
                assert_eq!(
                    from_usb(USB_VID_RAZER, *pid).map(|s| s.model),
                    Some(spec.model)
                );
            }
        }
        assert_eq!(REGISTRY.len(), DeviceModel::ALL.len());
    }

    #[test]
    fn a_grid_on_the_matrix_is_lit_before_the_logo_and_wheel() {
        let v3_pro: Vec<Zone> = spec(DeviceModel::NagaV3Pro).caps.lighting_order().collect();
        assert_eq!(v3_pro, [Zone::Grid, Zone::Logo, Zone::Scroll]);
    }

    #[test]
    fn zones_with_their_own_interfaces_keep_their_listed_order() {
        let caps = spec(DeviceModel::NagaLeftHanded).caps;
        assert!(!caps.grid_on_matrix);
        let order: Vec<Zone> = caps.lighting_order().collect();
        assert_eq!(order, caps.zones);
        assert_eq!(Caps::KEYPAD.lighting_order().count(), 0);
    }

    #[test]
    fn every_key_a_map_sends_is_a_key_the_device_has() {
        for spec in &REGISTRY {
            let map = (spec.keymap)();
            for key in KeyId::ALL {
                if map.contains(key) {
                    assert!((spec.has_key)(key), "{:?} {key:?}", spec.model);
                }
            }
        }
    }
}
