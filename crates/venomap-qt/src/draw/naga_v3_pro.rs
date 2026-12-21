//! The Naga V3 Pro (12-button side plate), drawn the way the Naga
//! Left-Handed is (see `mouse.rs`) but the other way round: the side plate,
//! and so the thumb grid's panel, are on the left, where a right thumb
//! rests. Traced from a top view of the mouse.

use crate::draw::canvas::{
    self, alignment, path, Color, Frame, Op, Path, Pixels, Point, Radians, Rectangle, Size, Stroke,
    Text, Vector,
};
use crate::theme::{self, with_opacity};
use alignment::{Horizontal, Vertical};
use std::collections::BTreeMap;
use venomap_core::labels::bind_label;
use venomap_core::types::{Action, KeyId, SidePlate};

/// The drawing's own coordinate space; it is scaled to fit the widget.
const W: f32 = 580.0;
const H: f32 = 462.0;
const GRID_KEY: f32 = 38.0;
const GRID_GAP: f32 = 7.0;
const GRID_X: f32 = 46.0;
const GRID_Y: f32 = 153.0;
const GRID_COLUMNS: usize = 3;
const FULL_OPACITY: f32 = 1.0;

/// How the traced top view (in its own units) is placed in the drawing: the
/// trace's point `TRACE_ORIGIN` lands on `MOUSE_ORIGIN`, scaled by
/// `TRACE_SCALE`.
const TRACE_SCALE: f32 = 0.8;
const TRACE_ORIGIN: (f32, f32) = (0.0, 0.0);
const MOUSE_ORIGIN: (f32, f32) = (200.0, 12.0);

const CHIP_W: f32 = 72.0;
const CHIP_H: f32 = 28.0;
/// The chips for the buttons on the left go above the thumb grid's panel.
const CHIP_LEFT_X: f32 = 40.0;
const CHIP_RIGHT_X: f32 = 500.0;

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
const BODY: &str = "M128,1 C160,-1 200,4 240,22 C265,32 280,40 285,50 C289,62 290,85 294,96 C298,110 305,125 319,132 C332,140 340,150 342,170 L344,205 C344,240 342,270 340,288 C337,330 330,350 324,372 C316,410 300,440 286,468 C268,500 240,530 206,540 C180,548 140,548 112,540 C85,530 65,505 49,480 C35,456 22,430 15,396 L10,370 L10,110 C11,90 14,70 19,60 C24,46 34,36 56,24 C80,12 100,6 128,1 Z";
const CONTOURS: [&str; 2] = [
    "M12,140 C25,142 35,170 40,200 L42,365 C40,380 30,392 15,396",
    "M300,120 C300,200 290,300 278,380 C270,430 255,470 230,505",
];
const CLICK_LEFT: &str = "M132,1 L134,1 L134,196 C100,200 72,201 42,196 C36,172 26,148 12,140 L10,110 C11,90 14,70 19,60 C24,46 34,36 56,24 C80,12 105,5 132,1 Z";
const CLICK_RIGHT: &str = "M180,1 C205,3 240,18 268,31 C284,40 289,62 292,90 C295,120 297,155 298,192 C260,201 215,200 180,196 Z";
/// The two buttons set into the left click's outer edge, front and back.
const EDGE_FRONT: &str = "M50.7,27.0 L49,27 L49,82 L12.4,85.0 L12.4,84.8 L12.6,83.9 L12.7,83.0 L12.9,82.1 L13.0,81.2 L13.2,80.4 L13.3,79.5 L13.5,78.7 L13.6,77.8 L13.8,77.0 L14.0,76.2 L14.1,75.3 L14.3,74.5 L14.5,73.7 L14.7,73.0 L14.9,72.2 L15.0,71.4 L15.2,70.7 L15.4,69.9 L15.6,69.2 L15.8,68.5 L16.0,67.8 L16.2,67.1 L16.5,66.4 L16.7,65.8 L16.9,65.1 L17.1,64.5 L17.3,63.9 L17.6,63.3 L17.8,62.7 L18.0,62.1 L18.3,61.6 L18.5,61.0 L18.8,60.5 L19.0,60.0 L19.3,59.3 L19.5,58.6 L19.8,57.9 L20.1,57.3 L20.4,56.6 L20.7,55.9 L21.0,55.3 L21.3,54.6 L21.6,53.9 L21.9,53.3 L22.3,52.7 L22.7,52.0 L23.0,51.4 L23.4,50.8 L23.8,50.2 L24.2,49.5 L24.6,48.9 L25.0,48.3 L25.5,47.7 L25.9,47.1 L26.4,46.5 L26.9,45.9 L27.3,45.3 L27.8,44.7 L28.4,44.1 L28.9,43.6 L29.4,43.0 L30.0,42.4 L30.5,41.8 L31.1,41.2 L31.7,40.7 L32.3,40.1 L33.0,39.5 L33.6,39.0 L34.2,38.4 L34.9,37.8 L35.6,37.3 L36.3,36.7 L37.0,36.1 L37.7,35.6 L38.5,35.0 L39.3,34.4 L40.0,33.9 L40.8,33.3 L41.6,32.7 L42.5,32.1 L43.3,31.6 L44.2,31.0 L45.1,30.4 L46.0,29.9 L46.9,29.3 L47.8,28.7 L48.8,28.1 L49.8,27.5 L50.7,27.0 Z";
const EDGE_BACK: &str = "M12.0,88.0 L49,85 L50,136 L12.0,140.0 L11.9,139.0 L11.9,138.0 L11.8,137.0 L11.7,136.0 L11.7,135.0 L11.6,134.0 L11.5,133.0 L11.5,132.0 L11.4,131.0 L11.3,130.0 L11.3,129.0 L11.2,128.0 L11.1,127.0 L11.1,126.0 L11.0,125.0 L10.9,124.0 L10.9,123.0 L10.8,122.0 L10.7,121.0 L10.7,120.0 L10.6,119.0 L10.5,118.0 L10.5,117.0 L10.4,116.0 L10.3,115.0 L10.3,114.0 L10.2,113.0 L10.1,112.0 L10.1,111.0 L10.0,110.0 L10.1,109.0 L10.1,108.0 L10.2,107.0 L10.2,106.0 L10.3,105.0 L10.4,104.0 L10.4,103.0 L10.5,102.0 L10.6,101.0 L10.7,100.0 L10.8,99.1 L10.8,98.1 L10.9,97.1 L11.0,96.1 L11.1,95.2 L11.2,94.2 L11.3,93.2 L11.4,92.3 L11.6,91.3 L11.7,90.4 L11.8,89.4 L11.9,88.5 L12.0,88.0 Z";
const RIDGE: &str =
    "M134,1 L180,1 L180,290 C180,298 175,302 168,302 L146,302 C139,302 134,298 134,290 Z";
const TILT_LEFT_CHEVRON: &str = "M124,115 L118,123 L124,131";
const TILT_RIGHT_CHEVRON: &str = "M190,115 L196,123 L190,131";
/// The wheel: x, y, width, height, corner radius.
const WHEEL: (f32, f32, f32, f32, f32) = (140.0, 72.0, 32.0, 106.0, 6.0);
const WHEEL_TREAD_FIRST_Y: f32 = 82.0;
const WHEEL_TREAD_STEP: f32 = 7.0;
const WHEEL_TREADS: usize = 13;
/// The wheel's two light strips, as x positions spanning `WHEEL_LED_Y`.
const WHEEL_LED_X: [f32; 2] = [137.0, 175.0];
const WHEEL_LED_Y: (f32, f32) = (76.0, 174.0);
/// The logo light: centre and radii.
const LOGO_LED: (f32, f32, f32, f32) = (160.0, 432.0, 34.0, 30.0);
/// The side plate's buttons in trace order (later ones sit on top), one per
/// grid key: x, y, width, height. Column 1 sticks out furthest.
const SIDE_PLATE: [(f32, f32, f32, f32); 12] = [
    (2.0, 222.0, 9.0, 24.0),
    (9.0, 212.0, 13.0, 30.0),
    (20.0, 202.0, 18.0, 34.0),
    (2.0, 263.0, 9.0, 24.0),
    (9.0, 253.0, 13.0, 30.0),
    (20.0, 243.0, 18.0, 34.0),
    (2.0, 303.0, 9.0, 24.0),
    (9.0, 293.0, 13.0, 30.0),
    (20.0, 283.0, 18.0, 34.0),
    (2.0, 343.0, 9.0, 24.0),
    (9.0, 333.0, 13.0, 30.0),
    (20.0, 323.0, 18.0, 34.0),
];
/// The six-button plate on the mouse: two columns of three, front to back.
/// The plate numbers its buttons in a ring, so the outer column reads 1, 2,
/// 3 and the inner one 6, 5, 4 (recorded: docs/captures/naga-v3-pro-plates.log).
/// A box in trace units: x, y, width, height.
type TraceBox = (f32, f32, f32, f32);

const SIX_PLATE: [(KeyId, TraceBox); 6] = [
    (KeyId::NagaGrid01, (2.0, 210.0, 14.0, 46.0)),
    (KeyId::NagaGrid02, (2.0, 262.0, 14.0, 46.0)),
    (KeyId::NagaGrid03, (2.0, 314.0, 14.0, 46.0)),
    (KeyId::NagaGrid06, (14.0, 206.0, 24.0, 46.0)),
    (KeyId::NagaGrid05, (14.0, 258.0, 24.0, 46.0)),
    (KeyId::NagaGrid04, (14.0, 310.0, 24.0, 46.0)),
];
/// The six-button plate's keys in the panel: front to back, outer row then
/// inner row, as on the mouse.
const SIX_PANEL: [[KeyId; 3]; 2] = [
    [KeyId::NagaGrid01, KeyId::NagaGrid02, KeyId::NagaGrid03],
    [KeyId::NagaGrid06, KeyId::NagaGrid05, KeyId::NagaGrid04],
];
/// The two-button plate on the mouse, front then back. They send the
/// mouse's own Forward and Back and are not remapped.
const TWO_PLATE: [(&str, TraceBox); 2] = [
    ("Forward", (4.0, 228.0, 32.0, 44.0)),
    ("Back", (4.0, 282.0, 32.0, 44.0)),
];
const SIDE_PLATE_RADIUS: f32 = 5.0;
/// Where the leader to the thumb grid panel leaves the side plate.
const SIDE_PLATE_ANCHOR: (f32, f32) = (2.0, 284.5);

#[derive(Debug, Clone)]
pub struct NagaV3ProDrawing {
    /// The window's colours, from the desktop's palette.
    pub colors: crate::theme::Colors,
    /// The side plate on the mouse.
    pub plate: SidePlate,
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

/// A traced path, in drawing space.
fn traced_path(data: &str) -> Path {
    crate::draw::trace::path(data, at)
}

/// A button that sits on the mouse: its label chip beside the mouse, its
/// own area on the mouse, and the point on the mouse its leader runs to.
struct OnMouse {
    id: KeyId,
    chip: Rectangle,
    area: Rectangle,
    anchor: Point,
}

fn on_mouse_buttons() -> [OnMouse; 6] {
    let left_chip = |center_y: f32| rect(CHIP_LEFT_X, center_y - CHIP_H / 2.0, CHIP_W, CHIP_H);
    let right_chip = |center_y: f32| rect(CHIP_RIGHT_X, center_y - CHIP_H / 2.0, CHIP_W, CHIP_H);
    [
        OnMouse {
            id: KeyId::NagaEdgeFront,
            chip: left_chip(30.0),
            area: traced_rect(16.0, 42.0, 32.0, 40.0),
            anchor: at(21.0, 56.0),
        },
        OnMouse {
            id: KeyId::NagaEdgeBack,
            chip: left_chip(66.0),
            area: traced_rect(13.0, 90.0, 35.0, 46.0),
            anchor: at(10.0, 113.0),
        },
        OnMouse {
            id: KeyId::NagaTiltLeft,
            chip: left_chip(102.0),
            area: traced_rect(112.0, 113.0, 14.0, 20.0),
            anchor: at(118.0, 123.0),
        },
        OnMouse {
            id: KeyId::NagaTiltRight,
            chip: right_chip(at(0.0, 123.0).y),
            area: traced_rect(188.0, 113.0, 14.0, 20.0),
            anchor: at(196.0, 123.0),
        },
        OnMouse {
            id: KeyId::NagaTopFront,
            chip: right_chip(at(0.0, 218.0).y),
            area: traced_rect(142.0, 203.0, 34.0, 30.0),
            anchor: at(176.0, 218.0),
        },
        OnMouse {
            id: KeyId::NagaTopBack,
            chip: right_chip(at(0.0, 259.0).y + 4.0),
            area: traced_rect(142.0, 243.0, 34.0, 32.0),
            anchor: at(176.0, 259.0),
        },
    ]
}

/// The plate's buttons on the drawn mouse, in drawing order (later ones sit
/// on top): the key each one is, or `None` for a button that is not
/// remapped, with its place in trace units.
fn plate_on_mouse(plate: SidePlate) -> Vec<(Option<KeyId>, TraceBox)> {
    match plate {
        SidePlate::Twelve => GRID
            .iter()
            .zip(SIDE_PLATE)
            .map(|(id, area)| (Some(*id), area))
            .collect(),
        SidePlate::Six => SIX_PLATE
            .iter()
            .map(|(id, area)| (Some(*id), *area))
            .collect(),
        SidePlate::Two => TWO_PLATE.iter().map(|(_, area)| (None, *area)).collect(),
    }
}

/// A cell of the plate's panel: a key, or a named button that is not
/// remapped.
enum PanelCell {
    Key(KeyId),
    Fixed(&'static str),
}

fn panel_rows(plate: SidePlate) -> Vec<Vec<PanelCell>> {
    match plate {
        SidePlate::Twelve => GRID
            .chunks(GRID_COLUMNS)
            .map(|row| row.iter().map(|id| PanelCell::Key(*id)).collect())
            .collect(),
        SidePlate::Six => SIX_PANEL
            .iter()
            .map(|row| row.iter().map(|id| PanelCell::Key(*id)).collect())
            .collect(),
        SidePlate::Two => TWO_PLATE
            .iter()
            .map(|(name, _)| vec![PanelCell::Fixed(name)])
            .collect(),
    }
}

/// The panel's cells with their places, centred on where the twelve-button
/// panel sits. A row of one spans the panel's width.
fn panel_cells(plate: SidePlate) -> Vec<(PanelCell, Rectangle)> {
    let rows = panel_rows(plate);
    let full_height = 4.0 * GRID_KEY + 3.0 * GRID_GAP;
    let height = rows.len() as f32 * GRID_KEY + (rows.len() as f32 - 1.0) * GRID_GAP;
    let top = GRID_Y + (full_height - height) / 2.0;
    let full_width = GRID_COLUMNS as f32 * GRID_KEY + (GRID_COLUMNS as f32 - 1.0) * GRID_GAP;
    let mut out = Vec::new();
    for (row, cells) in rows.into_iter().enumerate() {
        let y = top + row as f32 * (GRID_KEY + GRID_GAP);
        let count = cells.len() as f32;
        let width = (full_width - (count - 1.0) * GRID_GAP) / count;
        for (column, cell) in cells.into_iter().enumerate() {
            let x = GRID_X + column as f32 * (width + GRID_GAP);
            out.push((cell, rect(x, y, width, GRID_KEY)));
        }
    }
    out
}

/// The plate's side panel, around its cells.
fn grid_panel(plate: SidePlate) -> Rectangle {
    let cells = panel_cells(plate);
    let top = cells
        .iter()
        .map(|(_, area)| area.y)
        .fold(f32::MAX, f32::min);
    let bottom = cells
        .iter()
        .map(|(_, area)| area.y + area.height)
        .fold(f32::MIN, f32::max);
    rect(
        GRID_X - 12.0,
        top - 12.0,
        3.0 * GRID_KEY + 2.0 * GRID_GAP + 24.0,
        bottom - top + 24.0,
    )
}

/// Each button's labelled area (its chip, or its key in the panel), in
/// drawing space, with its corner radius. Every button on the plate has
/// exactly one.
fn button_rects(plate: SidePlate) -> Vec<(KeyId, Rectangle, f32)> {
    let mut out: Vec<(KeyId, Rectangle, f32)> = on_mouse_buttons()
        .into_iter()
        .map(|button| (button.id, button.chip, 8.0))
        .collect();
    for (cell, area) in panel_cells(plate) {
        if let PanelCell::Key(id) = cell {
            out.push((id, area, 7.0));
        }
    }
    out
}

/// The buttons' own areas on the drawn mouse, topmost first, so a click on
/// the mouse picks the button as well as a click on its label does.
fn mouse_areas(plate: SidePlate) -> Vec<(KeyId, Rectangle)> {
    let mut out: Vec<(KeyId, Rectangle)> = on_mouse_buttons()
        .into_iter()
        .map(|button| (button.id, button.area))
        .collect();
    for (id, (x, y, w, h)) in plate_on_mouse(plate).into_iter().rev() {
        if let Some(id) = id {
            out.push((id, traced_rect(x, y, w, h)));
        }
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
        KeyId::NagaEdgeFront => "F13",
        KeyId::NagaEdgeBack => "F14",
        KeyId::NagaTopFront => "/",
        KeyId::NagaTopBack => "F18",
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

pub fn hit_test(point: Point, size: Size, plate: SidePlate) -> Option<KeyId> {
    let (scale, offset) = fit(size);
    let local = Point::new((point.x - offset.x) / scale, (point.y - offset.y) / scale);
    button_rects(plate)
        .into_iter()
        .map(|(id, area, _)| (id, area))
        .chain(mouse_areas(plate))
        .find(|(_, area)| area.contains(local))
        .map(|(id, _)| id)
}

impl NagaV3ProDrawing {
    pub fn draw(&self, bounds: Rectangle) -> Vec<Op> {
        let opacity = if self.faded {
            theme::DISCONNECTED_OPACITY
        } else {
            FULL_OPACITY
        };
        let body = with_opacity(self.colors.surface, opacity);
        let recess = with_opacity(self.colors.background, opacity);
        let edge = with_opacity(self.colors.line_strong, opacity);
        let seam = with_opacity(self.colors.line, opacity);
        let wheel_fill = with_opacity(self.colors.raised, opacity);
        let bound_fill = with_opacity(self.colors.key, opacity);
        let unbound_fill = with_opacity(self.colors.key_unbound, opacity);
        let hover_fill = with_opacity(self.colors.key_hover, opacity);
        let text_color = with_opacity(self.colors.text, self.colors.label_opacity(opacity));
        let faint = with_opacity(self.colors.text_faint, self.colors.label_opacity(opacity));
        let accent = with_opacity(self.colors.accent, opacity);
        let light = with_opacity(self.colors.accent_soft, opacity);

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

        let mut frame = Frame::new(bounds.size());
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
            canvas::border::Radius::from(wr * TRACE_SCALE),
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

        // The side plate: each button lights with its key in the panel. A
        // button that is not remapped stays plain.
        for (id, (x, y, w, h)) in plate_on_mouse(self.plate) {
            let area = traced_rect(x, y, w, h);
            let path = Path::rounded_rectangle(
                area.position(),
                area.size(),
                canvas::border::Radius::from(SIDE_PLATE_RADIUS * TRACE_SCALE),
            );
            match id {
                Some(id) => {
                    frame.fill(&path, fill_for(id));
                    frame.stroke(&path, outline_for(id));
                }
                None => {
                    frame.fill(&path, unbound_fill);
                    frame.stroke(&path, Stroke::default().with_color(edge).with_width(1.0));
                }
            }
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
                KeyId::NagaEdgeFront | KeyId::NagaEdgeBack => {
                    let path = traced_path(if id == KeyId::NagaEdgeFront {
                        EDGE_FRONT
                    } else {
                        EDGE_BACK
                    });
                    frame.fill(&path, fill_for(id));
                    frame.stroke(&path, outline_for(id));
                }
                _ => {
                    let path = Path::rounded_rectangle(
                        button.area.position(),
                        button.area.size(),
                        canvas::border::Radius::from(5.0 * TRACE_SCALE),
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
            let leader = if self.selected == Some(id) {
                accent
            } else {
                seam
            };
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
                size: Pixels(size),
                horizontal_alignment: Horizontal::Center,
                vertical_alignment: Vertical::Center,
            });
        };
        // The clicks stay as they are; they are named for orientation.
        label(&mut frame, "Primary", at(92.0, 165.0), 11.0, faint);
        label(&mut frame, "Secondary", at(238.0, 165.0), 11.0, faint);

        // The thumb grid's panel, joined to the side plate.
        let panel = grid_panel(self.plate);
        let plate = at(SIDE_PLATE_ANCHOR.0, SIDE_PLATE_ANCHOR.1);
        frame.stroke(
            &Path::line(plate, Point::new(panel.x + panel.width, plate.y)),
            Stroke::default().with_color(seam).with_width(1.0),
        );
        let panel_path = Path::rounded_rectangle(
            panel.position(),
            panel.size(),
            canvas::border::Radius::from(18.0),
        );
        frame.fill(&panel_path, body);
        frame.stroke(
            &panel_path,
            Stroke::default().with_color(edge).with_width(2.0),
        );
        label(
            &mut frame,
            if self.plate == SidePlate::Two {
                "Side buttons"
            } else {
                "Thumb grid"
            },
            Point::new(panel.center_x(), panel.y - 16.0),
            12.0,
            faint,
        );
        // The two-button plate's buttons stay the mouse's Back and Forward.
        for (cell, area) in panel_cells(self.plate) {
            if let PanelCell::Fixed(name) = cell {
                let path = Path::rounded_rectangle(
                    area.position(),
                    area.size(),
                    canvas::border::Radius::from(7.0),
                );
                frame.fill(&path, unbound_fill);
                label(&mut frame, name, area.center(), 13.0, faint);
            }
        }
        if self.plate == SidePlate::Two {
            label(
                &mut frame,
                "Not remapped",
                Point::new(panel.center_x(), panel.y + panel.height + 16.0),
                11.0,
                faint,
            );
        }

        for (id, area, radius) in button_rects(self.plate) {
            let binding = self.bindings.get(&id);
            let path = Path::rounded_rectangle(
                area.position(),
                area.size(),
                canvas::border::Radius::from(radius),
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
        frame.into_ops()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use venomap_core::types::DeviceModel;

    #[test]
    fn each_plate_draws_exactly_its_own_buttons() {
        for plate in SidePlate::ALL {
            let drawn: Vec<KeyId> = button_rects(plate)
                .into_iter()
                .map(|(id, _, _)| id)
                .collect();
            for key in KeyId::ALL {
                let count = drawn.iter().filter(|id| **id == key).count();
                let expected = usize::from(DeviceModel::NagaV3Pro.has_key(key) && plate.has(key));
                assert_eq!(count, expected, "{key:?} on {plate:?}");
            }
        }
    }

    #[test]
    fn a_click_finds_the_button_under_it_at_any_size() {
        for plate in SidePlate::ALL {
            for size in [
                Size::new(W, H),
                Size::new(900.0, 500.0),
                Size::new(300.0, 700.0),
            ] {
                let (scale, offset) = fit(size);
                for (id, area, _) in button_rects(plate) {
                    let centre = Point::new(
                        area.center_x() * scale + offset.x,
                        area.center_y() * scale + offset.y,
                    );
                    assert_eq!(
                        hit_test(centre, size, plate),
                        Some(id),
                        "{plate:?} {size:?}"
                    );
                }
            }
            assert_eq!(hit_test(Point::new(1.0, 1.0), Size::new(W, H), plate), None);
        }
    }

    #[test]
    fn a_click_on_the_mouse_picks_the_button_there() {
        let size = Size::new(W, H);
        for plate in SidePlate::ALL {
            for button in on_mouse_buttons() {
                assert_eq!(hit_test(button.area.center(), size, plate), Some(button.id));
            }
            // The outer end of each plate button, which no later button
            // covers, picks that button; a button that is not remapped picks
            // nothing.
            for (id, (x, y, _, h)) in plate_on_mouse(plate) {
                let visible = at(x + 1.0, y + h - 2.0);
                assert_eq!(hit_test(visible, size, plate), id, "{plate:?} {id:?}");
            }
            // The wheel and the clicks pick nothing.
            assert_eq!(hit_test(at(156.0, 130.0), size, plate), None);
            assert_eq!(hit_test(at(240.0, 150.0), size, plate), None);
        }
    }

    #[test]
    fn the_two_button_plate_offers_nothing_to_remap() {
        assert!(button_rects(SidePlate::Two)
            .iter()
            .all(|(id, _, _)| id.naga_grid_number().is_none()));
        for (cell, area) in panel_cells(SidePlate::Two) {
            assert!(matches!(cell, PanelCell::Fixed(_)));
            assert_eq!(
                hit_test(area.center(), Size::new(W, H), SidePlate::Two),
                None
            );
        }
    }

    #[test]
    fn nothing_leaves_the_drawing_or_overlaps() {
        let whole = rect(0.0, 0.0, W, H);
        for plate in SidePlate::ALL {
            let labelled = button_rects(plate);
            for (id, area, _) in &labelled {
                assert!(
                    whole.contains(area.position())
                        && whole.contains(Point::new(area.x + area.width, area.y + area.height)),
                    "{id:?} leaves the drawing"
                );
                for (other, other_area, _) in &labelled {
                    if other != id {
                        assert!(
                            area.intersection(other_area).is_none(),
                            "{id:?} / {other:?}"
                        );
                    }
                }
                for (_, mouse_area) in mouse_areas(plate) {
                    assert!(
                        area.intersection(&mouse_area).is_none(),
                        "{id:?} covers the mouse"
                    );
                }
            }
            let panel = grid_panel(plate);
            assert!(
                panel.x + panel.width < at(2.0, 0.0).x,
                "the panel clears the side plate"
            );
            // The chips on the left sit above the panel and its caption.
            for button in on_mouse_buttons() {
                if button.chip.x < panel.x + panel.width {
                    assert!(
                        button.chip.y + button.chip.height < panel.y - 22.0,
                        "{:?} on {plate:?}",
                        button.id
                    );
                }
            }
        }
        for (x, y) in crate::draw::trace::points(BODY) {
            assert!(whole.contains(at(x, y)), "the mouse leaves the drawing");
        }
    }

    #[test]
    fn the_six_button_plate_numbers_its_ring_as_recorded() {
        let keys: Vec<KeyId> = panel_cells(SidePlate::Six)
            .into_iter()
            .filter_map(|(cell, _)| match cell {
                PanelCell::Key(id) => Some(id),
                PanelCell::Fixed(_) => None,
            })
            .collect();
        assert_eq!(
            keys,
            [
                KeyId::NagaGrid01,
                KeyId::NagaGrid02,
                KeyId::NagaGrid03,
                KeyId::NagaGrid06,
                KeyId::NagaGrid05,
                KeyId::NagaGrid04
            ]
        );
    }

    #[test]
    fn traced_paths_parse_every_point() {
        for data in [
            BODY,
            CLICK_LEFT,
            CLICK_RIGHT,
            EDGE_FRONT,
            EDGE_BACK,
            RIDGE,
            TILT_LEFT_CHEVRON,
            TILT_RIGHT_CHEVRON,
        ]
        .into_iter()
        .chain(CONTOURS)
        {
            assert!(!crate::draw::trace::points(data).is_empty());
        }
    }

    #[test]
    fn unbound_buttons_name_what_they_send_in_driver_mode() {
        assert_eq!(native_label(KeyId::NagaEdgeFront), "F13");
        assert_eq!(native_label(KeyId::NagaTopFront), "/");
        for (id, _, _) in button_rects(SidePlate::Twelve) {
            assert!(!native_label(id).is_empty(), "{id:?}");
        }
    }
}
