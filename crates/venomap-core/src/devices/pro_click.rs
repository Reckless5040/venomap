//! The Razer Pro Click mice.
//!
//! Venomap sets the Pro Click V2's DPI, polling rate and lighting
//! through OpenRazer and holds none of its input nodes. Its side buttons
//! report on the same node as pointer motion, so remapping them would mean
//! passing motion on through a virtual mouse.

use super::{Caps, DeviceKind, DeviceSpec, Family, NormalModeHint};
use crate::constants::{USB_PID_PRO_CLICK_V2_RECEIVER, USB_PID_PRO_CLICK_V2_WIRED};
use crate::keymap::KeyMap;
use crate::types::{DeviceModel, KeyId};

pub const V2_SPEC: DeviceSpec = DeviceSpec {
    model: DeviceModel::ProClickV2,
    layout_model: DeviceModel::ProClickV2,
    pids: &[USB_PID_PRO_CLICK_V2_WIRED, USB_PID_PRO_CLICK_V2_RECEIVER],
    name: "Pro Click V2",
    kind: DeviceKind::Mouse,
    family: Family::ProClick,
    has_key: no_keys,
    keymap: KeyMap::empty,
    needs_driver_mode: false,
    extra_input: None,
    side_plate_interface: None,
    normal_mode_hint: NormalModeHint::None,
    grab_interfaces: Some(&[]),
    // OpenRazer's RazerProClickV2Wired / Wireless. The mouse is lit as one
    // zone.
    caps: Caps {
        stick: false,
        dpi_max: Some(30000),
        poll_rates: &[125, 250, 500, 1000],
        zones: &[],
        grid_on_matrix: false,
        scroll_mode: false,
        battery: true,
        effects: super::ALL_EFFECTS,
        single_color: false,
    },
    default_profile: "pro-click-v2-default",
};

fn no_keys(_key: KeyId) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::USB_VID_RAZER;
    use crate::devices::from_usb;

    #[test]
    fn wired_and_receiver_are_the_same_model() {
        for pid in [0x00d0, 0x00d1] {
            assert_eq!(
                from_usb(USB_VID_RAZER, pid).map(|spec| spec.model),
                Some(DeviceModel::ProClickV2)
            );
        }
        assert_eq!(DeviceModel::ProClickV2.usb_pid(), 0x00d0);
    }

    #[test]
    fn holds_nothing_and_has_no_keys() {
        assert!(V2_SPEC.holds_nothing());
        assert!(!V2_SPEC.has_keys());
        let map = KeyMap::for_model(DeviceModel::ProClickV2);
        assert!(KeyId::ALL.into_iter().all(|key| !map.contains(key)));
    }
}
