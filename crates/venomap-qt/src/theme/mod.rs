mod colors;
mod strings;
mod tokens;

pub use colors::*;
pub use strings::*;
pub use tokens::*;

use crate::draw::canvas::Color;

pub fn with_opacity(color: Color, opacity: f32) -> Color {
    Color {
        a: color.a * opacity,
        ..color
    }
}

pub fn could_not_start_message(reason: &str) -> String {
    format!("{BANNER_COULD_NOT_START_PREFIX} {reason}")
}
