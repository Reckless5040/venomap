use crate::error::ErrorCode;
use crate::types::{Lighting, Zone};

/// Lighting and the other device settings OpenRazer carries. Every method
/// past `apply` has a default for a client that cannot do it.
pub trait LightingClient {
    fn apply(&mut self, lighting: &Lighting) -> Result<(), ErrorCode>;
    fn available(&self) -> bool;

    /// Lights one zone of a device lit in zones.
    fn apply_zone(&mut self, zone: Zone, lighting: &Lighting) -> Result<(), ErrorCode> {
        let _ = (zone, lighting);
        Err(ErrorCode::Lighting)
    }

    fn set_dpi(&mut self, dpi: u16) -> Result<(), ErrorCode> {
        let _ = dpi;
        Err(ErrorCode::Lighting)
    }

    fn set_poll_rate(&mut self, hz: u16) -> Result<(), ErrorCode> {
        let _ = hz;
        Err(ErrorCode::Lighting)
    }

    /// Switches the scroll wheel between tactile and free spin.
    fn toggle_scroll_mode(&mut self) -> Result<(), ErrorCode> {
        Err(ErrorCode::Lighting)
    }

    /// Whether OpenRazer copies an effect set on one device to all of them,
    /// or `None` when there is no OpenRazer to ask.
    fn lighting_sync(&self) -> Option<bool> {
        None
    }

    /// Turns that copying on or off, for every device, now and after
    /// OpenRazer restarts.
    fn set_lighting_sync(&mut self, on: bool) -> Result<(), ErrorCode> {
        let _ = on;
        Err(ErrorCode::Lighting)
    }
}

pub struct NullLighting;

#[derive(Debug, Clone, Default)]
pub struct RecordingLighting {
    pub available: bool,
    pub last: Option<Lighting>,
    /// How many times the scroll mode was toggled while available.
    pub scroll_mode_toggles: u32,
    /// The last DPI and polling rate set while available.
    pub dpi: Option<u16>,
    pub poll_hz: Option<u16>,
}

pub struct LightingChain<P, F> {
    primary: P,
    fallback: F,
}

impl<P, F> LightingChain<P, F> {
    pub fn new(primary: P, fallback: F) -> Self {
        Self { primary, fallback }
    }

    pub fn primary(&mut self) -> &mut P {
        &mut self.primary
    }

    pub fn fallback(&mut self) -> &mut F {
        &mut self.fallback
    }
}

impl<P: LightingClient, F: LightingClient> LightingClient for LightingChain<P, F> {
    fn apply(&mut self, lighting: &Lighting) -> Result<(), ErrorCode> {
        if self.primary.available() {
            return self.primary.apply(lighting);
        }
        if self.fallback.available() {
            return self.fallback.apply(lighting);
        }
        Err(ErrorCode::Lighting)
    }

    fn available(&self) -> bool {
        self.primary.available() || self.fallback.available()
    }

    fn apply_zone(&mut self, zone: Zone, lighting: &Lighting) -> Result<(), ErrorCode> {
        if self.primary.available() {
            return self.primary.apply_zone(zone, lighting);
        }
        if self.fallback.available() {
            return self.fallback.apply_zone(zone, lighting);
        }
        Err(ErrorCode::Lighting)
    }

    // DPI and polling rate go to OpenRazer only: OpenRGB has no such call.
    fn set_dpi(&mut self, dpi: u16) -> Result<(), ErrorCode> {
        self.primary.set_dpi(dpi)
    }

    fn set_poll_rate(&mut self, hz: u16) -> Result<(), ErrorCode> {
        self.primary.set_poll_rate(hz)
    }

    fn toggle_scroll_mode(&mut self) -> Result<(), ErrorCode> {
        self.primary.toggle_scroll_mode()
    }

    // Effect sync is OpenRazer's own setting.
    fn lighting_sync(&self) -> Option<bool> {
        self.primary.lighting_sync()
    }

    fn set_lighting_sync(&mut self, on: bool) -> Result<(), ErrorCode> {
        self.primary.set_lighting_sync(on)
    }
}

pub fn openrazer_lighting_ready(
    daemon_owns_bus: bool,
    tartarus_sysfs: bool,
    other_frontend_count: usize,
) -> bool {
    let _ = other_frontend_count;
    daemon_owns_bus || tartarus_sysfs
}

pub fn peer_frontends_make_openrazer_missing(_other_frontend_count: usize) -> bool {
    false
}

pub fn should_request_openrazer_bus_name() -> bool {
    false
}

pub fn brightness_to_razer(brightness: u8) -> u8 {
    let v = (f32::from(brightness) * 2.55).round();
    v.clamp(0.0, 255.0) as u8
}

pub fn wave_sysfs_value() -> u8 {
    1
}

impl LightingClient for NullLighting {
    fn apply(&mut self, _lighting: &Lighting) -> Result<(), ErrorCode> {
        Err(ErrorCode::Lighting)
    }

    fn available(&self) -> bool {
        false
    }
}

impl LightingClient for RecordingLighting {
    fn apply(&mut self, lighting: &Lighting) -> Result<(), ErrorCode> {
        if self.available {
            self.last = Some(lighting.clone());
            Ok(())
        } else {
            Err(ErrorCode::Lighting)
        }
    }

    fn available(&self) -> bool {
        self.available
    }

    fn apply_zone(&mut self, _zone: Zone, lighting: &Lighting) -> Result<(), ErrorCode> {
        self.apply(lighting)
    }

    fn set_dpi(&mut self, dpi: u16) -> Result<(), ErrorCode> {
        self.require_available()?;
        self.dpi = Some(dpi);
        Ok(())
    }

    fn set_poll_rate(&mut self, hz: u16) -> Result<(), ErrorCode> {
        self.require_available()?;
        self.poll_hz = Some(hz);
        Ok(())
    }

    fn toggle_scroll_mode(&mut self) -> Result<(), ErrorCode> {
        self.require_available()?;
        self.scroll_mode_toggles += 1;
        Ok(())
    }
}

impl RecordingLighting {
    fn require_available(&self) -> Result<(), ErrorCode> {
        if self.available {
            Ok(())
        } else {
            Err(ErrorCode::Lighting)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorCode;
    use crate::types::{Lighting, LightingEffect};

    #[test]
    fn static_writes_rgb_on_mock() {
        let mut c = RecordingLighting {
            available: true,
            ..Default::default()
        };
        let l = Lighting {
            effect: LightingEffect::Static,
            brightness: 80,
            color: Some([0, 180, 255]),
        };
        c.apply(&l).unwrap();
        assert_eq!(c.last.unwrap().color, Some([0, 180, 255]));
        assert_eq!(brightness_to_razer(80), 204);
        assert_eq!(wave_sysfs_value(), 1);
    }

    #[test]
    fn absent_returns_lighting_and_caller_can_still_apply_profile() {
        let mut c = NullLighting;
        assert!(!c.available());
        let err = c
            .apply(&Lighting {
                effect: LightingEffect::None,
                brightness: 80,
                color: None,
            })
            .unwrap_err();
        assert_eq!(err, ErrorCode::Lighting);
        assert_eq!(err.user_message(), "Lighting needs OpenRazer or OpenRGB.");
    }

    fn sample() -> Lighting {
        Lighting {
            effect: LightingEffect::Spectrum,
            brightness: 40,
            color: None,
        }
    }

    #[test]
    fn lighting_available_when_org_razer_owned() {
        assert!(openrazer_lighting_ready(true, false, 0));
        assert!(openrazer_lighting_ready(true, false, 2));
        assert!(openrazer_lighting_ready(false, true, 0));
        assert!(!openrazer_lighting_ready(false, false, 0));
    }

    #[test]
    fn daemon_up_means_lighting_even_with_other_frontends() {
        const POLYCHROMATIC_AND_RAZERGENIE: usize = 2;
        assert!(openrazer_lighting_ready(
            true,
            false,
            POLYCHROMATIC_AND_RAZERGENIE
        ));
        assert!(openrazer_lighting_ready(
            true,
            true,
            POLYCHROMATIC_AND_RAZERGENIE
        ));
        assert!(openrazer_lighting_ready(
            false,
            true,
            POLYCHROMATIC_AND_RAZERGENIE
        ));
        assert!(!openrazer_lighting_ready(
            false,
            false,
            POLYCHROMATIC_AND_RAZERGENIE
        ));
        assert!(!openrazer_lighting_ready(false, false, 0));
        assert!(!peer_frontends_make_openrazer_missing(
            POLYCHROMATIC_AND_RAZERGENIE
        ));
        assert!(!should_request_openrazer_bus_name());
    }

    #[test]
    fn chain_uses_openrazer_first_then_openrgb() {
        let mut chain = LightingChain::new(
            RecordingLighting {
                available: true,
                ..Default::default()
            },
            RecordingLighting {
                available: true,
                ..Default::default()
            },
        );
        assert!(chain.available());
        chain.apply(&sample()).unwrap();
        assert_eq!(
            chain.primary().last.as_ref().unwrap().effect,
            LightingEffect::Spectrum
        );
        assert!(chain.fallback().last.is_none());
    }

    #[test]
    fn chain_uses_openrgb_when_openrazer_is_down() {
        let mut chain = LightingChain::new(
            NullLighting,
            RecordingLighting {
                available: true,
                ..Default::default()
            },
        );
        assert!(chain.available());
        chain.apply(&sample()).unwrap();
        assert_eq!(chain.fallback().last.as_ref().unwrap().brightness, 40);
    }

    #[test]
    fn chain_does_not_call_openrgb_while_openrazer_reports_available() {
        struct AvailableFail;
        impl LightingClient for AvailableFail {
            fn apply(&mut self, _lighting: &Lighting) -> Result<(), ErrorCode> {
                Err(ErrorCode::Lighting)
            }
            fn available(&self) -> bool {
                true
            }
        }
        let mut chain = LightingChain::new(
            AvailableFail,
            RecordingLighting {
                available: true,
                ..Default::default()
            },
        );
        assert!(chain.available());
        assert_eq!(chain.apply(&sample()), Err(ErrorCode::Lighting));
        assert!(chain.fallback().last.is_none());
    }
}
