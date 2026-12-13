//! The header's menu glyph, drawn rather than typed so its stroke weight
//! and box are exact.

use crate::app::Message;
use crate::theme;
use iced::mouse;
use iced::widget::canvas::{Frame, Geometry, LineCap, Path, Program, Stroke};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Theme};

/// Edge of the square the glyph is drawn inside.
const GLYPH_BOX: f32 = 16.0;
/// Stroke width.
const STROKE: f32 = 1.5;
/// The menu's three bars: half-width of each, and the gap between them.
const MENU_BAR_REACH: f32 = 0.30;
const MENU_BAR_GAP: f32 = 0.22;
const HALF: f32 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowGlyph {
    /// The app menu: three bars.
    Menu,
}

/// Canvas program for one glyph. Colour is fixed at construction because a
/// canvas cannot read the button status wrapping it.
#[derive(Debug, Clone, Copy)]
pub struct GlyphCanvas {
    pub glyph: WindowGlyph,
    pub color: Color,
}

impl Program<Message> for GlyphCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let centre = Point::new(bounds.width / HALF, bounds.height / HALF);
        let bar = GLYPH_BOX * MENU_BAR_REACH;
        let gap = GLYPH_BOX * MENU_BAR_GAP;

        let path = match self.glyph {
            WindowGlyph::Menu => Path::new(|builder| {
                for row in [-gap, 0.0, gap] {
                    builder.move_to(Point::new(centre.x - bar, centre.y + row));
                    builder.line_to(Point::new(centre.x + bar, centre.y + row));
                }
            }),
        };

        frame.stroke(
            &path,
            Stroke::default()
                .with_color(self.color)
                .with_width(STROKE)
                .with_line_cap(LineCap::Round),
        );
        vec![frame.into_geometry()]
    }
}

/// One glyph, sized to its own box so every control in the row matches.
pub fn glyph<'a>(glyph: WindowGlyph, color: Color) -> Element<'a, Message> {
    iced::widget::canvas(GlyphCanvas { glyph, color })
        .width(Length::Fixed(GLYPH_BOX))
        .height(Length::Fixed(GLYPH_BOX))
        .into()
}

/// The side of the menu button. Exposed so the header sizes the button and
/// this module sizes its glyph from the same source.
pub const CONTROL_SIZE: f32 = theme::ICON_BUTTON_SIZE;

#[cfg(test)]
mod tests {
    use super::*;

    /// Comparing two `const`s directly lets clippy fold the assertion and warn.
    /// Reading them through a runtime slice keeps these as real tests, the same
    /// pattern `theme/tokens.rs` and `view/widgets.rs` already use.
    fn assert_less(name: &str, smaller: f32, larger: f32) {
        let pair = [smaller, larger];
        assert!(
            pair[0] < pair[1],
            "{name}: {} must stay under {}",
            pair[0],
            pair[1]
        );
    }

    #[test]
    fn every_glyph_fits_inside_its_box_with_room_for_the_stroke() {
        // The furthest a path reaches from centre, plus half the stroke's
        // round cap, must stay inside the box or the glyph clips.
        assert_less(
            "menu bar reach",
            GLYPH_BOX * MENU_BAR_REACH + STROKE / HALF,
            GLYPH_BOX / HALF,
        );
        assert_less(
            "menu bar stack",
            GLYPH_BOX * MENU_BAR_GAP + STROKE / HALF,
            GLYPH_BOX / HALF,
        );
    }

    #[test]
    fn the_glyph_box_is_smaller_than_the_control_it_sits_in() {
        assert_less("glyph box", GLYPH_BOX, CONTROL_SIZE);
    }
}
