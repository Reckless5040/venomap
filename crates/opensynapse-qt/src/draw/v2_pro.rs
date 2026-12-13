//! The Tartarus V2 Pro's Keys tab drawing, traced from top views of the pad:
//! the key deck with its 27 keys where they sit, the wrist rest, the
//! profile lights, and the thumb module (three round buttons and the stick)
//! under the deck's slanted corner, where it sits on the real pad.
//!
//! Keys and thumb buttons carry their own labels. The stick's cap is its
//! click; each quarter of the ring round it is one direction. The quarters
//! are too thin to label, so the four directions also have a small d-pad of
//! labelled chips beside the stick. A direction can be picked on either.

use crate::draw::canvas::path::arc::Elliptical;
use crate::draw::canvas::{
    self, alignment, Color, Frame, Op, Path, Pixels, Point, Radians, Rectangle, Size, Stroke, Text,
    Vector,
};
use crate::draw::trace;
use crate::theme::{self, with_opacity};
use alignment::{Horizontal, Vertical};
use opensynapse_core::labels::{bind_label, V2_PRO_ROWS};
use opensynapse_core::types::{Action, KeyId, StickMode};
use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_4, TAU};

/// The part of the deck's trace that is drawn (x, y, width, height), in the
/// deck trace's units. Everything else is placed in these units too.
const VIEW: (f32, f32, f32, f32) = (-6.0, 116.0, 941.0, 894.0);
/// How far the drawing may grow past one deck unit per pixel.
const MAX_SCALE: f32 = 1.15;

const KEY_TEXT_SIZE: f32 = 12.5;
const KEY_NUMBER_SIZE: f32 = 8.5;
const NUMBER_INSET: f32 = 5.0;
const CAPTION_SIZE: f32 = 11.0;
const GLYPH_SIZE: f32 = 13.0;
const SELECTED_GLOW_WIDTH: f32 = 4.0;

// The key deck, in deck units. Paths use absolute M, L, Q, C and Z.
const DECK: &str = "M14,124 L620,124 Q633,124 633,138 L633,470 L600,558 L584,600 L528,650 \
    L482,690 L470,625 L128,625 L79,625 L40,606 L10,586 Q1,578 1,562 L1,138 Q1,124 14,124 Z";
const DECK_PLATE: &str = "M34,145 L583,145 Q593,145 593,155 L593,448 L505,593 L34,593 \
    Q24,593 24,583 L24,155 Q24,145 34,145 Z";
const UNDERGLOW: &str = "M51,172 L560,172 L560,431 L537,478 L505,478 L432,555 L51,555 Z";
const WRIST_REST: &str = "M132,600 C250,576 400,576 466,596 C478,630 478,665 477,700 \
    C486,745 490,800 490,850 C488,905 466,955 429,980 C380,998 330,1000 260,999 \
    C200,998 145,992 123,980 C95,955 75,920 70,870 C72,820 90,740 115,700 \
    C120,670 126,640 132,600 Z";
const WRIST_SEAM: &str = "M108,730 C200,690 400,690 496,740";
/// The two grips on the wrist rest's edge: x, y, width, height.
const WRIST_GRIPS: [(f32, f32, f32, f32); 2] =
    [(487.0, 740.0, 12.0, 60.0), (487.0, 840.0, 12.0, 52.0)];
/// The profile lights on the deck's right edge: the strip, its three lights
/// and the light bar under them. None of them is a button.
const PROFILE_STRIP: (f32, f32, f32, f32) = (603.0, 200.0, 20.0, 214.0);
const PROFILE_LIGHTS: [(f32, f32); 3] = [(613.0, 232.0), (613.0, 249.0), (613.0, 266.0)];
const PROFILE_LIGHT_RADIUS: f32 = 3.0;
const PROFILE_BAR: (f32, f32, f32, f32) = (606.0, 300.0, 14.0, 108.0);

/// The 27 keys in the order the pad numbers them (along the rows), as x, y,
/// width and height. Keys 23 and 27 are not rectangles: these are their
/// bounds, and their outlines are below.
const KEYS: [(f32, f32, f32, f32); 27] = [
    (60.0, 181.0, 115.0, 61.0),
    (195.0, 181.0, 57.0, 61.0),
    (272.0, 181.0, 56.0, 61.0),
    (348.0, 181.0, 54.0, 61.0),
    (422.0, 181.0, 56.0, 61.0),
    (498.0, 181.0, 54.0, 61.0),
    (60.0, 259.0, 115.0, 58.0),
    (195.0, 259.0, 57.0, 58.0),
    (272.0, 259.0, 56.0, 58.0),
    (348.0, 259.0, 54.0, 58.0),
    (422.0, 259.0, 56.0, 58.0),
    (498.0, 259.0, 54.0, 58.0),
    (60.0, 334.0, 115.0, 58.0),
    (195.0, 334.0, 57.0, 58.0),
    (272.0, 334.0, 56.0, 58.0),
    (348.0, 334.0, 54.0, 58.0),
    (422.0, 334.0, 56.0, 58.0),
    (498.0, 334.0, 54.0, 58.0),
    (60.0, 409.0, 115.0, 60.0),
    (195.0, 409.0, 57.0, 60.0),
    (272.0, 409.0, 56.0, 60.0),
    (348.0, 409.0, 54.0, 60.0),
    (422.0, 409.0, 126.0, 60.0),
    (60.0, 486.0, 115.0, 61.0),
    (195.0, 486.0, 57.0, 61.0),
    (272.0, 486.0, 56.0, 61.0),
    (348.0, 486.0, 140.0, 60.0),
];
const KEY_RADIUS: f32 = 6.0;
const KEY_23: &str = "M428,409 L542,409 Q548,409 548,415 L548,430 L528,469 L428,469 \
    Q422,469 422,463 L422,415 Q422,409 428,409 Z";
const KEY_27: &str = "M354,486 L474,486 Q488,486 477.1,494.0 L428.9,538.0 Q420,546 408,546 \
    L354,546 Q348,546 348,540 L348,492 Q348,486 354,486 Z";
/// Where each key's caption sits: the middle of the key, except on the two
/// odd-shaped keys, whose middle is off their bounds' centre.
const KEY_23_CAPTION: (f32, f32) = (480.0, 439.0);
const KEY_27_CAPTION: (f32, f32) = (400.0, 516.0);

// The thumb module, traced from an angled view in its own units, and where
// it goes: its point `THUMB_ORIGIN` lands on deck point `THUMB_AT`, scaled
// by `THUMB_SCALE`.
const THUMB_ORIGIN: (f32, f32) = (45.0, 66.0);
const THUMB_AT: (f32, f32) = (545.0, 600.0);
const THUMB_SCALE: f32 = 0.42;
const MODULE: &str = "M215,68 C380,100 600,150 760,200 L950,250 L960,470 \
    C900,540 760,680 690,730 C640,770 560,785 470,780 C330,770 200,730 110,680 \
    C60,650 45,600 60,520 L170,110 C180,80 195,66 215,68 Z";

/// A round thumb button, in thumb units: its outline (centre and radii), the
/// inner ring, and the lit arc on its upper left (from, to, radii).
struct RoundButton {
    id: KeyId,
    center: (f32, f32),
    radii: (f32, f32),
    inner: (f32, f32),
    lit_from: (f32, f32),
    lit_to: (f32, f32),
    lit_radii: (f32, f32),
}

/// Top to bottom: thumb buttons 1, 2 and 3.
const THUMB_BUTTONS: [RoundButton; 3] = [
    RoundButton {
        id: KeyId::ThumbButton1,
        center: (310.0, 205.0),
        radii: (88.0, 86.0),
        inner: (79.0, 77.0),
        lit_from: (262.0, 166.0),
        lit_to: (328.0, 143.0),
        lit_radii: (74.0, 72.0),
    },
    RoundButton {
        id: KeyId::ThumbButton2,
        center: (215.0, 397.0),
        radii: (62.0, 62.0),
        inner: (53.0, 53.0),
        lit_from: (181.0, 369.0),
        lit_to: (227.0, 352.0),
        lit_radii: (48.0, 48.0),
    },
    RoundButton {
        id: KeyId::ThumbButton3,
        center: (160.0, 572.0),
        radii: (65.0, 63.0),
        inner: (56.0, 54.0),
        lit_from: (124.0, 544.0),
        lit_to: (173.0, 527.0),
        lit_radii: (51.0, 49.0),
    },
];

/// The stick, in thumb units, outside in: centre and radii of each ring.
const STICK_BASE: (f32, f32, f32, f32) = (528.0, 478.0, 186.0, 192.0);
const STICK_WELL: (f32, f32, f32, f32) = (545.0, 478.0, 160.0, 161.0);
const STICK_RING: (f32, f32, f32, f32) = (548.0, 476.0, 148.0, 148.0);
const STICK_GRIP: (f32, f32, f32, f32) = (548.0, 476.0, 134.0, 134.0);
const STICK_CAP: (f32, f32, f32, f32) = (565.0, 470.0, 96.0, 96.0);
/// How far from the ring's centre the direction arrows are drawn.
const STICK_ARROW_REACH: f32 = 122.0;

/// A diagonal's offset along each axis, so it reaches as far as the
/// straight directions do.
const DIAGONAL: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// The stick's directions, clockwise from right (the way angles turn on a
/// canvas, where y grows downwards): key, unit offset (x, y) and arrow.
const STICK_DIRECTIONS: [(KeyId, (f32, f32), &str); 8] = [
    (KeyId::AnalogRight, (1.0, 0.0), "\u{2192}"),
    (KeyId::AnalogDownRight, (DIAGONAL, DIAGONAL), "\u{2198}"),
    (KeyId::AnalogDown, (0.0, 1.0), "\u{2193}"),
    (KeyId::AnalogDownLeft, (-DIAGONAL, DIAGONAL), "\u{2199}"),
    (KeyId::AnalogLeft, (-1.0, 0.0), "\u{2190}"),
    (KeyId::AnalogUpLeft, (-DIAGONAL, -DIAGONAL), "\u{2196}"),
    (KeyId::AnalogUp, (0.0, -1.0), "\u{2191}"),
    (KeyId::AnalogUpRight, (DIAGONAL, -DIAGONAL), "\u{2197}"),
];

/// Whether the stick mode reads `id` as a key: all eight directions in
/// 8-direction mode, the four straight ones in 4-direction mode, and none
/// when the stick goes to games as an analog stick.
fn stick_mode_has(mode: StickMode, id: KeyId) -> bool {
    match mode {
        StickMode::Keys8 => true,
        StickMode::Keys4 => !id.is_stick_diagonal(),
        StickMode::AnalogLeft | StickMode::AnalogRight => false,
    }
}

/// The d-pad of labelled chips for the stick's directions, in deck units:
/// its top-left corner, each chip's size, the gap between chips, and each
/// direction's cell (column, row) in a 3x3 grid.
const DPAD_AT: (f32, f32) = (690.0, 400.0);
const CHIP: (f32, f32) = (64.0, 40.0);
const CHIP_GAP: f32 = 6.0;
const CHIP_RADIUS: f32 = 7.0;
const DPAD_CELLS: [(KeyId, usize, usize); 8] = [
    (KeyId::AnalogUpLeft, 0, 0),
    (KeyId::AnalogUp, 1, 0),
    (KeyId::AnalogUpRight, 2, 0),
    (KeyId::AnalogLeft, 0, 1),
    (KeyId::AnalogRight, 2, 1),
    (KeyId::AnalogDownLeft, 0, 2),
    (KeyId::AnalogDown, 1, 2),
    (KeyId::AnalogDownRight, 2, 2),
];

const FULL_OPACITY: f32 = 1.0;

#[derive(Debug, Clone)]
pub struct V2ProDrawing {
    /// How the profile reads the stick, which decides its direction keys.
    pub stick_mode: StickMode,
    pub bindings: BTreeMap<KeyId, Action>,
    pub selected: Option<KeyId>,
    pub hovered: Option<KeyId>,
    pub faded: bool,
}

/// The key the pad numbers `number` (1-27), counted along its rows.
fn key_for_number(number: usize) -> KeyId {
    V2_PRO_ROWS
        .iter()
        .flat_map(|row| row.iter())
        .nth(number - 1)
        .copied()
        .expect("the V2 Pro has 27 keys")
}

/// A thumb module point, in deck units.
fn thumb(x: f32, y: f32) -> Point {
    Point::new(
        THUMB_AT.0 + (x - THUMB_ORIGIN.0) * THUMB_SCALE,
        THUMB_AT.1 + (y - THUMB_ORIGIN.1) * THUMB_SCALE,
    )
}

/// A deck point, in thumb module units.
fn deck_to_thumb(point: Point) -> (f32, f32) {
    (
        THUMB_ORIGIN.0 + (point.x - THUMB_AT.0) / THUMB_SCALE,
        THUMB_ORIGIN.1 + (point.y - THUMB_AT.1) / THUMB_SCALE,
    )
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
    Rectangle::new(Point::new(x, y), Size::new(w, h))
}

/// The direction chips the stick mode has keys for.
fn dpad_chips(mode: StickMode) -> Vec<(KeyId, Rectangle)> {
    DPAD_CELLS
        .into_iter()
        .filter(|(id, _, _)| stick_mode_has(mode, *id))
        .map(|(id, column, row)| {
            (
                id,
                rect(
                    DPAD_AT.0 + column as f32 * (CHIP.0 + CHIP_GAP),
                    DPAD_AT.1 + row as f32 * (CHIP.1 + CHIP_GAP),
                    CHIP.0,
                    CHIP.1,
                ),
            )
        })
        .collect()
}

/// Whether thumb point (x, y) is inside the ellipse (cx, cy, rx, ry).
fn in_ellipse((x, y): (f32, f32), (cx, cy, rx, ry): (f32, f32, f32, f32)) -> bool {
    let (dx, dy) = ((x - cx) / rx, (y - cy) / ry);
    dx * dx + dy * dy <= 1.0
}

/// The bounds of a thumb ellipse, in deck units.
#[cfg(test)]
fn thumb_bounds((cx, cy, rx, ry): (f32, f32, f32, f32)) -> Rectangle {
    let top_left = thumb(cx - rx, cy - ry);
    Rectangle::new(
        top_left,
        Size::new(2.0 * rx * THUMB_SCALE, 2.0 * ry * THUMB_SCALE),
    )
}

/// Each key's labelled area, in deck units: the 27 keys, the three thumb
/// buttons, the stick's cap and the four direction chips. Every key the
/// V2 Pro has appears exactly once.
#[cfg(test)]
fn labelled_areas(mode: StickMode) -> Vec<(KeyId, Rectangle)> {
    let mut out: Vec<(KeyId, Rectangle)> = KEYS
        .iter()
        .enumerate()
        .map(|(index, (x, y, w, h))| (key_for_number(index + 1), rect(*x, *y, *w, *h)))
        .collect();
    for button in &THUMB_BUTTONS {
        let (cx, cy) = button.center;
        out.push((
            button.id,
            thumb_bounds((cx, cy, button.radii.0, button.radii.1)),
        ));
    }
    out.push((KeyId::StickClick, thumb_bounds(STICK_CAP)));
    out.extend(dpad_chips(mode));
    out
}

/// The key under deck point `point`, if any.
fn key_at(point: Point, mode: StickMode) -> Option<KeyId> {
    if let Some((id, _)) = dpad_chips(mode)
        .iter()
        .find(|(_, chip)| chip.contains(point))
    {
        return Some(*id);
    }
    if let Some(index) = KEYS
        .iter()
        .position(|(x, y, w, h)| rect(*x, *y, *w, *h).contains(point))
    {
        return Some(key_for_number(index + 1));
    }
    let local = deck_to_thumb(point);
    if let Some(button) = THUMB_BUTTONS.iter().find(|button| {
        in_ellipse(
            local,
            (
                button.center.0,
                button.center.1,
                button.radii.0,
                button.radii.1,
            ),
        )
    }) {
        return Some(button.id);
    }
    if in_ellipse(local, STICK_CAP) {
        return Some(KeyId::StickClick);
    }
    if in_ellipse(local, STICK_BASE) {
        // Round the cap: the slice the point is in, seen from the ring's
        // centre. Eight slices in 8-direction mode, four in 4-direction
        // mode, and none for an analog stick.
        let angle = (local.1 - STICK_RING.1).atan2(local.0 - STICK_RING.0);
        return match mode {
            StickMode::Keys8 => {
                let slice = (angle / FRAC_PI_4).round().rem_euclid(8.0) as usize;
                Some(STICK_DIRECTIONS[slice].0)
            }
            StickMode::Keys4 => Some(if angle.abs() <= FRAC_PI_4 {
                KeyId::AnalogRight
            } else if angle.abs() >= 3.0 * FRAC_PI_4 {
                KeyId::AnalogLeft
            } else if angle > 0.0 {
                KeyId::AnalogDown
            } else {
                KeyId::AnalogUp
            }),
            StickMode::AnalogLeft | StickMode::AnalogRight => None,
        };
    }
    None
}

/// Scale and offset that fit the view into `size`, centred.
fn fit(size: Size) -> (f32, Vector) {
    let (_, _, w, h) = VIEW;
    let scale = (size.width / w).min(size.height / h).clamp(0.01, MAX_SCALE);
    let offset = Vector::new(
        (size.width - w * scale) / 2.0,
        (size.height - h * scale) / 2.0,
    );
    (scale, offset)
}

/// Maps between deck units and the canvas.
#[derive(Clone, Copy)]
struct Layout {
    scale: f32,
    offset: Vector,
}

impl Layout {
    fn new(size: Size) -> Self {
        let (scale, offset) = fit(size);
        Self { scale, offset }
    }

    fn to_canvas(self, point: Point) -> Point {
        Point::new(
            self.offset.x + (point.x - VIEW.0) * self.scale,
            self.offset.y + (point.y - VIEW.1) * self.scale,
        )
    }

    fn to_deck(self, point: Point) -> Point {
        Point::new(
            VIEW.0 + (point.x - self.offset.x) / self.scale,
            VIEW.1 + (point.y - self.offset.y) / self.scale,
        )
    }

    fn rect(self, area: Rectangle) -> Rectangle {
        Rectangle::new(
            self.to_canvas(area.position()),
            Size::new(area.width * self.scale, area.height * self.scale),
        )
    }

    /// A deck path on the canvas, moved down by `drop` pixels.
    fn deck_path(self, data: &str, drop: f32) -> Path {
        trace::path(data, |x, y| {
            self.to_canvas(Point::new(x, y)) + Vector::new(0.0, drop)
        })
    }

    /// A thumb module path on the canvas.
    fn thumb_path(self, data: &str) -> Path {
        trace::path(data, |x, y| self.to_canvas(thumb(x, y)))
    }

    /// A thumb module ellipse (or part of one) on the canvas, moved down by
    /// `drop` pixels.
    fn thumb_ellipse(
        self,
        (cx, cy, rx, ry): (f32, f32, f32, f32),
        angles: (f32, f32),
        drop: f32,
    ) -> Path {
        let center = self.to_canvas(thumb(cx, cy)) + Vector::new(0.0, drop);
        let scale = self.scale * THUMB_SCALE;
        Path::new(|builder| {
            builder.ellipse(Elliptical {
                center,
                radii: Vector::new(rx * scale, ry * scale),
                rotation: Radians(0.0),
                start_angle: Radians(angles.0),
                end_angle: Radians(angles.1),
            });
        })
    }
}

const WHOLE: (f32, f32) = (0.0, TAU);

/// The angles from `from` to `to` going clockwise round the ellipse centred
/// on `center` with `radii`, as a canvas arc wants them.
fn arc_angles(
    center: (f32, f32),
    radii: (f32, f32),
    from: (f32, f32),
    to: (f32, f32),
) -> (f32, f32) {
    let angle = |(x, y): (f32, f32)| ((y - center.1) / radii.1).atan2((x - center.0) / radii.0);
    let start = angle(from);
    let mut end = angle(to);
    if end < start {
        end += TAU;
    }
    (start, end)
}

struct Palette {
    body: Color,
    recess: Color,
    raised: Color,
    edge: Color,
    seam: Color,
    light: Color,
    bound: Color,
    unbound: Color,
    hover: Color,
    text: Color,
    faint: Color,
    cap_edge: Color,
    bevel: Color,
    accent: Color,
    accent_soft: Color,
}

impl Palette {
    fn new(opacity: f32) -> Self {
        let fade = |color| with_opacity(color, opacity);
        Self {
            body: fade(theme::COLOR_SURFACE),
            recess: fade(theme::COLOR_BACKGROUND),
            raised: fade(theme::COLOR_RAISED),
            edge: fade(theme::COLOR_LINE_STRONG),
            seam: fade(theme::COLOR_LINE),
            light: fade(theme::COLOR_ACCENT_SOFT),
            bound: fade(theme::COLOR_KEY),
            unbound: fade(theme::COLOR_KEY_UNBOUND),
            hover: fade(theme::COLOR_KEY_HOVER),
            text: fade(theme::COLOR_TEXT),
            faint: fade(theme::COLOR_TEXT_FAINT),
            cap_edge: fade(theme::COLOR_CAP_EDGE),
            bevel: fade(Color {
                a: theme::CAP_SHADOW_ALPHA,
                ..Color::BLACK
            }),
            accent: fade(theme::COLOR_ACCENT),
            accent_soft: fade(theme::COLOR_ACCENT_SOFT),
        }
    }
}

fn label(frame: &mut Frame, content: &str, at: Point, size: f32, color: Color) {
    frame.fill_text(Text {
        content: content.to_string(),
        position: at,
        color,
        size: Pixels(size),
        horizontal_alignment: Horizontal::Center,
        vertical_alignment: Vertical::Center,
    });
}

/// What a thumb button, the stick's click or a direction shows unbound.
fn face_glyph(id: KeyId) -> &'static str {
    match id {
        KeyId::ThumbButton1 => "T1",
        KeyId::ThumbButton2 => "T2",
        KeyId::ThumbButton3 => "T3",
        KeyId::StickClick => theme::STICK_CLICK_GLYPH,
        KeyId::AnalogUp => "\u{2191}",
        KeyId::AnalogDown => "\u{2193}",
        KeyId::AnalogLeft => "\u{2190}",
        KeyId::AnalogRight => "\u{2192}",
        KeyId::AnalogUpRight => "\u{2197}",
        KeyId::AnalogDownRight => "\u{2198}",
        KeyId::AnalogDownLeft => "\u{2199}",
        KeyId::AnalogUpLeft => "\u{2196}",
        _ => "",
    }
}

impl V2ProDrawing {
    /// Draws one key cap, the same way the other keypads draw theirs: a
    /// bevel under it, its fill, a lit edge, a glow when selected, and its
    /// caption. `shape` builds the cap's outline moved down by a drop.
    fn draw_cap(
        &self,
        frame: &mut Frame,
        palette: &Palette,
        id: KeyId,
        shape: impl Fn(f32) -> Path,
        caption_at: Point,
        number: Option<(usize, Point)>,
    ) {
        let binding = self.bindings.get(&id);
        let fill = if self.hovered == Some(id) {
            palette.hover
        } else if binding.is_some() {
            palette.bound
        } else {
            palette.unbound
        };
        let cap = shape(0.0);
        frame.fill(&shape(theme::CAP_SHADOW_DROP), palette.bevel);
        frame.fill(&cap, fill);
        frame.stroke(
            &cap,
            Stroke::default()
                .with_color(palette.cap_edge)
                .with_width(theme::BORDER_HAIRLINE),
        );
        if self.selected == Some(id) {
            frame.stroke(
                &cap,
                Stroke::default()
                    .with_color(palette.accent_soft)
                    .with_width(SELECTED_GLOW_WIDTH),
            );
            frame.stroke(
                &cap,
                Stroke::default()
                    .with_color(palette.accent)
                    .with_width(theme::BORDER_SELECTED),
            );
        }
        if let Some((number, at)) = number {
            frame.fill_text(Text {
                content: format!("{number:02}"),
                position: at,
                color: palette.faint,
                size: Pixels(KEY_NUMBER_SIZE),
                horizontal_alignment: Horizontal::Left,
                vertical_alignment: Vertical::Top,
            });
        }
        let caption = bind_label(binding);
        if caption.is_empty() {
            label(
                frame,
                face_glyph(id),
                caption_at,
                KEY_TEXT_SIZE,
                palette.faint,
            );
        } else {
            label(frame, &caption, caption_at, KEY_TEXT_SIZE, palette.text);
        }
    }

    fn draw_deck(&self, frame: &mut Frame, layout: Layout, palette: &Palette) {
        let deck = layout.deck_path(DECK, 0.0);
        frame.fill(&deck, palette.body);
        frame.stroke(
            &deck,
            Stroke::default().with_color(palette.edge).with_width(1.5),
        );
        let plate = layout.deck_path(DECK_PLATE, 0.0);
        frame.fill(&plate, palette.recess);
        frame.stroke(
            &plate,
            Stroke::default().with_color(palette.seam).with_width(1.0),
        );
        frame.stroke(
            &layout.deck_path(UNDERGLOW, 0.0),
            Stroke::default().with_color(palette.light).with_width(1.5),
        );

        let wrist = layout.deck_path(WRIST_REST, 0.0);
        frame.fill(&wrist, palette.body);
        frame.stroke(
            &wrist,
            Stroke::default().with_color(palette.edge).with_width(1.5),
        );
        frame.stroke(
            &layout.deck_path(WRIST_SEAM, 0.0),
            Stroke::default().with_color(palette.seam).with_width(1.0),
        );
        for (x, y, w, h) in WRIST_GRIPS {
            let area = layout.rect(rect(x, y, w, h));
            let grip = Path::rounded_rectangle(
                area.position(),
                area.size(),
                canvas::border::Radius::from(3.0 * layout.scale),
            );
            frame.fill(&grip, palette.raised);
        }

        // The profile lights: not buttons, so drawn as plain lights.
        let (sx, sy, sw, sh) = PROFILE_STRIP;
        let strip_area = layout.rect(rect(sx, sy, sw, sh));
        let strip = Path::rounded_rectangle(
            strip_area.position(),
            strip_area.size(),
            canvas::border::Radius::from(9.0 * layout.scale),
        );
        frame.fill(&strip, palette.recess);
        frame.stroke(
            &strip,
            Stroke::default().with_color(palette.seam).with_width(1.0),
        );
        for (x, y) in PROFILE_LIGHTS {
            frame.fill(
                &Path::circle(
                    layout.to_canvas(Point::new(x, y)),
                    PROFILE_LIGHT_RADIUS * layout.scale,
                ),
                palette.light,
            );
        }
        let (bx, by, bw, bh) = PROFILE_BAR;
        let bar_area = layout.rect(rect(bx, by, bw, bh));
        frame.fill(
            &Path::rounded_rectangle(
                bar_area.position(),
                bar_area.size(),
                canvas::border::Radius::from(6.0 * layout.scale),
            ),
            palette.light,
        );

        for (index, (x, y, w, h)) in KEYS.iter().enumerate() {
            let number = index + 1;
            let id = key_for_number(number);
            let area = rect(*x, *y, *w, *h);
            let caption = match number {
                23 => Point::new(KEY_23_CAPTION.0, KEY_23_CAPTION.1),
                27 => Point::new(KEY_27_CAPTION.0, KEY_27_CAPTION.1),
                _ => area.center(),
            };
            let corner = layout.to_canvas(area.position());
            let inset = NUMBER_INSET;
            let shape = |drop: f32| match number {
                23 => layout.deck_path(KEY_23, drop),
                27 => layout.deck_path(KEY_27, drop),
                _ => {
                    let on_canvas = layout.rect(area);
                    Path::rounded_rectangle(
                        on_canvas.position() + Vector::new(0.0, drop),
                        on_canvas.size(),
                        canvas::border::Radius::from(KEY_RADIUS * layout.scale),
                    )
                }
            };
            self.draw_cap(
                frame,
                palette,
                id,
                shape,
                layout.to_canvas(caption),
                Some((number, corner + Vector::new(inset, inset))),
            );
        }
    }

    fn draw_thumb_module(&self, frame: &mut Frame, layout: Layout, palette: &Palette) {
        let module = layout.thumb_path(MODULE);
        frame.fill(&module, palette.body);
        frame.stroke(
            &module,
            Stroke::default().with_color(palette.edge).with_width(1.5),
        );

        for button in &THUMB_BUTTONS {
            let (cx, cy) = button.center;
            let outline = (cx, cy, button.radii.0, button.radii.1);
            self.draw_cap(
                frame,
                palette,
                button.id,
                |drop| layout.thumb_ellipse(outline, WHOLE, drop),
                layout.to_canvas(thumb(cx, cy)),
                None,
            );
            frame.stroke(
                &layout.thumb_ellipse((cx, cy, button.inner.0, button.inner.1), WHOLE, 0.0),
                Stroke::default().with_color(palette.seam).with_width(1.0),
            );
            let lit = arc_angles(
                button.center,
                button.lit_radii,
                button.lit_from,
                button.lit_to,
            );
            frame.stroke(
                &layout.thumb_ellipse((cx, cy, button.lit_radii.0, button.lit_radii.1), lit, 0.0),
                Stroke::default().with_color(palette.edge).with_width(1.5),
            );
        }

        // The stick: its base, well and ring, then the cap that is its click.
        frame.fill(
            &layout.thumb_ellipse(STICK_BASE, WHOLE, 0.0),
            palette.recess,
        );
        frame.stroke(
            &layout.thumb_ellipse(STICK_BASE, WHOLE, 0.0),
            Stroke::default().with_color(palette.seam).with_width(1.0),
        );
        frame.fill(
            &layout.thumb_ellipse(STICK_WELL, WHOLE, 0.0),
            palette.recess,
        );
        frame.stroke(
            &layout.thumb_ellipse(STICK_WELL, WHOLE, 0.0),
            Stroke::default().with_color(palette.edge).with_width(1.0),
        );
        let ring = layout.thumb_ellipse(STICK_RING, WHOLE, 0.0);
        frame.fill(&ring, palette.raised);
        frame.stroke(
            &ring,
            Stroke::default().with_color(palette.edge).with_width(1.5),
        );
        frame.stroke(
            &layout.thumb_ellipse(STICK_GRIP, WHOLE, 0.0),
            Stroke::default().with_color(palette.seam).with_width(1.0),
        );
        for (id, (dx, dy), arrow) in STICK_DIRECTIONS {
            if !stick_mode_has(self.stick_mode, id) {
                continue;
            }
            let at = thumb(
                STICK_RING.0 + dx * STICK_ARROW_REACH,
                STICK_RING.1 + dy * STICK_ARROW_REACH,
            );
            let color = if self.selected == Some(id) {
                palette.accent
            } else if self.hovered == Some(id) {
                palette.text
            } else {
                palette.faint
            };
            label(frame, arrow, layout.to_canvas(at), GLYPH_SIZE, color);
        }
        let (cx, cy, _, _) = STICK_CAP;
        self.draw_cap(
            frame,
            palette,
            KeyId::StickClick,
            |drop| layout.thumb_ellipse(STICK_CAP, WHOLE, drop),
            layout.to_canvas(thumb(cx, cy)),
            None,
        );

        // The direction chips, and a leader from them to the stick. An
        // analog stick has no direction keys, so none of this is drawn.
        let chips = dpad_chips(self.stick_mode);
        let chip_of = |id: KeyId| chips.iter().find(|(k, _)| *k == id).map(|(_, c)| *c);
        let (Some(down_chip), Some(up_chip)) =
            (chip_of(KeyId::AnalogDown), chip_of(KeyId::AnalogUp))
        else {
            return;
        };
        let (rx, ry, _, rr) = STICK_RING;
        let leader_to = thumb(rx, ry - rr);
        let leader_color = if self.selected.is_some_and(KeyId::is_stick) {
            palette.accent
        } else {
            palette.seam
        };
        frame.stroke(
            &Path::line(
                layout.to_canvas(Point::new(
                    down_chip.center_x(),
                    down_chip.y + down_chip.height,
                )),
                layout.to_canvas(leader_to),
            ),
            Stroke::default().with_color(leader_color).with_width(1.0),
        );
        frame.fill(
            &Path::circle(layout.to_canvas(leader_to), 2.0),
            leader_color,
        );
        label(
            frame,
            theme::V2_PRO_STICK_CAPTION,
            layout.to_canvas(Point::new(up_chip.center_x(), up_chip.y - 14.0)),
            CAPTION_SIZE,
            palette.faint,
        );
        for (id, chip) in chips {
            let on_canvas = layout.rect(chip);
            self.draw_cap(
                frame,
                palette,
                id,
                |drop| {
                    Path::rounded_rectangle(
                        on_canvas.position() + Vector::new(0.0, drop),
                        on_canvas.size(),
                        canvas::border::Radius::from(CHIP_RADIUS * layout.scale),
                    )
                },
                on_canvas.center(),
                None,
            );
        }
    }
}

pub fn hit_test(point: Point, size: Size, mode: StickMode) -> Option<KeyId> {
    key_at(Layout::new(size).to_deck(point), mode)
}

impl V2ProDrawing {
    pub fn draw(&self, bounds: Rectangle) -> Vec<Op> {
        let opacity = if self.faded {
            theme::DISCONNECTED_OPACITY
        } else {
            FULL_OPACITY
        };
        let palette = Palette::new(opacity);
        let layout = Layout::new(bounds.size());
        let mut frame = Frame::new(bounds.size());
        self.draw_deck(&mut frame, layout, &palette);
        self.draw_thumb_module(&mut frame, layout, &palette);
        frame.into_ops()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensynapse_core::labels::v2_pro_key_number;
    use opensynapse_core::types::{DeviceModel, StickMode};

    const SIZES: [Size; 3] = [
        Size::new(624.0, 600.0),
        Size::new(1400.0, 900.0),
        Size::new(300.0, 500.0),
    ];

    #[test]
    fn every_v2_pro_key_is_labelled_once_and_the_stick_follows_its_mode() {
        for mode in StickMode::ALL {
            let labelled: Vec<KeyId> = labelled_areas(mode).into_iter().map(|(id, _)| id).collect();
            for key in KeyId::ALL {
                let count = labelled.iter().filter(|id| **id == key).count();
                let shown = DeviceModel::V2Pro.has_key(key)
                    && (!key.is_analog() || stick_mode_has(mode, key));
                assert_eq!(count, usize::from(shown), "{key:?} in {mode:?}");
            }
        }
        // An analog stick has no direction keys at all, only its click.
        assert!(dpad_chips(StickMode::AnalogLeft).is_empty());
        assert_eq!(dpad_chips(StickMode::Keys8).len(), 8);
        assert_eq!(dpad_chips(StickMode::Keys4).len(), 4);
    }

    #[test]
    fn keys_are_numbered_as_the_pad_numbers_them() {
        for number in 1..=27 {
            assert_eq!(v2_pro_key_number(key_for_number(number)), Some(number));
        }
    }

    #[test]
    fn a_click_finds_the_key_under_it_at_any_size() {
        for size in SIZES {
            let layout = Layout::new(size);
            for (index, (x, y, w, h)) in KEYS.iter().enumerate() {
                let number = index + 1;
                let middle = match number {
                    23 => Point::new(KEY_23_CAPTION.0, KEY_23_CAPTION.1),
                    27 => Point::new(KEY_27_CAPTION.0, KEY_27_CAPTION.1),
                    _ => rect(*x, *y, *w, *h).center(),
                };
                assert_eq!(
                    hit_test(layout.to_canvas(middle), size, StickMode::Keys8),
                    Some(key_for_number(number)),
                    "key {number} at {size:?}"
                );
            }
            for button in &THUMB_BUTTONS {
                let (cx, cy) = button.center;
                let at = layout.to_canvas(thumb(cx, cy));
                assert_eq!(hit_test(at, size, StickMode::Keys8), Some(button.id));
            }
            let (cx, cy, _, _) = STICK_CAP;
            assert_eq!(
                hit_test(layout.to_canvas(thumb(cx, cy)), size, StickMode::Keys8),
                Some(KeyId::StickClick)
            );
            for (id, chip) in dpad_chips(StickMode::Keys8) {
                assert_eq!(
                    hit_test(layout.to_canvas(chip.center()), size, StickMode::Keys8),
                    Some(id)
                );
            }
        }
    }

    #[test]
    fn each_slice_of_the_stick_is_its_direction_in_its_mode() {
        let size = SIZES[0];
        let layout = Layout::new(size);
        for mode in StickMode::ALL {
            for (id, (dx, dy), _) in STICK_DIRECTIONS {
                let at = thumb(
                    STICK_RING.0 + dx * STICK_ARROW_REACH,
                    STICK_RING.1 + dy * STICK_ARROW_REACH,
                );
                let got = hit_test(layout.to_canvas(at), size, mode);
                match mode {
                    StickMode::Keys8 => assert_eq!(got, Some(id), "{id:?}"),
                    StickMode::Keys4 if !id.is_stick_diagonal() => {
                        assert_eq!(got, Some(id), "{id:?}")
                    }
                    // On a diagonal, 4-direction mode gives a neighbour.
                    StickMode::Keys4 => assert!(got.is_some_and(|k| !k.is_stick_diagonal())),
                    StickMode::AnalogLeft | StickMode::AnalogRight => {
                        assert_eq!(got, None, "{id:?} in {mode:?}")
                    }
                }
            }
            // The cap is the click in every mode.
            let (cx, cy, _, _) = STICK_CAP;
            assert_eq!(
                hit_test(layout.to_canvas(thumb(cx, cy)), size, mode),
                Some(KeyId::StickClick)
            );
        }
    }

    #[test]
    fn the_profile_lights_and_the_bodies_pick_nothing() {
        let size = SIZES[0];
        let layout = Layout::new(size);
        let (bx, by, bw, bh) = PROFILE_BAR;
        for point in [
            rect(bx, by, bw, bh).center(),
            Point::new(PROFILE_LIGHTS[0].0, PROFILE_LIGHTS[0].1),
            Point::new(280.0, 800.0),
            thumb(700.0, 680.0),
        ] {
            assert_eq!(
                hit_test(layout.to_canvas(point), size, StickMode::Keys8),
                None,
                "{point:?}"
            );
        }
    }

    #[test]
    fn nothing_overlaps_and_everything_fits() {
        let view = rect(VIEW.0, VIEW.1, VIEW.2, VIEW.3);
        let inside = |area: &Rectangle| {
            view.contains(area.position())
                && view.contains(Point::new(area.x + area.width, area.y + area.height))
        };
        let areas = labelled_areas(StickMode::Keys8);
        for (index, (id, area)) in areas.iter().enumerate() {
            assert!(inside(area), "{id:?} leaves the view");
            for (other, other_area) in areas.iter().skip(index + 1) {
                // The stick's cap sits inside its own ring, nothing else.
                let overlap = area
                    .intersection(other_area)
                    .map_or(0.0, |o| o.width * o.height);
                assert!(overlap < 1.0, "{id:?} overlaps {other:?}");
            }
        }
        // The d-pad clears the deck and the thumb module.
        for (id, chip) in dpad_chips(StickMode::Keys8) {
            assert!(chip.x > 633.0, "{id:?} sits on the deck");
            assert!(
                chip.y + chip.height < thumb(760.0, 200.0).y,
                "{id:?} sits on the module"
            );
        }
        // The deck, the wrist rest and the module all fit the view.
        for data in [DECK, WRIST_REST] {
            for (x, y) in trace::points(data) {
                assert!(
                    view.contains(Point::new(x, y)),
                    "({x}, {y}) leaves the view"
                );
            }
        }
        for (x, y) in trace::points(MODULE) {
            assert!(
                view.contains(thumb(x, y)),
                "module ({x}, {y}) leaves the view"
            );
        }
    }

    #[test]
    fn the_module_sits_off_the_deck() {
        // The module's upper left corner hangs under the deck's slanted
        // edge without crossing it: at the module's top, the deck's edge is
        // to its left.
        let corner = thumb(215.0, 68.0);
        let (ax, ay, bx, by) = (584.0, 600.0, 528.0, 650.0);
        let edge_x = ax + (corner.y - ay) * (bx - ax) / (by - ay);
        assert!(
            corner.x >= edge_x,
            "module corner {corner:?} is on the deck"
        );
    }

    #[test]
    fn the_lit_arcs_run_the_short_way() {
        for button in &THUMB_BUTTONS {
            let (start, end) = arc_angles(
                button.center,
                button.lit_radii,
                button.lit_from,
                button.lit_to,
            );
            assert!(
                end > start && end - start < std::f32::consts::PI,
                "{:?}",
                button.id
            );
        }
    }
}
