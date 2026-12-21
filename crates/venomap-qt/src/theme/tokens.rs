// The colours are worked out from the desktop's palette: see colors.rs.

// Window and band sizes.

// Corner radii.

// Spacing scale.

// Type scale.

// Small fixed element sizes.
pub const EFFECT_GRID_COLUMNS: usize = 4;
pub const BORDER_HAIRLINE: f32 = 1.0;
pub const BORDER_SELECTED: f32 = 2.8;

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
