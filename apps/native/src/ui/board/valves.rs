//! The two valves of the app's own amplifier, as in its icon. They stand free, and are the only thing here that is
//! drawn for its looks: round shoulders, the dark cap where the metal has settled on the glass, a plate, and one bent
//! wire that glows with Gain.

use crate::{
    theme,
    ui::widgets::paint::{curve, halo, stroke, Lines},
};
use eframe::egui::{
    lerp, pos2, vec2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2,
};
use std::f32::consts::PI;

/// How brightly they glow: 0 dark, 1 full. They are warm as soon as the amplifier is on.
pub fn heat(gain: f32, on: bool) -> f32 {
    if on {
        0.22 + 0.78 * gain.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The highest they get.
const HIGHEST: f32 = 112.0;
/// Width of the glass as a share of the height of a valve.
const WIDE: f32 = 0.37;
/// From one valve to the next, in widths.
const APART: f32 = 1.3;
/// Of the foot, as a share of the height.
const FOOT_HIGH: f32 = 0.10;
/// How much of the height is above the glass: the tip where it was closed.
const TIP: f32 = 7.0;
const HOT_LINE: Color32 = Color32::from_rgb(0xff, 0xc9, 0x8f);
const DULL_HEATER: Color32 = Color32::from_rgb(0xe8, 0x92, 0x45);
const HOT_HEATER: Color32 = Color32::from_rgb(0xff, 0xf3, 0xdc);
const HOT_PLATE: Color32 = Color32::from_rgb(0x74, 0x3a, 0x1d);
const COLD_PLATE: Color32 = Color32::from_rgb(0x27, 0x2f, 0x2e);
const LIGHT: Color32 = Color32::from_rgb(0xff, 0xa4, 0x55);
const CAP: Color32 = Color32::from_rgb(0x9d, 0xa8, 0xa5);
const FOOT: Color32 = Color32::from_rgb(0x46, 0x50, 0x4d);

/// Where they stand: the middle of the foot of each, and how high they are. They begin at the left edge of `window` and
/// stand on its lower one.
fn places(window: Rect) -> ([Pos2; 2], f32) {
    // Next to each other in the room there is, clear of the first knob.
    let most = (window.width() - 14.0) / (WIDE * (1.0 + APART));
    let high = window.height().min(HIGHEST).min(most);
    let wide = high * WIDE;
    let first = pos2(window.left() + wide / 2.0, window.bottom());
    ([first, first + vec2(wide * APART, 0.0)], high)
}

/// Both of them in this part of the board.
pub fn paint(painter: &Painter, window: Rect, heat: f32) {
    let (feet, high) = places(window);
    let middle = pos2((feet[0].x + feet[1].x) / 2.0, feet[0].y - high * 0.42);
    halo(painter, middle, high * 1.05, 0.5 * heat);
    for foot in feet {
        valve(painter, foot, high, heat);
    }
}

/// Where they would stand, while there is no amplifier: two empty outlines, dotted like every empty place on the board.
pub fn paint_empty(painter: &Painter, window: Rect) {
    let (feet, high) = places(window);
    // Without the tip, which is too small for dots.
    let mut round = glass(high);
    round.retain(|(up, _)| *up < high - TIP - 0.2);
    for foot in feet {
        let mut way = side(foot, &round, -1.0);
        let mut back = side(foot, &round, 1.0);
        back.reverse();
        way.extend(back);
        let dots = Shape::dotted_line(&way, theme::ENGRAVED, 4.6, 0.9);
        painter.extend(dots);
        let stand = stand(foot, high);
        let line = stroke(painter, 1.0, theme::HAIR);
        painter.rect_stroke(stand, 2.5, line, StrokeKind::Inside);
    }
}

/// The glass from its foot to its tip: heights above the foot and half the width there.
fn glass(high: f32) -> Vec<(f32, f32)> {
    let wide = high * WIDE;
    let half = wide / 2.0;
    let foot = high * FOOT_HIGH;
    let dome = wide * 0.52;
    let top = high - TIP;
    let mut way = vec![];
    // It narrows a little where it goes into its foot.
    for i in 0..=8 {
        let t = i as f32 / 8.0;
        let soft = t * t * (3.0 - 2.0 * t);
        way.push((
            foot + t * high * 0.15,
            lerp(half - wide * 0.10..=half, soft),
        ));
    }
    for i in 0..=22 {
        let a = PI / 2.0 * i as f32 / 22.0;
        let across = half * a.cos();
        if across < 3.0 {
            break;
        }
        way.push((top - dome + dome * a.sin(), across));
    }
    // The tip where the glass was closed. It stands upright on the dome.
    let joint = top - dome + dome * (1.0 - (3.0 / half).powi(2)).max(0.0).sqrt();
    if way.last().is_some_and(|(up, _)| *up < joint - 0.01) {
        way.push((joint, 3.0));
    }
    way.push((top + 3.0, 3.0));
    for i in 1..=6 {
        let a = PI / 2.0 * i as f32 / 6.0;
        way.push((top + 3.0 + 3.0 * a.sin(), 3.0 * a.cos()));
    }
    way
}

/// One side of a shape that is the same on both sides of its middle.
fn side(foot: Pos2, way: &[(f32, f32)], sign: f32) -> Vec<Pos2> {
    let at = |(up, half): &(f32, f32)| pos2(foot.x + sign * half, foot.y - up);
    way.iter().map(at).collect()
}

/// Such a shape filled, with a colour for every height.
fn body(painter: &Painter, foot: Pos2, way: &[(f32, f32)], color: impl Fn(f32) -> Color32) {
    let mut mesh = Mesh::default();
    for (i, (up, half)) in way.iter().enumerate() {
        let color = color(*up);
        mesh.colored_vertex(pos2(foot.x - half, foot.y - up), color);
        mesh.colored_vertex(pos2(foot.x + half, foot.y - up), color);
        if i > 0 {
            let n = 2 * i as u32;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n, n + 1);
        }
    }
    painter.add(mesh);
}

/// Light along the heater: strongest on the wire, gone `reach` outside of it, and still there in the middle, which is
/// `inside` away. One mesh, so that it has no steps.
fn glow(painter: &Painter, wire: &[Pos2], reach: f32, inside: f32, color: Color32) {
    let mut mesh = Mesh::default();
    let near = color.gamma_multiply(0.4);
    let between = color.gamma_multiply(0.62);
    for (i, at) in wire.iter().enumerate() {
        let before = wire[i.saturating_sub(1)];
        let after = wire[(i + 1).min(wire.len() - 1)];
        // The wire goes up at the left and comes down at the right.
        let across: Vec2 = -(after - before).normalized().rot90();
        for (way, ink) in [
            (-reach, Color32::TRANSPARENT),
            (-0.45 * reach, near),
            (0.0, color),
            (0.6 * inside, between),
            (inside, between),
        ] {
            mesh.colored_vertex(*at + across * way, ink);
        }
        if i > 0 {
            let n = 5 * i as u32;
            for k in 0..4 {
                mesh.add_triangle(n - 5 + k, n - 4 + k, n + k);
                mesh.add_triangle(n - 4 + k, n + k, n + 1 + k);
            }
        }
    }
    painter.add(mesh);
}

/// What it stands in.
fn stand(foot: Pos2, high: f32) -> Rect {
    let half = high * WIDE * 0.48;
    Rect::from_min_max(
        pos2(foot.x - half, foot.y - high * FOOT_HIGH),
        pos2(foot.x + half, foot.y),
    )
}

fn valve(painter: &Painter, foot: Pos2, high: f32, heat: f32) {
    let wide = high * WIDE;
    let warm =
        |cold: Color32, hot: Color32, share: f32| theme::mix(cold, hot, (share * heat).min(1.0));
    let way = glass(high);
    // The light fills the glass from below.
    body(painter, foot, &way, |up| {
        let share = 1.0 - up / high;
        LIGHT.gamma_multiply((0.03 + 0.48 * share * share) * heat.sqrt())
    });
    let base = high * FOOT_HIGH;
    let dome = wide * 0.52;
    let shoulder = high - TIP - dome;

    // The plate, a dark sheet between two rods.
    let (low, up) = (base + high * 0.13, shoulder - wide * 0.36);
    let plate = Rect::from_min_max(
        pos2(foot.x - wide * 0.3, foot.y - up),
        pos2(foot.x + wide * 0.3, foot.y - low),
    );
    painter.rect_filled(plate, 1.5, warm(COLD_PLATE, HOT_PLATE, 1.0));
    let rod = warm(theme::ENGRAVED, HOT_LINE, 0.6);
    let mut rods = Lines::new(painter);
    for y in [low, up] {
        let across = foot.x - wide * 0.39..=foot.x + wide * 0.39;
        rods.across(across, foot.y - y, 1.25, rod);
    }
    rods.paint(painter);

    // The heater: one bent wire, and its glow.
    let bend = wide * 0.115;
    let turn = up - (up - low) * 0.2 - bend;
    let mut wire: Vec<Pos2> = vec![pos2(foot.x - bend, foot.y - base - 1.0)];
    wire.extend((0..=16).map(|i| {
        let a = PI - PI * i as f32 / 16.0;
        pos2(foot.x + bend * a.cos(), foot.y - turn - bend * a.sin())
    }));
    wire.push(pos2(foot.x + bend, foot.y - base - 1.0));
    if heat > 0.0 {
        let light = theme::HALO.gamma_multiply(0.75 * heat);
        glow(painter, &wire, 7.0, bend, light);
    }
    // Metal that begins to glow is orange, and nearly white only when it is hot.
    let ink = if heat > 0.0 {
        theme::mix(DULL_HEATER, HOT_HEATER, heat)
    } else {
        theme::ENGRAVED
    };
    curve(painter, wire, 2.1, ink);

    // The dark cap under the shoulder, where the metal has settled on the glass. Its lower edge hangs like a curtain.
    let dark = warm(CAP, HOT_LINE, 0.5);
    cap(painter, foot, shoulder, dome, wide / 2.0 - 2.8, dark);

    // Light from above on the left shoulder.
    let shine = |a: f32| {
        let (x, y) = (wide / 2.0 - 5.6, dome - 5.6);
        pos2(foot.x - x * a.cos(), foot.y - shoulder - y * a.sin())
    };
    let line: Vec<Pos2> = (0..=10).map(|i| shine(0.25 + 0.075 * i as f32)).collect();
    curve(painter, line, 1.4, theme::IVORY.gamma_multiply(0.34));

    // The glass itself, one line around it.
    let mut outline = side(foot, &way, -1.0);
    let mut back = side(foot, &way, 1.0);
    back.reverse();
    outline.extend(back);
    let line = stroke(painter, 1.5, warm(theme::QUIET, HOT_LINE, 0.75));
    painter.add(Shape::line(outline, Stroke::new(line.width, line.color)));

    let stand = stand(foot, high);
    painter.rect_filled(stand, 2.5, FOOT);
    let rim = warm(theme::QUIET, HOT_LINE, 0.8);
    let mut edge = Lines::new(painter);
    edge.across(stand.x_range(), stand.top() + 1.0, 2.0, rim);
    edge.paint(painter);
}

/// Everything between the round top of the glass and a line that is a little higher in the middle than at the sides.
fn cap(painter: &Painter, foot: Pos2, shoulder: f32, dome: f32, half: f32, color: Color32) {
    const STEPS: u32 = 28;
    let mut mesh = Mesh::default();
    for i in 0..=STEPS {
        let across = 2.0 * i as f32 / STEPS as f32 - 1.0;
        let top = shoulder + (dome - 2.8) * (1.0 - across * across).max(0.0).sqrt();
        let edge = shoulder - dome * 0.12 + dome * 0.3 * (1.0 - across * across);
        let x = foot.x + half * across;
        mesh.colored_vertex(pos2(x, foot.y - top.max(edge)), color.gamma_multiply(0.42));
        mesh.colored_vertex(pos2(x, foot.y - edge), color.gamma_multiply(0.20));
        if i > 0 {
            let n = 2 * i;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n, n + 1);
        }
    }
    painter.add(mesh);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_glow_with_gain_and_go_dark_when_off() {
        assert_eq!(heat(0.9, false), 0.0);
        assert!(heat(0.0, true) > 0.1);
        assert!(heat(0.3, true) < heat(0.6, true));
        assert_eq!(heat(1.0, true), 1.0);
    }

    #[test]
    fn the_glass_is_one_smooth_shape() {
        let way = glass(112.0);
        for pair in way.windows(2) {
            assert!(pair[1].0 > pair[0].0, "it only goes up: {pair:?}");
        }
        assert!(way.last().unwrap().0 <= 112.0);
    }

    #[test]
    fn both_stand_in_their_part_of_the_board() {
        for (wide, high) in [(122.0, 140.0), (97.0, 100.0), (97.0, 84.0)] {
            let window = Rect::from_min_size(pos2(500.0, 300.0), vec2(wide, high));
            let (feet, tall) = places(window);
            assert!(tall >= 80.0 && tall <= high, "{wide}: {tall}");
            let half = tall * WIDE / 2.0;
            assert!((feet[0].x - half - window.left()).abs() < 0.1);
            assert!(feet[1].x + half <= window.right() - 9.9, "{wide}");
            assert!(feet[1].x - feet[0].x > 2.0 * half + 6.0, "{wide}");
        }
    }
}
