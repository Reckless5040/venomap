//! Fixed dark and light palettes, plus colours supplied by the desktop in System mode.
//!
//! Four colours come from the palette. Every surface steps from the window
//! colour toward the text colour, so a light scheme gets darker steps and a
//! dark scheme lighter ones, and the window reads with the same depth in
//! either. Fed the window's own design colours, the steps give back the
//! design's greys, a shade less blue than the hand-tuned originals.

use crate::draw::canvas::Color;
use serde_json::Value;

const CHANNEL_MAX: f32 = 255.0;

/// How far each surface sits from the window colour toward the text colour.
const SURFACE_STEP: f32 = 0.05;
const RAISED_STEP: f32 = 0.10;
const KEY_STEP: f32 = 0.16;
const KEY_HOVER_STEP: f32 = 0.22;
const KEY_UNBOUND_STEP: f32 = 0.055;
const KEY_PRESSED_STEP: f32 = 0.095;
/// How far the quieter text sits from the text colour toward the window.
const TEXT_DIM_STEP: f32 = 0.29;
const TEXT_FAINT_STEP: f32 = 0.46;
/// The accent under the pointer leans toward the text, and pressed toward
/// the window.
const ACCENT_HOVER_STEP: f32 = 0.12;
const ACCENT_PRESSED_STEP: f32 = 0.20;

/// Hairlines and the accent's tint are the text and accent colours, seen
/// through.
const LINE_ALPHA: f32 = 0.07;
const LINE_STRONG_ALPHA: f32 = 0.12;
const ACCENT_SOFT_ALPHA: f32 = 0.16;
/// A cap's lit top edge, and the shadow it casts: light from above, whatever
/// the scheme.
const CAP_EDGE_ALPHA: f32 = 0.06;
const CAP_SHADOW_ALPHA: f32 = 0.22;

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color {
        r: r as f32 / CHANNEL_MAX,
        g: g as f32 / CHANNEL_MAX,
        b: b as f32 / CHANNEL_MAX,
        a: 1.0,
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    Default,
    Light,
    System,
}

impl Appearance {
    pub fn colors(self, desktop: SystemColors) -> Colors {
        Colors::from_system(match self {
            Self::Default => SystemColors::DESIGN,
            Self::Light => SystemColors::LIGHT,
            Self::System => desktop,
        })
    }

    pub fn load(dir: &std::path::Path) -> Self {
        std::fs::read(dir.join("theme.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(self, dir: &std::path::Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join("theme.json"), serde_json::to_vec(&self)?)
    }
}

/// The palette colours the window is built from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SystemColors {
    pub window: Color,
    pub window_text: Color,
    /// The selection colour, which KDE calls the accent.
    pub highlight: Color,
    /// Text drawn on the selection colour.
    pub highlighted_text: Color,
}

impl SystemColors {
    /// Default dark theme with Razer green and dark foreground text.
    pub const DESIGN: SystemColors = SystemColors {
        window: rgb(0x17, 0x17, 0x1c),
        window_text: rgb(0xe8, 0xe8, 0xee),
        highlight: rgb(0x44, 0xd6, 0x2c),
        highlighted_text: rgb(0x17, 0x17, 0x1c),
    };

    pub const LIGHT: SystemColors = SystemColors {
        window: rgb(0xfa, 0xfb, 0xfc),
        window_text: rgb(0x19, 0x20, 0x28),
        highlight: rgb(0x0c, 0x60, 0x49),
        highlighted_text: rgb(0xff, 0xff, 0xff),
    };

    /// Reads the palette as the window's QML sends it: each colour as
    /// `#rrggbb`, or `#aarrggbb` when it is not opaque.
    pub fn from_json(value: &Value) -> Option<Self> {
        let color = |name: &str| parse_hex(value.get(name)?.as_str()?);
        Some(Self {
            window: color("window")?,
            window_text: color("windowText")?,
            highlight: color("highlight")?,
            highlighted_text: color("highlightedText")?,
        })
    }
}

/// Every colour the window and the device drawings use.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    pub background: Color,
    pub surface: Color,
    pub raised: Color,
    pub key: Color,
    pub key_hover: Color,
    pub key_unbound: Color,
    pub key_pressed: Color,
    pub line: Color,
    pub line_strong: Color,
    pub cap_edge: Color,
    pub cap_shadow: Color,
    pub text: Color,
    pub text_dim: Color,
    pub text_faint: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_pressed: Color,
    pub accent_soft: Color,
    pub on_accent: Color,
}

fn luminance(color: Color) -> f32 {
    let [r, g, b] = color.rgb8().map(|byte| {
        let c = f32::from(byte) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

impl Colors {
    pub fn from_system(system: SystemColors) -> Self {
        let SystemColors {
            window,
            window_text: text,
            highlight: accent,
            highlighted_text,
        } = system;
        // Key numbers and placeholders also sit on the darker hover fill.
        let light = luminance(window) > luminance(text);
        let lift = |step| mix(window, text, step);
        let quiet = |step| mix(text, window, step);
        Self {
            background: window,
            surface: lift(SURFACE_STEP),
            raised: lift(RAISED_STEP),
            key: lift(KEY_STEP),
            key_hover: lift(KEY_HOVER_STEP),
            key_unbound: lift(KEY_UNBOUND_STEP),
            key_pressed: lift(KEY_PRESSED_STEP),
            line: see_through(text, LINE_ALPHA),
            line_strong: see_through(text, LINE_STRONG_ALPHA),
            cap_edge: see_through(Color::WHITE, CAP_EDGE_ALPHA),
            cap_shadow: see_through(Color::BLACK, CAP_SHADOW_ALPHA),
            text,
            text_dim: quiet(if light { 0.13 } else { TEXT_DIM_STEP }),
            text_faint: quiet(if light { 0.20 } else { TEXT_FAINT_STEP }),
            accent,
            accent_hover: mix(accent, text, ACCENT_HOVER_STEP),
            accent_pressed: mix(accent, window, ACCENT_PRESSED_STEP),
            accent_soft: see_through(accent, ACCENT_SOFT_ALPHA),
            on_accent: highlighted_text,
        }
    }

    /// Fade disconnected hardware without washing out its labels.
    pub fn label_opacity(&self, opacity: f32) -> f32 {
        if luminance(self.background) > luminance(self.text) {
            1.0
        } else {
            opacity
        }
    }

    /// The colours for the window's QML, by the names its `Theme` uses.
    pub fn to_json(self) -> Value {
        let pairs = [
            ("background", self.background),
            ("surface", self.surface),
            ("raised", self.raised),
            ("key", self.key),
            ("keyHover", self.key_hover),
            ("keyUnbound", self.key_unbound),
            ("keyPressed", self.key_pressed),
            ("line", self.line),
            ("lineStrong", self.line_strong),
            ("capEdge", self.cap_edge),
            ("capShadow", self.cap_shadow),
            ("text", self.text),
            ("textDim", self.text_dim),
            ("textFaint", self.text_faint),
            ("accent", self.accent),
            ("accentHover", self.accent_hover),
            ("accentPressed", self.accent_pressed),
            ("accentSoft", self.accent_soft),
            ("onAccent", self.on_accent),
        ];
        Value::Object(
            pairs
                .into_iter()
                .map(|(name, color)| (name.to_owned(), Value::from(color.argb_hex())))
                .collect(),
        )
    }
}

impl Default for Colors {
    fn default() -> Self {
        Self::from_system(SystemColors::DESIGN)
    }
}

/// `from` moved `amount` of the way to `to`, opaque.
fn mix(from: Color, to: Color, amount: f32) -> Color {
    let channel = |a: f32, b: f32| a + (b - a) * amount;
    Color {
        r: channel(from.r, to.r),
        g: channel(from.g, to.g),
        b: channel(from.b, to.b),
        a: 1.0,
    }
}

fn see_through(color: Color, alpha: f32) -> Color {
    Color { a: alpha, ..color }
}

fn parse_hex(text: &str) -> Option<Color> {
    let digits = text.strip_prefix('#')?;
    let byte = |at: usize| {
        let pair = digits.get(at..at + 2)?;
        u8::from_str_radix(pair, 16).ok()
    };
    let (alpha, rgb_at) = match digits.len() {
        6 => (u8::MAX, 0),
        8 => (byte(0)?, 2),
        _ => return None,
    };
    let mut color = Color::from_rgb8(byte(rgb_at)?, byte(rgb_at + 2)?, byte(rgb_at + 4)?);
    color.a = f32::from(alpha) / CHANNEL_MAX;
    Some(color)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Within one step of `want` in every channel, which absorbs rounding.
    fn near(color: Color, want: [u8; 3]) -> bool {
        color
            .rgb8()
            .iter()
            .zip(want)
            .all(|(got, want)| got.abs_diff(want) <= 1)
    }

    #[test]
    fn the_design_colours_give_back_the_window_s_own_greys() {
        let colors = Colors::default();
        assert!(near(colors.background, [0x17, 0x17, 0x1c]));
        assert!(near(colors.surface, [0x21, 0x21, 0x27]));
        assert!(near(colors.raised, [0x2c, 0x2c, 0x31]));
        assert!(near(colors.key, [0x38, 0x38, 0x3e]));
        assert!(near(colors.key_hover, [0x45, 0x45, 0x4a]));
        assert!(near(colors.key_unbound, [0x22, 0x22, 0x28]));
        assert!(near(colors.text_dim, [0xab, 0xab, 0xb1]));
    }

    #[test]
    fn default_green_has_readable_button_text_in_every_state() {
        let colors = Colors::default();
        assert_eq!(colors.accent.rgb8(), [0x44, 0xd6, 0x2c]);
        for fill in [colors.accent, colors.accent_hover, colors.accent_pressed] {
            let ratio = (luminance(fill) + 0.05) / (luminance(colors.on_accent) + 0.05);
            assert!(ratio >= 4.5);
        }
    }

    #[test]
    fn a_light_scheme_steps_its_surfaces_darker() {
        let breeze_light = SystemColors {
            window: rgb(0xef, 0xf0, 0xf1),
            window_text: rgb(0x23, 0x26, 0x29),
            highlight: rgb(0x3d, 0xae, 0xe9),
            highlighted_text: rgb(0xff, 0xff, 0xff),
        };
        let colors = Colors::from_system(breeze_light);
        let brightness = |c: Color| c.r + c.g + c.b;
        assert!(brightness(colors.surface) < brightness(colors.background));
        assert!(brightness(colors.key) < brightness(colors.raised));
        assert!(brightness(colors.key_hover) < brightness(colors.key));
        assert!(brightness(colors.text_dim) > brightness(colors.text));
        assert_eq!(colors.accent, breeze_light.highlight);
        assert_eq!(colors.on_accent, Color::WHITE);
    }

    #[test]
    fn light_theme_text_keeps_contrast_across_control_states() {
        let check = |dark: Color, light: Color| {
            let ratio = (luminance(light) + 0.05) / (luminance(dark) + 0.05);
            assert!(
                ratio >= 4.5,
                "{dark:?} against {light:?} has contrast {ratio}"
            );
        };
        let c = Colors::from_system(SystemColors::LIGHT);
        for background in [
            c.background,
            c.surface,
            c.raised,
            c.key,
            c.key_hover,
            c.key_pressed,
            c.key_unbound,
        ] {
            for ink in [c.text, c.text_dim, c.text_faint] {
                check(ink, background);
            }
        }
        check(c.accent, c.surface);
        for fill in [c.accent, c.accent_hover, c.accent_pressed] {
            check(fill, c.on_accent);
        }
    }

    #[test]
    fn the_palette_is_read_as_qml_writes_it() {
        let sent = json!({
            "window": "#202326",
            "windowText": "#fcfcfc",
            "highlight": "#803daee9",
            "highlightedText": "#ffffff",
        });
        let system = SystemColors::from_json(&sent).unwrap();
        assert_eq!(system.window.rgb8(), [0x20, 0x23, 0x26]);
        assert_eq!(system.highlight.rgb8(), [0x3d, 0xae, 0xe9]);
        assert!((system.highlight.a - 128.0 / 255.0).abs() < 1e-6);
        assert_eq!(system.highlighted_text.a, 1.0);
        assert_eq!(
            SystemColors::from_json(&json!({ "window": "#202326" })),
            None
        );
        assert_eq!(parse_hex("202326"), None);
        assert_eq!(parse_hex("#2023"), None);
        assert_eq!(parse_hex("#zz2326"), None);
    }

    #[test]
    fn qml_gets_every_colour_its_theme_names() {
        let sent = Colors::default().to_json();
        assert_eq!(sent["background"], "#ff17171c");
        assert_eq!(sent["line"], "#12e8e8ee");
        assert_eq!(sent.as_object().unwrap().len(), 19);
    }
}
