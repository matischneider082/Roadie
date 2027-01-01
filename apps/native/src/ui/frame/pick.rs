//! Roadie, the pick: a guitar pick with a window for its eyes. What it may look like stands in docs/develop/look.md, and
//! the browser has the same outline in `pickLook.ts`. Here it is small and at rest.

use crate::theme;
use eframe::egui::{epaint::CubicBezierShape, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};

/// The field in which it is drawn, with the tip down.
const FIELD: [f32; 2] = [104.0, 108.0];

/// Where the outline begins, and then the two handles and the end of each curve.
const BEGINS: [f32; 2] = [50.0, 5.0];
const CURVES: [[[f32; 2]; 3]; 7] = [
    [[66.0, 5.0], [82.0, 8.0], [90.0, 14.0]],
    [[98.0, 21.0], [97.0, 34.0], [92.0, 46.0]],
    [[84.0, 66.0], [70.0, 86.0], [59.0, 98.0]],
    [[54.0, 103.5], [46.0, 103.5], [41.0, 98.0]],
    [[30.0, 86.0], [16.0, 66.0], [8.0, 46.0]],
    [[3.0, 34.0], [2.0, 21.0], [10.0, 14.0]],
    [[18.0, 8.0], [34.0, 5.0], [50.0, 5.0]],
];

/// How wide it is when it is this high.
pub fn width(high: f32) -> f32 {
    high * FIELD[0] / FIELD[1]
}

/// Only a picture: whoever shows it says in words what it is for.
pub fn pick(painter: &Painter, center: Pos2, high: f32) {
    let scale = high / FIELD[1];
    let at = |[x, y]: [f32; 2]| center + vec2(x - 50.0, y - FIELD[1] / 2.0) * scale;
    let mut outline = vec![];
    let mut from = at(BEGINS);
    for curve in CURVES {
        let [a, b, to] = curve.map(at);
        let curve = [from, a, b, to];
        let curve =
            CubicBezierShape::from_points_stroke(curve, false, Color32::TRANSPARENT, Stroke::NONE);
        outline.extend(curve.flatten(Some(0.05)).into_iter().skip(1));
        from = to;
    }
    painter.add(Shape::convex_polygon(outline, theme::PICK, Stroke::NONE));
    let part = |x: f32, y: f32, wide: f32, high: f32| {
        Rect::from_min_size(at([x, y]), vec2(wide, high) * scale)
    };
    painter.rect_filled(
        part(19.0, 26.0, 62.0, 35.0),
        16.5 * scale,
        theme::PICK_WINDOW,
    );
    for x in [32.0, 58.0] {
        painter.rect_filled(part(x, 35.0, 10.0, 17.0), 5.0 * scale, theme::PICK_EYES);
    }
}
