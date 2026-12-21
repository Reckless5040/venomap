//! The Orbweaver seen from above, traced from docs/artwork/orbweaver.svg,
//! with its thumb pad's four directions as labelled chips beside it. All
//! coordinates are the artwork's, for both drawing and hit testing.

use crate::draw::canvas::{
    self, alignment, Color, Frame, Op, Path, Pixels, Point, Rectangle, Size, Stroke, Text, Vector,
};
use crate::draw::trace;
use crate::theme::{self, with_opacity};
use alignment::{Horizontal, Vertical};
use std::collections::BTreeMap;
use venomap_core::labels::bind_label;
use venomap_core::types::{Action, KeyId};

/// The artwork's box, widened to the right for the direction chips.
const VIEW: (f32, f32, f32, f32) = (131.0, 167.0, 338.0, 386.0);
const MAX_SCALE: f32 = 2.8;
const FULL_OPACITY: f32 = 1.0;
const KEY_TEXT_SIZE: f32 = 12.5;
const KEY_NUMBER_SIZE: f32 = 8.5;
const CAPTION_SIZE: f32 = 11.0;
const SELECTED_GLOW_WIDTH: f32 = 4.0;
/// Text sizes in artwork units, used while the drawing is small.
const KEY_TEXT_UNITS: f32 = 8.5;
const KEY_NUMBER_UNITS: f32 = 5.6;
/// How wide a character is drawn, as a share of the text size.
const CHAR_WIDTH: f32 = 0.62;

const CHASSIS: &str = "M148 198 Q214 176 239 176 Q291 175 333 181 Q336 181 338 186 L345 199 Q350 235 342 325 L331 344 316 382 323 423 295 440 199 444 202 368 193 364 157 352 Q154 351 153 345 Q139 270 137 219 Z";
const DECK: &str =
    "M148 198 Q151 282 164 346 L201 358 Q249 353 298 359 L330 336 Q338 255 334 182 Z";
const KEY_WELL: &str =
    "M151 213 L183 208 184 201 Q246 190 329 190 L329 327 232 330 201 334 201 343 168 347 Z";
const WRIST_RAILS: &str = "M206 427 L193 453 Q247 475 316 456 L296 431 Z";
const WRIST_PAD: &str = "M165 429 Q166 423 171 427 L193 446 Q199 452 214 454 Q253 462 295 457 Q305 456 319 445 Q324 442 326 448 L333 483 Q334 489 330 494 L304 530 Q300 535 290 537 Q240 551 190 526 Q185 524 182 519 L155 478 Q151 472 154 464 Z";
const WRIST_FRONT: &str = "M159 452 L194 505 Q198 512 207 515 Q246 532 286 521 Q291 520 295 514 L328 466 332 486 Q332 490 328 495 L302 530 Q297 535 286 537 Q236 548 190 525 L184 520 155 476 Q152 471 155 464 Z";
const PALM_REST: &str = "M181 376 Q182 373 201 359 Q239 353 296 359 L313 373 325 427 302 442 Q255 450 199 437 Q177 422 171 407 Z";
const PALM_SEAM: &str = "M174 408 L184 377 202 361 Q252 356 295 361 L311 375 322 425";
const SPACEBAR: &str = "M351 401 L377 371 390 405 406 411 412 422 Q413 425 408 428 Q385 444 360 453 Q356 454 355 450 Z";
const MODULE: &str = "M303 361 L345 330 354 251 375 259 389 317 388 356 Q386 370 375 382 L351 419 Q346 426 334 429 L321 350 311 368 Z";
const MODULE_WELL: &str = "M328 365 Q328 358 336 353 L383 320 Q388 317 387 324 L386 355 Q386 365 376 379 L349 418 Q345 423 337 426 Z";
const MODULE_SEAM: &str = "M322 350 L348 331 357 253 M370 258 L384 317 344 345";
const INDICATORS: &str = "M367 281 L372 277 M370 294 L375 290 M373 307 L378 303";
const MODE_KEY: &str = "M335 375 Q331 365 340 358 L356 346 Q360 343 361 348 L362 354 Q362 358 358 361 L340 377 Q337 379 335 375 Z";

/// The part of the spacebar the thumb module leaves in view, and the mode
/// button, as polygons to click in.
const SPACEBAR_AREA: [(f32, f32); 9] = [
    (376.0, 381.0),
    (381.0, 381.0),
    (390.0, 405.0),
    (406.0, 411.0),
    (412.0, 422.0),
    (408.0, 428.0),
    (385.0, 442.0),
    (357.0, 453.0),
    (351.0, 419.0),
];
const MODE_AREA: [(f32, f32); 7] = [
    (334.0, 368.0),
    (340.0, 358.0),
    (359.0, 344.0),
    (362.0, 354.0),
    (358.0, 361.0),
    (340.0, 377.0),
    (335.0, 375.0),
];
const SPACEBAR_CAPTION: (f32, f32) = (384.0, 425.0);
const MODE_CAPTION: (f32, f32) = (348.0, 361.0);
const SPACEBAR_CAPTION_WIDTH: f32 = 38.0;
const MODE_CAPTION_WIDTH: f32 = 20.0;

/// A face key's cap and the dark rim round it, about the key's centre.
const CAP: &str = "M-10.6 -13.8 L10.6 -13.8 Q13 -13.8 13 -11.4 L13 10.3 Q13 12.7 10.6 12.7 L-10.6 12.7 Q-13 12.7 -13 10.3 L-13 -11.4 Q-13 -13.8 -10.6 -13.8 Z";
const RIM: &str = "M-12 -15.2 L12 -15.2 Q14.8 -15.2 14.8 -12.4 L14.8 12.4 Q14.8 15.2 12 15.2 L-12 15.2 Q-14.8 15.2 -14.8 12.4 L-14.8 -12.4 Q-14.8 -15.2 -12 -15.2 Z";
const CAP_HALF_WIDTH: f32 = 13.0;
const CAP_TOP: f32 = -13.8;
const CAP_BOTTOM: f32 = 12.7;
const CAP_CAPTION_WIDTH: f32 = 23.0;
const NUMBER_AT: (f32, f32) = (-10.5, -11.8);
const CAPTION_DROP: f32 = 2.0;

/// The face keys in the order the pad numbers them, 01 to 20: centre and
/// turn in degrees.
const FACE: [(KeyId, (f32, f32), f32); 20] = [
    (KeyId::Kp01, (170.0, 226.0), -7.0),
    (KeyId::Kp02, (202.0, 216.0), -6.0),
    (KeyId::Kp03, (238.0, 211.0), -4.0),
    (KeyId::Kp04, (273.0, 209.0), -3.0),
    (KeyId::Kp05, (310.0, 207.0), 0.0),
    (KeyId::Kp06, (174.0, 260.0), -6.0),
    (KeyId::Kp07, (206.0, 249.0), -6.0),
    (KeyId::Kp08, (241.0, 245.0), -4.0),
    (KeyId::Kp09, (275.0, 242.0), -3.0),
    (KeyId::Kp10, (310.0, 241.0), 0.0),
    (KeyId::Kp11, (178.0, 293.0), -6.0),
    (KeyId::Kp12, (210.0, 281.0), -5.0),
    (KeyId::Kp13, (244.0, 278.0), -4.0),
    (KeyId::Kp14, (276.0, 275.0), -2.0),
    (KeyId::Kp15, (310.0, 275.0), 0.0),
    (KeyId::Kp16, (182.0, 327.0), -6.0),
    (KeyId::Kp17, (213.0, 314.0), -5.0),
    (KeyId::Kp18, (246.0, 311.0), -3.0),
    (KeyId::Kp19, (278.0, 309.0), -2.0),
    (KeyId::Kp24, (311.0, 309.0), 0.0),
];

/// The thumb pad: its centre, its turn in degrees, and its rings outside in
/// (offset from the centre, then radii).
const PAD_CENTER: (f32, f32) = (357.0, 380.0);
const PAD_TURN: f32 = 38.0;
const PAD_RINGS: [((f32, f32), (f32, f32)); 4] = [
    ((0.0, 0.0), (14.0, 20.0)),
    ((0.0, 1.0), (12.0, 17.0)),
    ((3.0, 1.0), (10.0, 15.0)),
    ((4.0, 1.0), (8.5, 13.0)),
];

/// The direction chips: top-left corner of their 3x3 grid, chip size, gap,
/// and each direction's column, row and arrow.
const CHIPS_AT: (f32, f32) = (374.0, 184.0);
const CHIP: (f32, f32) = (28.0, 18.0);
const CHIP_GAP: f32 = 3.0;
const CHIP_RADIUS: f32 = 3.0;
const CHIP_CAPTION_WIDTH: f32 = 24.0;
const CHIPS_CAPTION_RISE: f32 = 9.0;
const CHIPS: [(KeyId, u8, u8, &str); 4] = [
    (KeyId::ThumbN, 1, 0, "\u{2191}"),
    (KeyId::ThumbW, 0, 1, "\u{2190}"),
    (KeyId::ThumbE, 2, 1, "\u{2192}"),
    (KeyId::ThumbS, 1, 2, "\u{2193}"),
];

#[derive(Debug, Clone)]
pub struct OrbweaverDrawing {
    /// The window's colours, from the desktop's palette.
    pub colors: crate::theme::Colors,
    pub bindings: BTreeMap<KeyId, Action>,
    pub selected: Option<KeyId>,
    pub hovered: Option<KeyId>,
    pub faded: bool,
}

/// `(x, y)` turned by `degrees` and moved to `center`.
fn turned((x, y): (f32, f32), center: (f32, f32), degrees: f32) -> Point {
    let (sin, cos) = degrees.to_radians().sin_cos();
    Point::new(center.0 + x * cos - y * sin, center.1 + x * sin + y * cos)
}

/// The opposite of [`turned`].
fn unturned(point: Point, center: (f32, f32), degrees: f32) -> (f32, f32) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (x, y) = (point.x - center.0, point.y - center.1);
    (x * cos + y * sin, y * cos - x * sin)
}

fn chip_rect(column: u8, row: u8) -> Rectangle {
    Rectangle::new(
        Point::new(
            CHIPS_AT.0 + f32::from(column) * (CHIP.0 + CHIP_GAP),
            CHIPS_AT.1 + f32::from(row) * (CHIP.1 + CHIP_GAP),
        ),
        Size::new(CHIP.0, CHIP.1),
    )
}

/// Whether `point` is inside a polygon: a line from it to the right crosses
/// the outline an odd number of times.
fn in_polygon(point: Point, corners: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut from = corners[corners.len() - 1];
    for &to in corners {
        if (to.1 > point.y) != (from.1 > point.y) {
            let crossing = to.0 + (point.y - to.1) * (from.0 - to.0) / (from.1 - to.1);
            if point.x < crossing {
                inside = !inside;
            }
        }
        from = to;
    }
    inside
}

/// The key under artwork point `point`, if any.
fn key_at(point: Point) -> Option<KeyId> {
    if let Some((id, ..)) = CHIPS
        .iter()
        .find(|(_, column, row, _)| chip_rect(*column, *row).contains(point))
    {
        return Some(*id);
    }
    if in_polygon(point, &MODE_AREA) {
        return Some(KeyId::Mode);
    }
    if in_polygon(point, &SPACEBAR_AREA) {
        return Some(KeyId::Kp20);
    }
    FACE.iter()
        .find(|(_, center, degrees)| {
            let (x, y) = unturned(point, *center, *degrees);
            x.abs() <= CAP_HALF_WIDTH && (CAP_TOP..=CAP_BOTTOM).contains(&y)
        })
        .map(|(id, ..)| *id)
}

/// Maps between the artwork and the canvas.
#[derive(Clone, Copy)]
struct Layout {
    scale: f32,
    offset: Vector,
}

impl Layout {
    fn new(size: Size) -> Self {
        let (_, _, w, h) = VIEW;
        let scale = (size.width / w).min(size.height / h).clamp(0.01, MAX_SCALE);
        Self {
            scale,
            offset: Vector::new(
                (size.width - w * scale) / 2.0,
                (size.height - h * scale) / 2.0,
            ),
        }
    }

    fn to_canvas(self, point: Point) -> Point {
        Point::new(
            self.offset.x + (point.x - VIEW.0) * self.scale,
            self.offset.y + (point.y - VIEW.1) * self.scale,
        )
    }

    fn to_artwork(self, point: Point) -> Point {
        Point::new(
            VIEW.0 + (point.x - self.offset.x) / self.scale,
            VIEW.1 + (point.y - self.offset.y) / self.scale,
        )
    }

    /// An artwork path on the canvas, moved down by `drop` pixels.
    fn path(self, data: &str, drop: f32) -> Path {
        trace::path(data, |x, y| {
            self.to_canvas(Point::new(x, y)) + Vector::new(0.0, drop)
        })
    }

    /// A path drawn about a turned key's centre.
    fn key_path(self, data: &str, center: (f32, f32), degrees: f32, drop: f32) -> Path {
        trace::path(data, |x, y| {
            self.to_canvas(turned((x, y), center, degrees)) + Vector::new(0.0, drop)
        })
    }
}

/// Where a cap's caption goes, how wide it may be, and what the cap shows
/// while it has no binding.
struct Caption {
    at: Point,
    width: f32,
    unbound: &'static str,
}

impl OrbweaverDrawing {
    fn opacity(&self) -> f32 {
        if self.faded {
            theme::DISCONNECTED_OPACITY
        } else {
            FULL_OPACITY
        }
    }

    fn fade(&self, color: Color) -> Color {
        with_opacity(color, self.opacity())
    }

    fn fade_text(&self, color: Color) -> Color {
        with_opacity(color, self.colors.label_opacity(self.opacity()))
    }

    /// Draws one key cap the way the other keypads draw theirs. `shape`
    /// builds its outline, moved down by a drop.
    fn draw_cap(
        &self,
        frame: &mut Frame,
        layout: Layout,
        id: KeyId,
        shape: impl Fn(f32) -> Path,
        caption: Caption,
    ) {
        let binding = self.bindings.get(&id);
        let fill = if self.hovered == Some(id) {
            self.colors.key_hover
        } else if binding.is_some() {
            self.colors.key
        } else {
            self.colors.key_unbound
        };
        let cap = shape(0.0);
        frame.fill(
            &shape(theme::CAP_SHADOW_DROP),
            self.fade(self.colors.cap_shadow),
        );
        frame.fill(&cap, self.fade(fill));
        let mut outline = |color, width| {
            frame.stroke(
                &cap,
                Stroke::default()
                    .with_color(self.fade(color))
                    .with_width(width),
            );
        };
        outline(self.colors.cap_edge, theme::BORDER_HAIRLINE);
        if self.selected == Some(id) {
            outline(self.colors.accent_soft, SELECTED_GLOW_WIDTH);
            outline(self.colors.accent, theme::BORDER_SELECTED);
        }
        let bound = bind_label(binding);
        let (text, color) = if bound.is_empty() {
            (caption.unbound, self.colors.text_faint)
        } else {
            (bound.as_str(), self.colors.text)
        };
        if text.is_empty() {
            return;
        }
        let fits = caption.width * layout.scale / (text.chars().count() as f32 * CHAR_WIDTH);
        let size = KEY_TEXT_SIZE.min(KEY_TEXT_UNITS * layout.scale).min(fits);
        self.label(frame, text, layout.to_canvas(caption.at), size, color);
    }

    fn label(&self, frame: &mut Frame, text: &str, at: Point, size: f32, color: Color) {
        frame.fill_text(Text {
            content: text.to_owned(),
            position: at,
            color: self.fade_text(color),
            size: Pixels(size),
            horizontal_alignment: Horizontal::Center,
            vertical_alignment: Vertical::Center,
        });
    }

    fn draw_body(&self, frame: &mut Frame, layout: Layout) {
        let c = &self.colors;
        for (data, fill, edge) in [
            (CHASSIS, c.surface, c.line_strong),
            (DECK, c.background, c.line),
            (KEY_WELL, c.cap_shadow, c.line),
            (WRIST_RAILS, c.background, c.line_strong),
            (WRIST_PAD, c.surface, c.line_strong),
            (WRIST_FRONT, c.background, c.line),
            (PALM_REST, c.surface, c.line_strong),
        ] {
            self.shape(frame, &layout.path(data, 0.0), fill, edge);
        }
        self.line(frame, &layout.path(PALM_SEAM, 0.0), c.line);
    }

    fn shape(&self, frame: &mut Frame, path: &Path, fill: Color, edge: Color) {
        frame.fill(path, self.fade(fill));
        self.line(frame, path, edge);
    }

    fn line(&self, frame: &mut Frame, path: &Path, color: Color) {
        frame.stroke(
            path,
            Stroke::default()
                .with_color(self.fade(color))
                .with_width(theme::BORDER_HAIRLINE),
        );
    }

    fn draw_face(&self, frame: &mut Frame, layout: Layout) {
        for (index, (id, center, degrees)) in FACE.into_iter().enumerate() {
            frame.fill(
                &layout.key_path(RIM, center, degrees, 0.0),
                self.fade(self.colors.background),
            );
            self.draw_cap(
                frame,
                layout,
                id,
                |drop| layout.key_path(CAP, center, degrees, drop),
                Caption {
                    at: turned((0.0, CAPTION_DROP), center, degrees),
                    width: CAP_CAPTION_WIDTH,
                    unbound: "",
                },
            );
            frame.fill_text(Text {
                content: format!("{:02}", index + 1),
                position: layout.to_canvas(turned(NUMBER_AT, center, degrees)),
                color: self.fade_text(self.colors.text_faint),
                size: Pixels(KEY_NUMBER_SIZE.min(KEY_NUMBER_UNITS * layout.scale)),
                horizontal_alignment: Horizontal::Left,
                vertical_alignment: Vertical::Top,
            });
        }
    }

    fn draw_thumb_module(&self, frame: &mut Frame, layout: Layout) {
        let c = &self.colors;
        // The spacebar runs under the module, so it is drawn first.
        self.draw_cap(
            frame,
            layout,
            KeyId::Kp20,
            |drop| layout.path(SPACEBAR, drop),
            Caption {
                at: Point::new(SPACEBAR_CAPTION.0, SPACEBAR_CAPTION.1),
                width: SPACEBAR_CAPTION_WIDTH,
                unbound: "",
            },
        );
        self.shape(frame, &layout.path(MODULE, 0.0), c.surface, c.line_strong);
        self.shape(frame, &layout.path(MODULE_WELL, 0.0), c.background, c.line);
        self.line(frame, &layout.path(MODULE_SEAM, 0.0), c.line);
        self.line(frame, &layout.path(INDICATORS, 0.0), c.line_strong);
        for (index, (offset, radii)) in PAD_RINGS.into_iter().enumerate() {
            let fill = if index % 2 == 0 {
                c.background
            } else {
                c.raised
            };
            let ring = Path::new(|builder| {
                builder.ellipse(canvas::path::arc::Elliptical {
                    center: layout.to_canvas(turned(offset, PAD_CENTER, PAD_TURN)),
                    radii: Vector::new(radii.0 * layout.scale, radii.1 * layout.scale),
                    rotation: canvas::Radians(PAD_TURN.to_radians()),
                    start_angle: canvas::Radians(0.0),
                    end_angle: canvas::Radians(std::f32::consts::TAU),
                });
            });
            self.shape(frame, &ring, fill, c.line_strong);
        }
        self.draw_cap(
            frame,
            layout,
            KeyId::Mode,
            |drop| layout.path(MODE_KEY, drop),
            Caption {
                at: Point::new(MODE_CAPTION.0, MODE_CAPTION.1),
                width: MODE_CAPTION_WIDTH,
                unbound: theme::MODE_LABEL,
            },
        );
    }

    /// The direction chips, and a line from them to the thumb pad.
    fn draw_chips(&self, frame: &mut Frame, layout: Layout) {
        let (top, bottom) = (chip_rect(1, 0), chip_rect(1, 2));
        let direction_selected = self.selected.is_some_and(KeyId::is_cardinal_thumb);
        let leader = if direction_selected {
            self.colors.accent
        } else {
            self.colors.line
        };
        self.line(
            frame,
            &Path::line(
                layout.to_canvas(Point::new(bottom.center_x(), bottom.y + bottom.height)),
                layout.to_canvas(Point::new(PAD_CENTER.0, PAD_CENTER.1)),
            ),
            leader,
        );
        self.label(
            frame,
            theme::ORBWEAVER_PAD_CAPTION,
            layout.to_canvas(Point::new(top.center_x(), top.y - CHIPS_CAPTION_RISE)),
            CAPTION_SIZE.min(KEY_TEXT_UNITS * layout.scale),
            self.colors.text_faint,
        );
        for (id, column, row, arrow) in CHIPS {
            let chip = chip_rect(column, row);
            self.draw_cap(
                frame,
                layout,
                id,
                |drop| {
                    Path::rounded_rectangle(
                        layout.to_canvas(chip.position()) + Vector::new(0.0, drop),
                        Size::new(chip.width * layout.scale, chip.height * layout.scale),
                        canvas::border::Radius::from(CHIP_RADIUS * layout.scale),
                    )
                },
                Caption {
                    at: chip.center(),
                    width: CHIP_CAPTION_WIDTH,
                    unbound: arrow,
                },
            );
        }
    }

    pub fn draw(&self, bounds: Rectangle) -> Vec<Op> {
        let layout = Layout::new(bounds.size());
        let mut frame = Frame::new(bounds.size());
        self.draw_body(&mut frame, layout);
        self.draw_face(&mut frame, layout);
        self.draw_thumb_module(&mut frame, layout);
        self.draw_chips(&mut frame, layout);
        frame.into_ops()
    }
}

pub fn hit_test(point: Point, size: Size) -> Option<KeyId> {
    key_at(Layout::new(size).to_artwork(point))
}

#[cfg(test)]
mod tests {
    use super::*;
    use venomap_core::types::DeviceModel;

    /// Every key drawn, and a point on it: where its caption goes.
    fn drawn() -> Vec<(KeyId, Point)> {
        let mut keys: Vec<_> = FACE
            .iter()
            .map(|(id, center, _)| (*id, Point::new(center.0, center.1)))
            .collect();
        keys.push((
            KeyId::Kp20,
            Point::new(SPACEBAR_CAPTION.0, SPACEBAR_CAPTION.1),
        ));
        keys.push((KeyId::Mode, Point::new(MODE_CAPTION.0, MODE_CAPTION.1)));
        keys.extend(
            CHIPS
                .iter()
                .map(|(id, column, row, _)| (*id, chip_rect(*column, *row).center())),
        );
        keys
    }

    #[test]
    fn every_key_the_pad_has_is_drawn_once() {
        for model in [DeviceModel::Orbweaver, DeviceModel::OrbweaverChroma] {
            for key in KeyId::ALL {
                let count = drawn().iter().filter(|(id, _)| *id == key).count();
                assert_eq!(count, usize::from(model.has_key(key)), "{key:?}");
            }
        }
    }

    #[test]
    fn a_click_finds_the_key_under_it_at_any_size() {
        for size in [
            Size::new(624.0, 600.0),
            Size::new(1400.0, 1200.0),
            Size::new(300.0, 500.0),
        ] {
            let layout = Layout::new(size);
            for (id, at) in drawn() {
                assert_eq!(hit_test(layout.to_canvas(at), size), Some(id), "{size:?}");
            }
            let thumb_pad = Point::new(PAD_CENTER.0, PAD_CENTER.1);
            assert_eq!(hit_test(layout.to_canvas(thumb_pad), size), None);
        }
    }

    #[test]
    fn a_turned_key_is_hit_at_its_corners_and_not_past_them() {
        for (id, center, degrees) in FACE {
            let inside = turned((CAP_HALF_WIDTH - 0.5, CAP_BOTTOM - 0.5), center, degrees);
            assert_eq!(key_at(inside), Some(id));
            let outside = turned((CAP_HALF_WIDTH + 0.5, 0.0), center, degrees);
            assert_ne!(key_at(outside), Some(id));
        }
    }

    #[test]
    fn everything_drawn_lies_inside_the_view() {
        let (x, y, w, h) = VIEW;
        for data in [
            CHASSIS,
            DECK,
            KEY_WELL,
            WRIST_RAILS,
            WRIST_PAD,
            WRIST_FRONT,
            PALM_REST,
            PALM_SEAM,
            SPACEBAR,
            MODULE,
            MODULE_WELL,
            MODULE_SEAM,
            INDICATORS,
            MODE_KEY,
        ] {
            for (px, py) in trace::points(data) {
                assert!(
                    px >= x && px <= x + w && py >= y && py <= y + h,
                    "{px},{py}"
                );
            }
        }
        let last = chip_rect(2, 2);
        assert!(last.x + last.width < x + w);
    }
}
