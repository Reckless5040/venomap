//! The device drawings on the Keys tab: what to draw, and which key is
//! under a point.

pub mod canvas;
pub mod keypad;
pub mod mouse;
pub mod naga_v3_pro;
pub mod orbweaver;
pub mod trace;
pub mod v2_pro;

use canvas::{Op, Point, Rectangle, Size};
use std::collections::BTreeMap;
use venomap_core::types::{Action, DeviceModel, KeyId, SidePlate, StickMode};

/// Which drawing a device gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The Tartarus V2 and Pro keypad, drawn for `model` (`None` draws the
    /// V2).
    Keypad(Option<DeviceModel>),
    /// The Naga Left-Handed.
    Mouse,
    /// The Naga V3 Pro, with the side plate on it.
    NagaV3Pro(SidePlate),
    /// The Tartarus V2 Pro, whose stick shows the direction keys its mode
    /// reads.
    V2Pro(StickMode),
    /// The Orbweaver and the Orbweaver Chroma.
    Orbweaver,
}

/// What the drawing shows: the bindings, and the selected and hovered key.
#[derive(Debug, Clone)]
pub struct Scene {
    pub kind: Kind,
    pub bindings: BTreeMap<KeyId, Action>,
    pub selected: Option<KeyId>,
    pub hovered: Option<KeyId>,
    pub faded: bool,
    /// The window's colours, from the desktop's palette.
    pub colors: crate::theme::Colors,
}

/// The drawing for a canvas of `width` by `height`.
pub fn draw(scene: &Scene, width: f32, height: f32) -> Vec<Op> {
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(width, height));
    match scene.kind {
        Kind::Keypad(model) => keypad::Keypad {
            model,
            bindings: scene.bindings.clone(),
            selected: scene.selected,
            faded: scene.faded,
            colors: scene.colors,
            hovered: scene.hovered,
        }
        .draw(bounds),
        Kind::Mouse => mouse::MouseDrawing {
            bindings: scene.bindings.clone(),
            selected: scene.selected,
            hovered: scene.hovered,
            faded: scene.faded,
            colors: scene.colors,
        }
        .draw(bounds),
        Kind::NagaV3Pro(plate) => naga_v3_pro::NagaV3ProDrawing {
            plate,
            bindings: scene.bindings.clone(),
            selected: scene.selected,
            hovered: scene.hovered,
            faded: scene.faded,
            colors: scene.colors,
        }
        .draw(bounds),
        Kind::Orbweaver => orbweaver::OrbweaverDrawing {
            bindings: scene.bindings.clone(),
            selected: scene.selected,
            hovered: scene.hovered,
            faded: scene.faded,
            colors: scene.colors,
        }
        .draw(bounds),
        Kind::V2Pro(stick_mode) => v2_pro::V2ProDrawing {
            stick_mode,
            bindings: scene.bindings.clone(),
            selected: scene.selected,
            hovered: scene.hovered,
            faded: scene.faded,
            colors: scene.colors,
        }
        .draw(bounds),
    }
}

/// The key under (`x`, `y`) on a canvas of `width` by `height`.
pub fn key_at(kind: Kind, x: f32, y: f32, width: f32, height: f32) -> Option<KeyId> {
    let point = Point::new(x, y);
    let size = Size::new(width, height);
    match kind {
        Kind::Keypad(model) => keypad::hit_test(point, size, model),
        Kind::Mouse => mouse::hit_test(point, size),
        Kind::NagaV3Pro(plate) => naga_v3_pro::hit_test(point, size, plate),
        Kind::Orbweaver => orbweaver::hit_test(point, size),
        Kind::V2Pro(stick_mode) => v2_pro::hit_test(point, size, stick_mode),
    }
}
