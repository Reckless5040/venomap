//! A top-down drawing of a mouse with clickable buttons, for devices whose
//! spec says they are mice. Today that is the Naga Left-Handed: its thumb
//! grid sits on the right, where a left thumb rests.
//!
//! The mouse itself is traced from a top view (body, clicks, wheel, the
//! buttons behind it and the side plate). Its real buttons are too small to
//! carry a label, so each one also has a labelled chip beside the mouse,
//! joined to it by a leader line; the thumb grid is shown as a keypad panel
//! next to the side plate. A button can be picked on the mouse or by its
//! chip.

use crate::app::Message;
use crate::theme::{self, with_opacity};
use iced::alignment::{Horizontal, Vertical};
use iced::mouse;
use iced::widget::canvas::{self, path, Frame, Geometry, Path, Program, Stroke, Text};
use iced::{Color, Point, Radians, Rectangle, Renderer, Size, Theme, Vector};
use opensynapse_core::labels::bind_label;
use opensynapse_core::types::{Action, KeyId};
use std::collections::BTreeMap;

/// The drawing's own coordinate space; it is scaled to fit the widget.
const W: f32 = 530.0;
const H: f32 = 452.0;
const GRID_KEY: f32 = 38.0;
const GRID_GAP: f32 = 7.0;
const GRID_X: f32 = 382.0;
const GRID_Y: f32 = 132.0;
const GRID_COLUMNS: usize = 3;
const FULL_OPACITY: f32 = 1.0;

/// How the traced top view (in its own units) is placed in the drawing: the
/// trace's point `TRACE_ORIGIN` lands on `MOUSE_ORIGIN`, scaled by
/// `TRACE_SCALE`.
const TRACE_SCALE: f32 = 0.45;
const TRACE_ORIGIN: (f32, f32) = (239.0, 132.0);
const MOUSE_ORIGIN: (f32, f32) = (110.0, 20.0);

const CHIP_W: f32 = 72.0;
const CHIP_H: f32 = 28.0;
const CHIP_LEFT_X: f32 = 8.0;
const CHIP_RIGHT_X: f32 = 370.0;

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

// The traced top view, in trace units. Paths use absolute M, L, C and Z.
const BODY: &str = "M527,132 C600,130 660,150 690,165 C712,175 728,195 735,215 \
    C745,240 750,280 753,320 L755,360 C755,420 750,460 748,470 L748,700 \
    C745,730 735,760 728,785 C715,830 700,870 678,900 C650,940 600,975 530,980 \
    C460,982 400,960 368,920 C330,880 300,830 280,780 C262,730 245,680 240,620 \
    L239,480 C239,440 242,400 248,380 C258,365 280,350 300,330 \
    C310,310 318,270 320,240 C322,215 330,195 350,180 C400,155 460,135 527,132 Z";
const CONTOURS: [&str; 2] = [
    "M318,350 C302,450 298,560 308,660 C320,750 360,830 420,900",
    "M702,470 L702,700 C698,760 682,820 650,870",
];
const CLICK_LEFT: &str =
    "M350,182 C400,160 450,145 490,138 L490,545 C440,549 380,550 342,540 C339,420 338,280 350,182 Z";
const CLICK_RIGHT: &str = "M565,133 C610,137 660,150 690,165 L700,176 C703,280 703,400 699,470 \
    C696,500 693,520 691,540 C650,550 600,549 565,545 Z";
const RIDGE: &str = "M490,138 L565,134 L565,395 C565,401 553,403 553,411 L553,552 \
    C553,561 546,566 538,566 L513,566 C505,566 498,561 498,552 L498,411 \
    C498,403 490,401 490,395 Z";
const TILT_LEFT_CHEVRON: &str = "M472,302 L464,312 L472,322";
const TILT_RIGHT_CHEVRON: &str = "M578,302 L586,312 L578,322";
/// The wheel: x, y, width, height, corner radius.
const WHEEL: (f32, f32, f32, f32, f32) = (500.0, 236.0, 50.0, 154.0, 10.0);
const WHEEL_TREAD_FIRST_Y: f32 = 252.0;
const WHEEL_TREAD_STEP: f32 = 11.0;
const WHEEL_TREADS: usize = 12;
/// The wheel's two light strips, as x positions spanning `WHEEL_LED_Y`.
const WHEEL_LED_X: [f32; 2] = [496.0, 554.0];
const WHEEL_LED_Y: (f32, f32) = (246.0, 380.0);
/// The logo light: centre and radii.
const LOGO_LED: (f32, f32, f32, f32) = (510.0, 805.0, 62.0, 56.0);
/// The side plate's buttons in trace order (later ones sit on top), one per
/// grid key: x, y, width, height. Column 1 sticks out furthest.
const SIDE_PLATE: [(f32, f32, f32, f32); 12] = [
    (746.0, 466.0, 15.0, 40.0),
    (733.0, 456.0, 22.0, 50.0),
    (707.0, 446.0, 34.0, 57.0),
    (746.0, 530.0, 15.0, 40.0),
    (733.0, 520.0, 22.0, 50.0),
    (707.0, 510.0, 34.0, 57.0),
    (746.0, 595.0, 15.0, 40.0),
    (733.0, 585.0, 22.0, 50.0),
    (707.0, 575.0, 34.0, 57.0),
    (746.0, 660.0, 15.0, 40.0),
    (733.0, 650.0, 22.0, 50.0),
    (707.0, 640.0, 34.0, 57.0),
];
const SIDE_PLATE_RADIUS: f32 = 8.0;
/// Where the leader to the thumb grid panel leaves the side plate.
const SIDE_PLATE_ANCHOR: (f32, f32) = (761.0, 571.0);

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

/// A point of the traced top view, in drawing space.
fn at(x: f32, y: f32) -> Point {
    Point::new(
        MOUSE_ORIGIN.0 + (x - TRACE_ORIGIN.0) * TRACE_SCALE,
        MOUSE_ORIGIN.1 + (y - TRACE_ORIGIN.1) * TRACE_SCALE,
    )
}

/// A rectangle of the traced top view, in drawing space.
fn traced_rect(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
    Rectangle::new(at(x, y), Size::new(w * TRACE_SCALE, h * TRACE_SCALE))
}

/// Builds a path from SVG path data that uses only absolute M, L, C and Z,
/// mapping each point from trace units into drawing space.
fn traced_path(data: &str) -> Path {
    let mut numbers = Vec::new();
    let mut commands = Vec::new();
    let mut token = String::new();
    let flush = |token: &mut String, numbers: &mut Vec<f32>| {
        if !token.is_empty() {
            numbers.push(token.parse().unwrap_or(0.0));
            token.clear();
        }
    };
    for ch in data.chars() {
        match ch {
            'M' | 'L' | 'C' | 'Z' => {
                flush(&mut token, &mut numbers);
                commands.push((ch, numbers.len()));
            }
            '0'..='9' | '.' | '-' => {
                if ch == '-' {
                    flush(&mut token, &mut numbers);
                }
                token.push(ch);
            }
            _ => flush(&mut token, &mut numbers),
        }
    }
    flush(&mut token, &mut numbers);

    Path::new(|builder| {
        for (index, (command, start)) in commands.iter().enumerate() {
            let end = commands
                .get(index + 1)
                .map_or(numbers.len(), |(_, next)| *next);
            let args = &numbers[*start..end];
            let point = |i: usize| at(args[i], args[i + 1]);
            match command {
                'M' if args.len() >= 2 => {
                    builder.move_to(point(0));
                    for i in (2..args.len().saturating_sub(1)).step_by(2) {
                        builder.line_to(point(i));
                    }
                }
                'L' => {
                    for i in (0..args.len().saturating_sub(1)).step_by(2) {
                        builder.line_to(point(i));
                    }
                }
                'C' => {
                    for i in (0..args.len().saturating_sub(5)).step_by(6) {
                        builder.bezier_curve_to(point(i), point(i + 2), point(i + 4));
                    }
                }
                'Z' => builder.close(),
                _ => {}
            }
        }
    })
}

/// A button that sits on the mouse: its label chip beside the mouse, its
/// own area on the mouse, and the point on the mouse its leader runs to.
struct OnMouse {
    id: KeyId,
    chip: Rectangle,
    area: Rectangle,
    anchor: Point,
}

fn on_mouse_buttons() -> [OnMouse; 4] {
    let left_chip = |center_y: f32| rect(CHIP_LEFT_X, center_y - CHIP_H / 2.0, CHIP_W, CHIP_H);
    [
        OnMouse {
            id: KeyId::NagaTiltLeft,
            chip: left_chip(at(0.0, 312.0).y),
            area: traced_rect(452.0, 296.0, 30.0, 32.0),
            anchor: at(464.0, 312.0),
        },
        OnMouse {
            id: KeyId::NagaTiltRight,
            chip: rect(CHIP_RIGHT_X, 40.0, CHIP_W, CHIP_H),
            area: traced_rect(568.0, 296.0, 30.0, 32.0),
            anchor: at(586.0, 312.0),
        },
        OnMouse {
            id: KeyId::NagaTopFront,
            chip: left_chip(at(0.0, 442.0).y),
            area: traced_rect(506.0, 406.0, 38.0, 72.0),
            anchor: at(506.0, 442.0),
        },
        OnMouse {
            id: KeyId::NagaTopBack,
            chip: left_chip(at(0.0, 518.0).y),
            area: traced_rect(506.0, 483.0, 38.0, 70.0),
            anchor: at(506.0, 518.0),
        },
    ]
}

/// The thumb grid's side panel, around its keys.
fn grid_panel() -> Rectangle {
    rect(
        GRID_X - 12.0,
        GRID_Y - 12.0,
        3.0 * GRID_KEY + 2.0 * GRID_GAP + 24.0,
        4.0 * GRID_KEY + 3.0 * GRID_GAP + 24.0,
    )
}

/// Each button's labelled area (its chip, its grid key, or the pill for the
/// button underneath), in drawing space, with its corner radius. Every
/// button has exactly one.
fn button_rects() -> Vec<(KeyId, Rectangle, f32)> {
    let mut out: Vec<(KeyId, Rectangle, f32)> = on_mouse_buttons()
        .into_iter()
        .map(|button| (button.id, button.chip, 8.0))
        .collect();
    // The button underneath cannot be seen from the top; it gets a pill
    // below the mouse.
    out.push((KeyId::NagaBottom, rect(172.0, 414.0, 120.0, 30.0), 15.0));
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

/// The buttons' own areas on the drawn mouse, topmost first, so a click on
/// the mouse picks the button as well as a click on its label does.
fn mouse_areas() -> Vec<(KeyId, Rectangle)> {
    let mut out: Vec<(KeyId, Rectangle)> = on_mouse_buttons()
        .into_iter()
        .map(|button| (button.id, button.area))
        .collect();
    for (index, (x, y, w, h)) in SIDE_PLATE.iter().enumerate().rev() {
        out.push((GRID[index], traced_rect(*x, *y, *w, *h)));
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
        .map(|(id, area, _)| (id, area))
        .chain(mouse_areas())
        .find(|(_, area)| area.contains(local))
        .map(|(id, _)| id)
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
        let recess = with_opacity(theme::COLOR_BACKGROUND, opacity);
        let edge = with_opacity(theme::COLOR_LINE_STRONG, opacity);
        let seam = with_opacity(theme::COLOR_LINE, opacity);
        let wheel_fill = with_opacity(theme::COLOR_RAISED, opacity);
        let bound_fill = with_opacity(theme::COLOR_KEY, opacity);
        let unbound_fill = with_opacity(theme::COLOR_KEY_UNBOUND, opacity);
        let hover_fill = with_opacity(theme::COLOR_KEY_HOVER, opacity);
        let text_color = with_opacity(theme::COLOR_TEXT, opacity);
        let faint = with_opacity(theme::COLOR_TEXT_FAINT, opacity);
        let accent = with_opacity(theme::COLOR_ACCENT, opacity);
        let light = with_opacity(theme::COLOR_ACCENT_SOFT, opacity);

        let fill_for = |id: KeyId| {
            if self.hovered == Some(id) {
                hover_fill
            } else if self.bindings.contains_key(&id) {
                bound_fill
            } else {
                unbound_fill
            }
        };
        let outline_for = |id: KeyId| {
            if self.selected == Some(id) {
                Stroke::default().with_color(accent).with_width(2.5)
            } else {
                Stroke::default().with_color(edge).with_width(1.0)
            }
        };

        let mut frame = Frame::new(renderer, bounds.size());
        let (scale, offset) = fit(bounds.size());
        frame.translate(offset);
        frame.scale(scale);

        // The mouse, traced from a top view.
        let body_path = traced_path(BODY);
        frame.fill(&body_path, body);
        frame.stroke(
            &body_path,
            Stroke::default().with_color(edge).with_width(2.0),
        );
        for contour in CONTOURS {
            frame.stroke(
                &traced_path(contour),
                Stroke::default().with_color(seam).with_width(1.0),
            );
        }
        for click in [CLICK_LEFT, CLICK_RIGHT] {
            let path = traced_path(click);
            frame.fill(&path, body);
            frame.stroke(&path, Stroke::default().with_color(edge).with_width(1.0));
        }
        let ridge = traced_path(RIDGE);
        frame.fill(&ridge, recess);
        frame.stroke(&ridge, Stroke::default().with_color(edge).with_width(1.0));

        let (wx, wy, ww, wh, wr) = WHEEL;
        let wheel_area = traced_rect(wx, wy, ww, wh);
        let wheel = Path::rounded_rectangle(
            wheel_area.position(),
            wheel_area.size(),
            iced::border::Radius::from(wr * TRACE_SCALE),
        );
        frame.fill(&wheel, wheel_fill);
        frame.stroke(&wheel, Stroke::default().with_color(edge).with_width(1.0));
        for tread in 0..WHEEL_TREADS {
            let y = WHEEL_TREAD_FIRST_Y + tread as f32 * WHEEL_TREAD_STEP;
            frame.stroke(
                &Path::line(at(wx + 7.0, y), at(wx + ww - 7.0, y)),
                Stroke::default().with_color(seam).with_width(0.8),
            );
        }
        for x in WHEEL_LED_X {
            frame.stroke(
                &Path::line(at(x, WHEEL_LED_Y.0), at(x, WHEEL_LED_Y.1)),
                Stroke::default().with_color(light).with_width(1.8),
            );
        }
        let (lx, ly, lrx, lry) = LOGO_LED;
        let logo = Path::new(|builder| {
            builder.ellipse(path::arc::Elliptical {
                center: at(lx, ly),
                radii: Vector::new(lrx * TRACE_SCALE, lry * TRACE_SCALE),
                rotation: Radians(0.0),
                start_angle: Radians(0.0),
                end_angle: Radians(std::f32::consts::TAU),
            });
        });
        frame.stroke(&logo, Stroke::default().with_color(light).with_width(1.5));

        // The side plate: each button lights with its key in the panel.
        for (index, (x, y, w, h)) in SIDE_PLATE.iter().enumerate() {
            let id = GRID[index];
            let area = traced_rect(*x, *y, *w, *h);
            let path = Path::rounded_rectangle(
                area.position(),
                area.size(),
                iced::border::Radius::from(SIDE_PLATE_RADIUS * TRACE_SCALE),
            );
            frame.fill(&path, fill_for(id));
            frame.stroke(&path, outline_for(id));
        }

        // The buttons on the mouse, and the leaders to their chips.
        for button in on_mouse_buttons() {
            let id = button.id;
            match id {
                KeyId::NagaTiltLeft | KeyId::NagaTiltRight => {
                    let chevron = if id == KeyId::NagaTiltLeft {
                        TILT_LEFT_CHEVRON
                    } else {
                        TILT_RIGHT_CHEVRON
                    };
                    let color = if self.selected == Some(id) {
                        accent
                    } else if self.hovered == Some(id) {
                        text_color
                    } else {
                        faint
                    };
                    frame.stroke(
                        &traced_path(chevron),
                        Stroke::default().with_color(color).with_width(1.8),
                    );
                }
                _ => {
                    let path = Path::rounded_rectangle(
                        button.area.position(),
                        button.area.size(),
                        iced::border::Radius::from(7.0 * TRACE_SCALE),
                    );
                    frame.fill(&path, fill_for(id));
                    frame.stroke(&path, outline_for(id));
                }
            }
            let chip_side = if button.chip.x < button.anchor.x {
                Point::new(button.chip.x + button.chip.width, button.chip.center_y())
            } else {
                Point::new(button.chip.x, button.chip.center_y())
            };
            let leader = if self.selected == Some(id) { accent } else { seam };
            frame.stroke(
                &Path::line(chip_side, button.anchor),
                Stroke::default().with_color(leader).with_width(1.0),
            );
            frame.fill(&Path::circle(button.anchor, 1.8), leader);
        }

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
        label(&mut frame, "Secondary", at(420.0, 205.0), 11.0, faint);
        label(&mut frame, "Primary", at(630.0, 205.0), 11.0, faint);

        // The thumb grid's panel, joined to the side plate.
        let panel = grid_panel();
        let plate = at(SIDE_PLATE_ANCHOR.0, SIDE_PLATE_ANCHOR.1);
        frame.stroke(
            &Path::line(plate, Point::new(panel.x, plate.y)),
            Stroke::default().with_color(seam).with_width(1.0),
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
        label(
            &mut frame,
            "Thumb grid",
            Point::new(panel.center_x(), panel.y - 16.0),
            12.0,
            faint,
        );

        for (id, area, radius) in button_rects() {
            let binding = self.bindings.get(&id);
            let path = Path::rounded_rectangle(
                area.position(),
                area.size(),
                iced::border::Radius::from(radius),
            );
            frame.fill(&path, fill_for(id));
            if self.selected == Some(id) {
                frame.stroke(&path, Stroke::default().with_color(accent).with_width(3.0));
            }
            let caption = match binding {
                Some(action) => bind_label(Some(action)),
                None => native_label(id).to_owned(),
            };
            let size = if caption.chars().count() > 4 && grid_number(id).is_some() {
                9.5
            } else if caption.chars().count() > 8 {
                10.0
            } else {
                13.0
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
    fn a_click_on_the_mouse_picks_the_button_there() {
        let size = Size::new(W, H);
        for button in on_mouse_buttons() {
            assert_eq!(hit_test(button.area.center(), size), Some(button.id));
        }
        // The visible end of each side plate button, the part no later
        // button covers, picks that button.
        for (index, (x, y, w, h)) in SIDE_PLATE.iter().enumerate() {
            let visible = at(x + w - 2.0, y + h - 2.0);
            assert_eq!(hit_test(visible, size), Some(GRID[index]), "side {}", index + 1);
        }
        // The wheel and the clicks pick nothing.
        assert_eq!(hit_test(at(525.0, 330.0), size), None);
        assert_eq!(hit_test(at(400.0, 400.0), size), None);
    }

    #[test]
    fn nothing_leaves_the_drawing_or_overlaps() {
        let whole = rect(0.0, 0.0, W, H);
        let labelled = button_rects();
        for (id, area, _) in &labelled {
            assert!(
                whole.contains(area.position())
                    && whole.contains(Point::new(area.x + area.width, area.y + area.height)),
                "{id:?} leaves the drawing"
            );
            for (other, other_area, _) in &labelled {
                if other != id {
                    assert!(area.intersection(other_area).is_none(), "{id:?} / {other:?}");
                }
            }
            for (_, mouse_area) in mouse_areas() {
                assert!(area.intersection(&mouse_area).is_none(), "{id:?} covers the mouse");
            }
        }
        let mouse = [at(239.0, 132.0), at(761.0, 980.0)];
        for corner in mouse {
            assert!(whole.contains(corner), "the mouse leaves the drawing");
        }
        assert!(grid_panel().x > at(761.0, 0.0).x, "the panel clears the side plate");
    }

    #[test]
    fn traced_paths_parse_every_point() {
        // Smoke test: building every traced path does not panic.
        for data in [BODY, CLICK_LEFT, CLICK_RIGHT, RIDGE, TILT_LEFT_CHEVRON, TILT_RIGHT_CHEVRON]
            .into_iter()
            .chain(CONTOURS)
        {
            let _ = traced_path(data);
        }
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
