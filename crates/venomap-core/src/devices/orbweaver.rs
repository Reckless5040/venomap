//! The Razer Orbweaver keypads: the original, with a one-colour backlight,
//! and the Chroma.

use super::{Caps, DeviceKind, DeviceSpec, Family, NormalModeHint};
use crate::constants::{USB_PID_ORBWEAVER, USB_PID_ORBWEAVER_CHROMA};
use crate::keymap::KeyMap;
use crate::types::{DeviceModel, KeyId, LightingEffect};

/// What OpenRazer can set on the original. Its "pulsate" is breath here.
const EFFECTS: &[LightingEffect] = &[
    LightingEffect::Static,
    LightingEffect::Breath,
    LightingEffect::None,
];

/// What OpenRazer can set on the Chroma.
const CHROMA_EFFECTS: &[LightingEffect] = &[
    LightingEffect::Static,
    LightingEffect::Wave,
    LightingEffect::Spectrum,
    LightingEffect::Breath,
    LightingEffect::None,
];

pub const SPEC: DeviceSpec = DeviceSpec {
    model: DeviceModel::Orbweaver,
    layout_model: DeviceModel::Orbweaver,
    pids: &[USB_PID_ORBWEAVER],
    name: "Orbweaver",
    kind: DeviceKind::Keypad,
    family: Family::Orbweaver,
    has_key,
    keymap: KeyMap::orbweaver,
    needs_driver_mode: false,
    extra_input: None,
    side_plate_interface: None,
    normal_mode_hint: NormalModeHint::None,
    grab_interfaces: None,
    caps: Caps {
        effects: EFFECTS,
        single_color: true,
        ..Caps::KEYPAD
    },
    default_profile: "default",
};

pub const CHROMA_SPEC: DeviceSpec = DeviceSpec {
    model: DeviceModel::OrbweaverChroma,
    pids: &[USB_PID_ORBWEAVER_CHROMA],
    name: "Orbweaver Chroma",
    caps: Caps {
        effects: CHROMA_EFFECTS,
        ..Caps::KEYPAD
    },
    ..SPEC
};

fn has_key(key: KeyId) -> bool {
    KeyMap::orbweaver().contains(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pad_has_twenty_face_keys_a_thumb_key_a_mode_button_and_four_directions() {
        for model in [DeviceModel::Orbweaver, DeviceModel::OrbweaverChroma] {
            let keys = KeyId::ALL.into_iter().filter(|key| model.has_key(*key));
            assert_eq!(keys.count(), 26, "{model:?}");
            assert!(!model.has_key(KeyId::WheelUp));
            assert!(!model.has_key(KeyId::ThumbNe));
        }
    }

    #[test]
    fn an_effect_the_pad_lacks_shows_as_static() {
        let original = SPEC.caps;
        assert_eq!(
            original.nearest_effect(LightingEffect::Wave),
            LightingEffect::Static
        );
        assert_eq!(
            original.nearest_effect(LightingEffect::Breath),
            LightingEffect::Breath
        );
        assert_eq!(
            original.nearest_effect(LightingEffect::None),
            LightingEffect::None
        );
        let chroma = CHROMA_SPEC.caps;
        assert_eq!(
            chroma.nearest_effect(LightingEffect::Wave),
            LightingEffect::Wave
        );
        assert_eq!(
            chroma.nearest_effect(LightingEffect::Reactive),
            LightingEffect::Static
        );
        assert!(original.single_color && !chroma.single_color);
    }
}
