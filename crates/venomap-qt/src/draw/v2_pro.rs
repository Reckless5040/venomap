//! Top-view deck and wrist rest from docs/artwork/tartarus-v2-pro-top.svg.
//! The separate enlarged thumb panel uses its own coordinates for both
//! drawing and hit testing. Direction bindings sit above it.

use crate::draw::canvas::path::arc::Elliptical;
use crate::draw::canvas::{
    self, alignment, Color, Frame, Op, Path, Pixels, Point, Radians, Rectangle, Size, Stroke, Text,
    Vector,
};
use crate::draw::trace;
use crate::theme::{self, with_opacity};
use alignment::{Horizontal, Vertical};
use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_4, TAU};
use venomap_core::labels::{bind_label, V2_PRO_ROWS};
use venomap_core::types::{Action, KeyId, StickMode};

const VIEW: (f32, f32, f32, f32) = (13., 8., 590., 570.);
const MAX_SCALE: f32 = 1.85;
const KEY_TEXT_SIZE: f32 = 12.5;
const KEY_NUMBER_SIZE: f32 = 8.5;
const GLYPH_SIZE: f32 = 13.;
const CAPTION_SIZE: f32 = 11.;
const SELECTED_GLOW_WIDTH: f32 = 4.;

const DECK: &str = "M32 17 L424 17 Q436 17 436 30 L436 241 Q436 250 426 258 L308 346 Q302 350 291 350 70 345 Q59 344 50 338 L27 322 Q22 319 22 311 L22 29 Q22 17 32 17 Z";
const RIM: &str = "M26 21 Q28 18 34 18 L424 18 Q430 18 432 21 L407 34 38 35 Z";
const SIDE: &str = "M23 311 L36 308 410 234 434 246 426 256 302 348 68 344 27 319 Z";
const DECK_PLATE: &str = "M46 30 L401 30 Q410 30 410 39 L410 229 Q410 236 403 241 L293 319 Q280 329 267 329 L70 329 Q61 329 54 324 L41 315 Q36 312 36 305 L36 40 Q36 30 46 30 Z";
const WELL: &str = "M60 50 L387 50 Q391 50 391 54 L391 220 Q391 224 387 227 L295 296 Q290 300 283 300 L60 300 Q56 300 56 296 L56 54 Q56 50 60 50 Z";
const WRIST_BASE: &str = "M294 351 L309 365 310 396 320 402 318 502 293 504 Z";
const WRIST_EDGE: &str = "M74 354 Q83 317 137 306 C212 289 288 290 301 338 Q313 411 311 482 Q311 496 302 514 L290 541 Q283 559 253 563 Q180 575 91 563 Q64 560 54 540 L40 507 Q32 489 39 466 Z";
const WRIST_REST: &str = "M77 353 Q86 318 140 307 C212 291 286 292 298 339 Q309 407 307 481 Q307 491 299 510 L286 539 Q280 554 251 558 Q173 570 93 558 Q68 555 58 537 L44 505 Q36 487 43 465 Z";
const WRIST_SEAM: &str = "M60 415 Q80 398 154 408 C217 417 265 389 301 392";
const RIM_23: &str =
    "M-17 -22 L69 -22 Q73 -22 73 -18 L73 0 41 22 -17 22 Q-21 22 -21 18 L-21 -18 Q-21 -22 -17 -22 Z";
const RIM_27: &str = "M-17 -22 L71 -22 Q76 -22 69 -16 L23 19 Q19 22 12 22 L-17 22 Q-21 22 -21 18 L-21 -18 Q-21 -22 -17 -22 Z";
const KEY_23: &str = "M-12 -19 L62 -19 Q65 -19 65 -16 L65 -2 L38 17 Q35 19 30 19 L-12 19 Q-15 19 -15 16 L-15 -16 Q-15 -19 -12 -19 Z";
const KEY_27: &str = "M-12 -19 L62 -19 Q67 -19 62 -15 L20 16 Q16 19 10 19 L-12 19 Q-15 19 -15 16 L-15 -16 Q-15 -19 -12 -19 Z";

// Key origins are the translations of the SVG groups. The two clipped
// keys extend rightwards from the same column origins as ordinary keys.
fn keys() -> impl Iterator<Item = (usize, Point, Rectangle)> {
    let mut number = 0;
    [76., 123., 172., 222., 271.]
        .into_iter()
        .zip([6, 6, 6, 5, 4])
        .flat_map(|(y, count)| {
            [98., 166., 215., 264., 314., 363.]
                .into_iter()
                .take(count)
                .map(move |x| Point::new(x, y))
        })
        .map(move |origin| {
            number += 1;
            let (left, width) = match number {
                23 => (15., 80.),
                27 => (15., 81.),
                1 | 7 | 13 | 19 | 24 => (34., 68.),
                _ => (15.5, 31.),
            };
            (
                number,
                origin,
                rect(origin.x - left, origin.y - 19., width, 38.),
            )
        })
}

// The thumb module, traced from an angled view in its own units, and where
// it goes: its point `THUMB_ORIGIN` lands on deck point `THUMB_AT`, scaled
// by `THUMB_SCALE`.
const THUMB_ORIGIN: (f32, f32) = (45.0, 66.0);
const THUMB_AT: (f32, f32) = (335.0, 327.0);
const THUMB_SCALE: f32 = 0.278;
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
const DPAD_AT: (f32, f32) = (455.0, 175.0);
const CHIP: (f32, f32) = (42.0, 27.0);
const CHIP_GAP: f32 = 4.0;
const CHIP_RADIUS: f32 = 4.0;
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
    /// The window's colours, from the desktop's palette.
    pub colors: crate::theme::Colors,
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

/// The key under deck point `point`, if any.
fn key_at(point: Point, mode: StickMode) -> Option<KeyId> {
    if let Some((id, _)) = dpad_chips(mode)
        .iter()
        .find(|(_, chip)| chip.contains(point))
    {
        return Some(*id);
    }
    for (number, origin, area) in keys() {
        if !area.contains(point) {
            continue;
        }
        let (x, y) = (point.x - origin.x, point.y - origin.y);
        // Exclude the missing lower-right corners of the last two rows.
        if (number == 23 && 19. * (x - 65.) + 27. * (y + 2.) > 0.)
            || (number == 27 && 31. * (x - 62.) + 42. * (y + 15.) > 0.)
        {
            continue;
        }
        return Some(key_for_number(number));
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
    fn new(colors: &crate::theme::Colors, opacity: f32) -> Self {
        let fade = |color| with_opacity(color, opacity);
        Self {
            body: fade(colors.surface),
            recess: fade(colors.background),
            raised: fade(colors.raised),
            edge: fade(colors.line_strong),
            seam: fade(colors.line),

            bound: fade(colors.key),
            unbound: fade(colors.key_unbound),
            hover: fade(colors.key_hover),
            text: with_opacity(colors.text, colors.label_opacity(opacity)),
            faint: with_opacity(colors.text_faint, colors.label_opacity(opacity)),
            cap_edge: fade(colors.cap_edge),
            bevel: fade(colors.cap_shadow),
            accent: fade(colors.accent),
            accent_soft: fade(colors.accent_soft),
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
        let scale = Layout::new(frame.size()).scale;
        if let Some((number, at)) = number {
            frame.fill_text(Text {
                content: format!("{number:02}"),
                position: at,
                color: palette.faint,
                size: Pixels(KEY_NUMBER_SIZE.min(10. * scale)),
                horizontal_alignment: Horizontal::Left,
                vertical_alignment: Vertical::Top,
            });
        }
        let caption = bind_label(binding);
        let (text, color) = if caption.is_empty() {
            (face_glyph(id), palette.faint)
        } else {
            (caption.as_str(), palette.text)
        };
        if !text.is_empty() {
            let width = match id {
                KeyId::ThumbButton1 => 44.,
                KeyId::ThumbButton2 | KeyId::ThumbButton3 => 32.,
                KeyId::StickClick => 48.,
                _ => 30.,
            };
            let size = KEY_TEXT_SIZE
                .min(15. * scale)
                .min(width * scale / (text.chars().count() as f32 * 0.62));
            label(frame, text, caption_at, size, color);
        }
    }

    fn draw_deck(&self, frame: &mut Frame, layout: Layout, palette: &Palette) {
        let paint = |frame: &mut Frame, data: &str, fill: Color, edge: Color| {
            let path = layout.deck_path(data, 0.);
            frame.fill(&path, fill);
            frame.stroke(&path, Stroke::default().with_color(edge).with_width(1.2));
        };
        paint(frame, DECK, palette.body, palette.edge);
        paint(frame, RIM, palette.raised, palette.seam);
        paint(frame, SIDE, palette.recess, palette.seam);
        paint(frame, DECK_PLATE, palette.recess, palette.edge);
        paint(frame, WELL, palette.bevel, palette.seam);
        paint(frame, WRIST_BASE, palette.recess, palette.edge);
        paint(frame, WRIST_EDGE, palette.recess, palette.edge);
        paint(frame, WRIST_REST, palette.body, palette.seam);
        frame.stroke(
            &layout.deck_path(WRIST_SEAM, 0.),
            Stroke::default().with_color(palette.seam),
        );
        for area in [
            rect(310., 409., 10., 36.),
            rect(308., 464., 10., 36.),
            rect(417., 67., 14., 137.),
        ] {
            let r = layout.rect(area);
            frame.fill(
                &Path::rounded_rectangle(
                    r.position(),
                    r.size(),
                    canvas::border::Radius::from(0.4 * r.width),
                ),
                palette.raised,
            );
        }
        frame.fill(
            &layout.deck_path(
                "M418 129 L430 141 430 193 Q430 203 424 203 Q418 202 418 193 Z",
                0.,
            ),
            palette.recess,
        );
        for y in [88., 99., 110.] {
            frame.fill(
                &Path::circle(layout.to_canvas(Point::new(424., y)), 1.9 * layout.scale),
                palette.edge,
            );
        }
        for (number, origin, area) in keys() {
            let r = layout.rect(area);
            let shape = |drop| match number {
                23 | 27 => trace::path(if number == 23 { KEY_23 } else { KEY_27 }, |x, y| {
                    layout.to_canvas(Point::new(origin.x + x, origin.y + y)) + Vector::new(0., drop)
                }),
                _ => Path::rounded_rectangle(
                    r.position() + Vector::new(0., drop),
                    r.size(),
                    canvas::border::Radius::from(3. * layout.scale),
                ),
            };
            let rim = layout.rect(rect(
                area.x - 4.,
                area.y - 3.,
                area.width + 8.,
                area.height + 6.,
            ));
            if number == 23 || number == 27 {
                let data = if number == 23 { RIM_23 } else { RIM_27 };
                frame.fill(
                    &trace::path(data, |x, y| {
                        layout.to_canvas(Point::new(origin.x + x, origin.y + y))
                    }),
                    palette.recess,
                );
            } else {
                frame.fill(
                    &Path::rounded_rectangle(
                        rim.position(),
                        rim.size(),
                        canvas::border::Radius::from(4. * layout.scale),
                    ),
                    palette.recess,
                );
            }
            let caption = Point::new(
                match number {
                    23 => origin.x + 19.,
                    27 => origin.x + 13.,
                    _ => origin.x,
                },
                origin.y + 3.,
            );
            self.draw_cap(
                frame,
                palette,
                key_for_number(number),
                shape,
                layout.to_canvas(caption),
                Some((number, r.position() + Vector::new(3., 2.))),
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
        let palette = Palette::new(&self.colors, opacity);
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
    use venomap_core::labels::v2_pro_key_number;
    use venomap_core::types::{DeviceModel, StickMode};

    const SIZES: [Size; 3] = [
        Size::new(624.0, 600.0),
        Size::new(1400.0, 900.0),
        Size::new(300.0, 500.0),
    ];

    fn labelled_areas(mode: StickMode) -> Vec<(KeyId, Rectangle)> {
        let mut areas: Vec<_> = keys()
            .map(|(n, _, area)| (key_for_number(n), area))
            .collect();
        for button in &THUMB_BUTTONS {
            let (cx, cy) = button.center;
            areas.push((
                button.id,
                thumb_bounds((cx, cy, button.radii.0, button.radii.1)),
            ));
        }
        areas.push((KeyId::StickClick, thumb_bounds(STICK_CAP)));
        areas.extend(dpad_chips(mode));
        areas
    }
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
            for (number, origin, _) in keys() {
                let middle = origin;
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
        for point in [
            Point::new(424., 88.),
            Point::new(424., 170.),
            Point::new(172., 450.),
            Point::new(370., 238.),
            Point::new(320., 285.),
        ] {
            assert_eq!(
                hit_test(layout.to_canvas(point), size, StickMode::Keys8),
                None,
                "{point:?}"
            );
        }
    }
    #[test]
    fn binding_labels_are_inside_their_click_targets() {
        let scene = V2ProDrawing {
            colors: Default::default(),
            stick_mode: StickMode::Keys8,
            bindings: (1..=27)
                .map(|n| (key_for_number(n), Action::NextProfile))
                .collect(),
            selected: None,
            hovered: None,
            faded: false,
        };
        for size in SIZES {
            let mut labels = 0;
            for op in scene.draw(Rectangle::new(Point::ORIGIN, size)) {
                if let Op::Text { s, x, y, .. } = op {
                    if s == bind_label(Some(&Action::NextProfile)) {
                        labels += 1;
                        assert_eq!(
                            hit_test(Point::new(x, y), size, scene.stick_mode),
                            Some(key_for_number(labels))
                        );
                    }
                }
            }
            assert_eq!(labels, 27);
        }
    }

    #[test]
    fn nothing_overlaps_and_everything_fits() {
        let view = rect(VIEW.0, VIEW.1, VIEW.2, VIEW.3);
        let areas = labelled_areas(StickMode::Keys8);
        for (i, (id, r)) in areas.iter().enumerate() {
            assert!(
                view.contains(r.position())
                    && view.contains(Point::new(r.x + r.width, r.y + r.height))
            );
            for (other, b) in &areas[i + 1..] {
                assert!(r.intersection(b).is_none(), "{id:?} overlaps {other:?}");
            }
        }
        for (_, chip) in dpad_chips(StickMode::Keys8) {
            assert!(chip.x > 436. && chip.y + chip.height < THUMB_AT.1);
        }
        for (x, y) in trace::points(MODULE) {
            let point = thumb(x, y);
            assert!(view.contains(point));
            assert!(point.x > 320. && point.y > 320.);
        }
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
