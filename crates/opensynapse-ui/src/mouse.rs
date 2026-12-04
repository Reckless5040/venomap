//! A top-down drawing of a mouse with clickable buttons, for devices whose
//! spec says they are mice. Today that is the Naga Left-Handed: its thumb
//! grid sits on the right, where a left thumb rests.

use crate::app::Message;
use crate::theme::{self, with_opacity};
use iced::alignment::{Horizontal, Vertical};
use iced::mouse;
use iced::widget::canvas::{self, Frame, Geometry, Path, Program, Stroke, Text};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, Vector};
use opensynapse_core::labels::bind_label;
use opensynapse_core::types::{Action, KeyId};
use std::collections::BTreeMap;

/// The drawing's own coordinate space; it is scaled to fit the widget.
const W: f32 = 460.0;
const H: f32 = 580.0;
const GRID_KEY: f32 = 38.0;
const GRID_GAP: f32 = 7.0;
const GRID_X: f32 = 318.0;
const GRID_Y: f32 = 205.0;
const GRID_COLUMNS: usize = 3;
const FULL_OPACITY: f32 = 1.0;

const GRID: [KeyId; 12] = [
    KeyId::NagaGrid01,
    KeyId::NagaGrid02,
    KeyId::NagaGrid03,
    KeyId::NagaGrid04,
    KeyId::NagaGrid05,
    KeyId::NagaGrid06,
    KeyId::NagaGrid07,
    KeyId::NagaGrid08,
    KeyId::NagaGrid09,
    KeyId::NagaGrid10,
    KeyId::NagaGrid11,
    KeyId::NagaGrid12,
];

#[derive(Debug, Clone)]
pub struct MouseDrawing {
    pub bindings: BTreeMap<KeyId, Action>,
    pub selected: Option<KeyId>,
    pub hovered: Option<KeyId>,
    pub faded: bool,
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
    Rectangle::new(Point::new(x, y), Size::new(w, h))
}

/// Where each button is drawn, in drawing space, with its corner radius.
fn button_rects() -> Vec<(KeyId, Rectangle, f32)> {
    let mut out = vec![
        (KeyId::NagaTiltLeft, rect(146.0, 92.0, 22.0, 40.0), 6.0),
        (KeyId::NagaTiltRight, rect(206.0, 92.0, 22.0, 40.0), 6.0),
        (KeyId::NagaTopFront, rect(166.0, 162.0, 42.0, 30.0), 8.0),
        (KeyId::NagaTopBack, rect(166.0, 198.0, 42.0, 30.0), 8.0),
        (KeyId::NagaBottom, rect(132.0, 534.0, 110.0, 34.0), 17.0),
    ];
    for (index, id) in GRID.iter().enumerate() {
        let (row, column) = (index / GRID_COLUMNS, index % GRID_COLUMNS);
        out.push((
            *id,
            rect(
                GRID_X + column as f32 * (GRID_KEY + GRID_GAP),
                GRID_Y + row as f32 * (GRID_KEY + GRID_GAP),
                GRID_KEY,
                GRID_KEY,
            ),
            7.0,
        ));
    }
    out
}

/// What an unbound button shows: what it sends on its own.
fn native_label(id: KeyId) -> &'static str {
    match id {
        KeyId::NagaGrid01 => "1",
        KeyId::NagaGrid02 => "2",
        KeyId::NagaGrid03 => "3",
        KeyId::NagaGrid04 => "4",
        KeyId::NagaGrid05 => "5",
        KeyId::NagaGrid06 => "6",
        KeyId::NagaGrid07 => "7",
        KeyId::NagaGrid08 => "8",
        KeyId::NagaGrid09 => "9",
        KeyId::NagaGrid10 => "0",
        KeyId::NagaGrid11 => "-",
        KeyId::NagaGrid12 => "=",
        KeyId::NagaTopFront => "F13",
        KeyId::NagaTopBack => "F14",
        KeyId::NagaBottom => "\u{2190}",
        KeyId::NagaTiltLeft => "\u{25c2}",
        KeyId::NagaTiltRight => "\u{25b8}",
        _ => "",
    }
}

fn grid_number(id: KeyId) -> Option<usize> {
    GRID.iter()
        .position(|key| *key == id)
        .map(|index| index + 1)
}

/// Scale and offset that fit the drawing into `size`, centred.
fn fit(size: Size) -> (f32, Vector) {
    let scale = (size.width / W).min(size.height / H).max(0.01);
    let offset = Vector::new(
        (size.width - W * scale) / 2.0,
        (size.height - H * scale) / 2.0,
    );
    (scale, offset)
}

pub fn hit_test(point: Point, size: Size) -> Option<KeyId> {
    let (scale, offset) = fit(size);
    let local = Point::new((point.x - offset.x) / scale, (point.y - offset.y) / scale);
    button_rects()
        .into_iter()
        .find(|(_, area, _)| area.contains(local))
        .map(|(id, _, _)| id)
}

impl Program<Message> for MouseDrawing {
    type State = ();

    fn update(
        &self,
        _state: &mut Self::State,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (iced::event::Status, Option<Message>) {
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                match cursor
                    .position_in(bounds)
                    .and_then(|local| hit_test(local, bounds.size()))
                {
                    Some(id) => (iced::event::Status::Captured, Some(Message::SelectKey(id))),
                    None => (iced::event::Status::Ignored, None),
                }
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let under = cursor
                    .position_in(bounds)
                    .and_then(|local| hit_test(local, bounds.size()));
                if under == self.hovered {
                    return (iced::event::Status::Ignored, None);
                }
                (iced::event::Status::Ignored, Some(Message::HoverKey(under)))
            }
            _ => (iced::event::Status::Ignored, None),
        }
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor
            .position_in(bounds)
            .and_then(|local| hit_test(local, bounds.size()))
            .is_some()
        {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let opacity = if self.faded {
            theme::DISCONNECTED_OPACITY
        } else {
            FULL_OPACITY
        };
        let body = with_opacity(theme::COLOR_SURFACE, opacity);
        let edge = with_opacity(theme::COLOR_LINE_STRONG, opacity);
        let wheel_fill = with_opacity(theme::COLOR_RAISED, opacity);
        let bound_fill = with_opacity(theme::COLOR_KEY, opacity);
        let unbound_fill = with_opacity(theme::COLOR_KEY_UNBOUND, opacity);
        let hover_fill = with_opacity(theme::COLOR_KEY_HOVER, opacity);
        let text_color = with_opacity(theme::COLOR_TEXT, opacity);
        let faint = with_opacity(theme::COLOR_TEXT_FAINT, opacity);
        let accent = with_opacity(theme::COLOR_ACCENT, opacity);

        let mut frame = Frame::new(renderer, bounds.size());
        let (scale, offset) = fit(bounds.size());
        frame.translate(offset);
        frame.scale(scale);

        // The body: one long rounded shape, split between the two clicks.
        let body_rect = rect(70.0, 40.0, 236.0, 480.0);
        let body_path = Path::rounded_rectangle(
            body_rect.position(),
            body_rect.size(),
            iced::border::Radius::from(108.0),
        );
        frame.fill(&body_path, body);
        frame.stroke(
            &body_path,
            Stroke::default().with_color(edge).with_width(2.0),
        );
        frame.stroke(
            &Path::line(Point::new(188.0, 42.0), Point::new(188.0, 240.0)),
            Stroke::default().with_color(edge).with_width(2.0),
        );
        // The thumb grid's side panel.
        let panel = rect(
            GRID_X - 12.0,
            GRID_Y - 12.0,
            3.0 * GRID_KEY + 2.0 * GRID_GAP + 24.0,
            4.0 * GRID_KEY + 3.0 * GRID_GAP + 24.0,
        );
        let panel_path = Path::rounded_rectangle(
            panel.position(),
            panel.size(),
            iced::border::Radius::from(18.0),
        );
        frame.fill(&panel_path, body);
        frame.stroke(
            &panel_path,
            Stroke::default().with_color(edge).with_width(2.0),
        );

        let label = |frame: &mut Frame, content: &str, at: Point, size: f32, color: Color| {
            frame.fill_text(Text {
                content: content.to_string(),
                position: at,
                color,
                size: iced::Pixels(size),
                horizontal_alignment: Horizontal::Center,
                vertical_alignment: Vertical::Center,
                ..Text::default()
            });
        };
        // The clicks stay as they are; they are named for orientation.
        label(
            &mut frame,
            "Secondary",
            Point::new(130.0, 150.0),
            12.0,
            faint,
        );
        label(&mut frame, "Primary", Point::new(250.0, 150.0), 12.0, faint);
        let wheel = Path::rounded_rectangle(
            Point::new(174.0, 84.0),
            Size::new(26.0, 56.0),
            iced::border::Radius::from(13.0),
        );
        frame.fill(&wheel, wheel_fill);
        label(
            &mut frame,
            "Thumb grid",
            Point::new(panel.center_x(), panel.y - 16.0),
            12.0,
            faint,
        );

        for (id, area, radius) in button_rects() {
            let binding = self.bindings.get(&id);
            let fill = if self.hovered == Some(id) {
                hover_fill
            } else if binding.is_some() {
                bound_fill
            } else {
                unbound_fill
            };
            let path = Path::rounded_rectangle(
                area.position(),
                area.size(),
                iced::border::Radius::from(radius),
            );
            frame.fill(&path, fill);
            if self.selected == Some(id) {
                frame.stroke(&path, Stroke::default().with_color(accent).with_width(3.0));
            }
            let caption = match binding {
                Some(action) => bind_label(Some(action)),
                None => native_label(id).to_owned(),
            };
            let size = match id {
                KeyId::NagaTiltLeft | KeyId::NagaTiltRight => 10.0,
                _ if caption.chars().count() > 4 => 9.5,
                _ => 13.0,
            };
            let color = if binding.is_some() { text_color } else { faint };
            label(&mut frame, &caption, area.center(), size, color);
            if let Some(number) = grid_number(id) {
                label(
                    &mut frame,
                    &number.to_string(),
                    Point::new(area.x + 7.0, area.y + 7.0),
                    8.0,
                    faint,
                );
            }
        }
        vec![frame.into_geometry()]
    }
}

pub fn widget(drawing: MouseDrawing) -> iced::Element<'static, Message> {
    iced::widget::canvas(drawing)
        .width(iced::Length::Fill)
        .height(iced::Length::Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensynapse_core::types::DeviceModel;

    #[test]
    fn every_naga_button_is_drawn_once() {
        let drawn: Vec<KeyId> = button_rects().into_iter().map(|(id, _, _)| id).collect();
        for key in KeyId::ALL {
            let count = drawn.iter().filter(|id| **id == key).count();
            let expected = usize::from(DeviceModel::NagaLeftHanded.has_key(key));
            assert_eq!(count, expected, "{key:?}");
        }
    }

    #[test]
    fn a_click_finds_the_button_under_it_at_any_size() {
        for size in [
            Size::new(W, H),
            Size::new(900.0, 500.0),
            Size::new(300.0, 700.0),
        ] {
            let (scale, offset) = fit(size);
            for (id, area, _) in button_rects() {
                let centre = Point::new(
                    area.center_x() * scale + offset.x,
                    area.center_y() * scale + offset.y,
                );
                assert_eq!(hit_test(centre, size), Some(id), "{size:?}");
            }
        }
        assert_eq!(hit_test(Point::new(1.0, 1.0), Size::new(W, H)), None);
    }

    #[test]
    fn unbound_buttons_name_what_they_send() {
        assert_eq!(native_label(KeyId::NagaGrid10), "0");
        assert_eq!(native_label(KeyId::NagaTopFront), "F13");
        for (id, _, _) in button_rects() {
            assert!(!native_label(id).is_empty(), "{id:?}");
        }
    }
}
