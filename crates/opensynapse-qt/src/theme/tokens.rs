use crate::draw::canvas::Color;

const CHANNEL_MAX: f32 = 255.0;

pub const LINE_ALPHA: f32 = 0.07;
pub const LINE_STRONG_ALPHA: f32 = 0.12;
pub const ACCENT_SOFT_ALPHA: f32 = 0.16;

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color {
        r: r as f32 / CHANNEL_MAX,
        g: g as f32 / CHANNEL_MAX,
        b: b as f32 / CHANNEL_MAX,
        a: 1.0,
    }
}

const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color {
        r: r as f32 / CHANNEL_MAX,
        g: g as f32 / CHANNEL_MAX,
        b: b as f32 / CHANNEL_MAX,
        a,
    }
}

// Surfaces, back to front. Each step is wide enough to read as a separate
// object without a border doing the work, which is what keeps the window
// looking solid rather than wireframed.
pub const COLOR_BACKGROUND: Color = rgb(0x17, 0x17, 0x1c);
pub const COLOR_SURFACE: Color = rgb(0x21, 0x21, 0x27);
pub const COLOR_RAISED: Color = rgb(0x2c, 0x2c, 0x35);
pub const COLOR_KEY: Color = rgb(0x38, 0x38, 0x43);
pub const COLOR_KEY_HOVER: Color = rgb(0x45, 0x45, 0x52);
pub const COLOR_KEY_UNBOUND: Color = rgb(0x28, 0x28, 0x30);

// Hairlines.
pub const COLOR_LINE: Color = rgba(0xff, 0xff, 0xff, LINE_ALPHA);
pub const COLOR_LINE_STRONG: Color = rgba(0xff, 0xff, 0xff, LINE_STRONG_ALPHA);

// Text, brightest to faintest.
pub const COLOR_TEXT: Color = rgb(0xe8, 0xe8, 0xee);
/// The byte form of `COLOR_TEXT_FAINT`, for callers that build a `Color`
/// from `[u8; 3]` at the point of use (the sidebar's profile-swatch
/// fallback). Declared first so `COLOR_TEXT_FAINT` derives from it below:
/// one source of truth for the colour, not two literals kept in sync by
/// hand.
pub const SWATCH_FALLBACK_RGB: [u8; 3] = [0x6f, 0x6f, 0x80];
pub const COLOR_TEXT_FAINT: Color = rgb(
    SWATCH_FALLBACK_RGB[0],
    SWATCH_FALLBACK_RGB[1],
    SWATCH_FALLBACK_RGB[2],
);

// Meaning.
// The green of the icon.
pub const COLOR_ACCENT: Color = rgb(0x28, 0x8c, 0x6a);
pub const COLOR_ACCENT_SOFT: Color = rgba(0x28, 0x8c, 0x6a, ACCENT_SOFT_ALPHA);

// Window and band sizes.

// Corner radii.

// Spacing scale.

// Type scale.

// Small fixed element sizes.
pub const EFFECT_GRID_COLUMNS: usize = 4;
pub const BORDER_HAIRLINE: f32 = 1.0;
pub const BORDER_SELECTED: f32 = 2.0;

// --- Keycap material -------------------------------------------------------
//
// The device this app configures is a slab of keys, so every control in the
// app is built from one material: a soft square that sits up off its panel and
// presses in when you push it. These are the numbers that make a surface read
// as a cap rather than a rectangle.

/// How far a resting cap's shadow falls. Straight down, because the light is
/// directly above; an angled shadow would imply a light source the rest of the
/// window does not have.
pub const CAP_SHADOW_DROP: f32 = 1.5;
pub const CAP_SHADOW_ALPHA: f32 = 0.22;
/// The lit top edge of a cap, drawn as a hairline border one step brighter
/// than the fill.
pub const CAP_EDGE_ALPHA: f32 = 0.06;
pub const COLOR_CAP_EDGE: Color = rgba(0xff, 0xff, 0xff, CAP_EDGE_ALPHA);

// Behaviour values carried over unchanged from the old theme.rs.
pub const DISCONNECTED_OPACITY: f32 = 0.40;
pub const BRIGHTNESS_MAX: u8 = 100;
pub const DEFAULT_LIGHT_COLOR: [u8; 3] = [255, 255, 255];
pub const DEFAULT_BRIGHTNESS: u8 = 80;

// Colour presets offered in the lighting tab.
pub const LIGHTING_PRESETS: [[u8; 3]; 7] = [
    [0x00, 0xb4, 0xff],
    [0xff, 0x46, 0x55],
    [0x3a, 0xd0, 0x7f],
    [0xf8, 0xb7, 0x00],
    [0xa2, 0x59, 0xff],
    [0xff, 0xff, 0xff],
    [0xe0, 0x5a, 0x5a],
];
