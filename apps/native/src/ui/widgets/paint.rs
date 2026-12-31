//! The drawing kit: what the controls are drawn with. Nothing here can be touched.
//!
//! Gradients and halos are meshes with a colour at every corner, which the graphics chip blends without bands. Straight
//! lines lie on whole physical pixels, so that a hairline is a hairline at every scale.

use super::{focus::bring_into_sight, line};
use crate::theme::{self, size};
use eframe::egui::{
    lerp, pos2, scroll_area::ScrollAreaOutput, vec2, Align2, Color32, Id, Mesh, Painter, Pos2,
    Rangef, Rect, Response, Shape, Stroke, StrokeKind, Ui, Vec2,
};
use std::f32::consts::TAU;

// ---------------------------------------------------------------- the ground

/// The enamel of the window in this part of it. What is drawn in several pieces has no seams.
pub fn ground(painter: &Painter, part: Rect) {
    let window = painter.ctx().content_rect();
    let mut mesh = Mesh::default();
    gradient(&mut mesh, window, theme::TOP, theme::LOW);
    let part = part.intersect(painter.clip_rect());
    painter.with_clip_rect(part).add(mesh);
}

/// The colour of the window at this height, for something small that has to cover what is under it.
pub fn ground_at(painter: &Painter, y: f32) -> Color32 {
    let window = painter.ctx().content_rect();
    let share = ((y - window.top()) / window.height().max(1.0)).clamp(0.0, 1.0);
    theme::mix(theme::TOP, theme::LOW, share)
}

/// Add a rectangle with one colour above and one below.
pub fn gradient(mesh: &mut Mesh, rect: Rect, above: Color32, below: Color32) {
    let first = mesh.vertices.len() as u32;
    mesh.colored_vertex(rect.left_top(), above);
    mesh.colored_vertex(rect.right_top(), above);
    mesh.colored_vertex(rect.right_bottom(), below);
    mesh.colored_vertex(rect.left_bottom(), below);
    mesh.add_triangle(first, first + 1, first + 2);
    mesh.add_triangle(first, first + 2, first + 3);
}

/// Let what scrolls away under the upper or lower end of a part of the window fade into the ground. `more` says how
/// much of it is hidden above and below.
pub fn fade_ends(painter: &Painter, part: Rect, more: [f32; 2]) {
    fade_into(painter, part, more, |y| ground_at(painter, y));
}

/// [`fade_ends`] for what has just been scrolled.
pub fn fade_scrolled<R>(painter: &Painter, out: &ScrollAreaOutput<R>) {
    let above = out.state.clamped_offset().y;
    let below = out.content_size.y - above - out.inner_rect.height();
    fade_ends(painter, out.inner_rect, [above, below]);
}

/// The same on something else than the ground, whose colour at a height is `body`.
pub fn fade_into(painter: &Painter, part: Rect, more: [f32; 2], body: impl Fn(f32) -> Color32) {
    const HIGH: f32 = 14.0;
    let mut mesh = Mesh::default();
    let shown = |hidden: f32| (hidden / HIGH).clamp(0.0, 1.0);
    let color = |y: f32, share: f32| body(y).gamma_multiply(share);
    let (top, bottom) = (part.top(), part.bottom());
    if more[0] > 0.5 {
        let edge = part.with_max_y(top + HIGH);
        let (from, to) = (color(top, shown(more[0])), Color32::TRANSPARENT);
        gradient(&mut mesh, edge, from, to);
    }
    if more[1] > 0.5 {
        let edge = part.with_min_y(bottom - HIGH);
        let (from, to) = (Color32::TRANSPARENT, color(bottom, shown(more[1])));
        gradient(&mut mesh, edge, from, to);
    }
    if !mesh.is_empty() {
        painter.add(mesh);
    }
}

/// The same at the left and right ends of a part that scrolls sideways.
pub fn fade_sides(painter: &Painter, part: Rect, more: [f32; 2]) {
    const LONG: f32 = 22.0;
    let (above, below) = (
        ground_at(painter, part.top()),
        ground_at(painter, part.bottom()),
    );
    let mut mesh = Mesh::default();
    let ends = [(part.left(), LONG, more[0]), (part.right(), -LONG, more[1])];
    for (edge, way, hidden) in ends {
        let share = (hidden / LONG).clamp(0.0, 1.0);
        if share == 0.0 {
            continue;
        }
        let first = mesh.vertices.len() as u32;
        let clear = Color32::TRANSPARENT;
        mesh.colored_vertex(pos2(edge, part.top()), above.gamma_multiply(share));
        mesh.colored_vertex(pos2(edge + way, part.top()), clear);
        mesh.colored_vertex(pos2(edge + way, part.bottom()), clear);
        mesh.colored_vertex(pos2(edge, part.bottom()), below.gamma_multiply(share));
        mesh.add_triangle(first, first + 1, first + 2);
        mesh.add_triangle(first, first + 2, first + 3);
    }
    if !mesh.is_empty() {
        painter.add(mesh);
    }
}

// ---------------------------------------------------------------- lines

/// A width in whole physical pixels, at least one.
pub fn thickness(painter: &Painter, width: f32) -> f32 {
    let scale = painter.pixels_per_point();
    (width * scale).round().max(1.0) / scale
}

/// The stroke for a line that is this thin.
pub fn stroke(painter: &Painter, width: f32, color: Color32) -> Stroke {
    Stroke::new(thickness(painter, width), color)
}

/// Straight lines that are drawn together, each on whole physical pixels.
pub struct Lines {
    mesh: Mesh,
    scale: f32,
}

impl Lines {
    pub fn new(painter: &Painter) -> Self {
        Self {
            mesh: Mesh::default(),
            scale: painter.pixels_per_point(),
        }
    }
    fn snap(&self, middle: f32, width: f32) -> (f32, f32) {
        let wide = (width * self.scale).round().max(1.0);
        let from = (middle * self.scale - wide / 2.0).round();
        (from / self.scale, (from + wide) / self.scale)
    }
    pub fn across(&mut self, x: impl Into<Rangef>, y: f32, width: f32, color: Color32) {
        let (x, (top, bottom)) = (x.into(), self.snap(y, width));
        let rect = Rect::from_min_max(pos2(x.min, top), pos2(x.max, bottom));
        self.mesh.add_colored_rect(rect, color);
    }
    pub fn down(&mut self, x: f32, y: impl Into<Rangef>, width: f32, color: Color32) {
        let (y, (left, right)) = (y.into(), self.snap(x, width));
        let rect = Rect::from_min_max(pos2(left, y.min), pos2(right, y.max));
        self.mesh.add_colored_rect(rect, color);
    }
    pub fn paint(self, painter: &Painter) {
        if !self.mesh.is_empty() {
            painter.add(self.mesh);
        }
    }
}

/// A single horizontal line.
pub fn across(painter: &Painter, x: impl Into<Rangef>, y: f32, width: f32, color: Color32) {
    let mut lines = Lines::new(painter);
    lines.across(x, y, width, color);
    lines.paint(painter);
}

/// A single vertical line.
pub fn down(painter: &Painter, x: f32, y: impl Into<Rangef>, width: f32, color: Color32) {
    let mut lines = Lines::new(painter);
    lines.down(x, y, width, color);
    lines.paint(painter);
}

/// The hairline between two parts of a window or a panel.
pub fn divider(painter: &Painter, x: impl Into<Rangef>, y: f32) {
    across(painter, x, y, 1.0, theme::HAIR);
}

/// A curve with round ends.
pub fn curve(painter: &Painter, points: Vec<Pos2>, width: f32, color: Color32) {
    for end in [points.first(), points.last()].into_iter().flatten() {
        painter.circle_filled(*end, width / 2.0, color);
    }
    painter.add(Shape::line(points, Stroke::new(width, color)));
}

/// The points of a part of a circle. Angles in radians, clockwise from three o'clock.
pub fn arc(center: Pos2, radius: f32, from: f32, to: f32) -> Vec<Pos2> {
    // Close enough together that no corner can be seen at 250 %.
    let steps = ((to - from).abs() * radius.sqrt() * 2.4).ceil().max(2.0) as usize;
    let point = |i: usize| center + radius * Vec2::angled(lerp(from..=to, i as f32 / steps as f32));
    (0..=steps).map(point).collect()
}

// ---------------------------------------------------------------- lamps

/// Light around a point: strong in the middle, a rest of it from half way on, nothing at the edge.
pub fn halo(painter: &Painter, center: Pos2, radius: f32, strength: f32) {
    const AROUND: u32 = 40;
    /// Share of the radius, and how much of the colour is there.
    const RINGS: [(f32, f32); 2] = [(0.45, 0.16), (1.0, 0.0)];
    if strength <= 0.0 {
        return;
    }
    let light = |share: f32| theme::HALO.gamma_multiply(share * strength);
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, light(0.5));
    for (n, (far, share)) in RINGS.into_iter().enumerate() {
        for i in 0..AROUND {
            let way = Vec2::angled(TAU * i as f32 / AROUND as f32);
            mesh.colored_vertex(center + radius * far * way, light(share));
        }
        let here = 1 + n as u32 * AROUND;
        for i in 0..AROUND {
            let (a, b) = (here + i, here + (i + 1) % AROUND);
            if n == 0 {
                mesh.add_triangle(0, a, b);
            } else {
                mesh.add_triangle(a - AROUND, a, b);
                mesh.add_triangle(a - AROUND, b, b - AROUND);
            }
        }
    }
    painter.add(mesh);
}

/// The one lamp. It means "on". `scale` is 1 in front of words.
pub fn lamp(painter: &Painter, center: Pos2, on: bool, scale: f32) {
    if on {
        halo(painter, center, 11.0 * scale, 1.0);
        painter.circle_filled(center, 3.75 * scale, theme::LAMP);
    } else {
        let ring = stroke(painter, 1.5, theme::ENGRAVED);
        painter.circle_stroke(center, 3.5 * scale, ring);
    }
}

/// The first letter of a name in a thin ring of the person's colour.
pub fn initial(painter: &Painter, center: Pos2, radius: f32, name: &str, color: Color32) {
    painter.circle_stroke(center, radius, stroke(painter, 1.5, color));
    let letter: String = name
        .chars()
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .collect();
    let font = theme::label((radius * 1.15).max(size::SMALL));
    let room = radius * 2.0;
    line(
        painter,
        center,
        Align2::CENTER_CENTER,
        &letter,
        &font,
        theme::IVORY,
        room,
    );
}

// ---------------------------------------------------------------- under a finger

/// How strongly something shows that it was touched: 1 while a finger is on it, then less and less for 120 ms.
pub fn answer(ui: &Ui, id: Id, down: bool) -> f32 {
    const FADE: f64 = 0.12;
    let id = id.with("touched");
    let now = ui.input(|i| i.time);
    if down {
        ui.ctx().data_mut(|d| d.insert_temp(id, now));
        return 1.0;
    }
    let Some(last) = ui.ctx().data(|d| d.get_temp::<f64>(id)) else {
        return 0.0;
    };
    let left = 1.0 - (now - last) / FADE;
    if left <= 0.0 || !theme::motion() {
        ui.ctx().data_mut(|d| d.remove::<f64>(id));
        return 0.0;
    }
    theme::keep_moving(ui.ctx());
    left as f32
}

/// The surface that shows under a finger, and more weakly under a mouse. Paint it before what is on it.
pub fn touched(ui: &Ui, rect: Rect, response: &Response) {
    let down = response.is_pointer_button_down_on() && response.sense.senses_click();
    let mut share = answer(ui, response.id, down);
    if response.hovered() && response.sense.senses_click() && !ui.input(|i| i.any_touches()) {
        share = share.max(0.4);
    }
    surface(ui, rect, share);
}

/// The surface itself, for controls that follow their own finger.
pub fn surface(ui: &Ui, rect: Rect, share: f32) {
    if share > 0.0 {
        // On a menu the usual colour would not show.
        let over = ui
            .data(|d| d.get_temp::<bool>(on_menu(ui)))
            .unwrap_or(false);
        let color = if over {
            theme::TOUCH_TWICE
        } else {
            theme::TOUCH
        };
        ui.painter()
            .rect_filled(rect, size::RADIUS, color.gamma_multiply(share));
    }
}

/// Remember for this layer that its ground is [`theme::TOUCH`] already.
pub(super) fn is_menu(ui: &Ui) {
    let id = on_menu(ui);
    ui.data_mut(|d| d.insert_temp(id, true));
}

fn on_menu(ui: &Ui) -> Id {
    Id::unique(("on a menu", ui.layer_id()))
}

/// The outline of whatever has the keyboard focus. It scrolls into sight when it gets it.
pub fn focus_ring(ui: &Ui, rect: Rect) {
    focus_ring_with(ui, rect, size::RADIUS as f32);
}

pub fn focus_ring_with(ui: &Ui, rect: Rect, radius: f32) {
    bring_into_sight(ui, rect);
    let ring = stroke(ui.painter(), 2.0, theme::IVORY);
    ui.painter()
        .rect_stroke(rect, radius, ring, StrokeKind::Inside);
}

/// The ground of a panel that stands beside a view, behind one hairline.
pub fn side_panel(painter: &Painter, panel: Rect) {
    ground(painter, panel);
    let edge = panel.left() + 0.5;
    down(
        painter,
        edge,
        panel.top() + 8.0..=panel.bottom(),
        1.0,
        theme::HAIR,
    );
}

/// Between the edges of such a panel and what is in it: the right margin of the window, so that everything ends on
/// one line with what is above the panel.
pub fn side_margin(ui: &Ui) -> f32 {
    theme::measures(ui.ctx()).right
}

/// Where the cross stands that closes a panel with this head, so that its strokes end at the margin.
pub fn side_cross(ui: &Ui, head: Rect) -> Rect {
    let at = pos2(head.right() - side_margin(ui) - 8.0, head.center().y);
    Rect::from_center_size(at, vec2(size::TOUCH, size::TOUCH))
}

/// The body of whatever opens on top: a menu, a small panel, a message over something else.
pub fn floating(painter: &Painter, rect: Rect) {
    painter.add(theme::SHADOW.as_shape(rect, size::RADIUS));
    painter.rect_filled(rect, size::RADIUS, theme::TOUCH);
}

/// A handle: a bar with round ends.
pub fn handle(painter: &Painter, center: Pos2, size: Vec2, color: Color32) {
    let rect = Rect::from_center_size(center, size);
    let round = size.min_elem() / 2.0;
    theme::moving_rect(painter, rect, round, color);
}

/// A thin line that moves while something is on its way and nobody knows how long it takes.
pub fn progress(ui: &Ui, x: Rangef, y: f32) {
    let painter = ui.painter();
    across(painter, x, y, 1.5, theme::ENGRAVED);
    let part = x.span() * 0.3;
    let place = if theme::motion() {
        theme::keep_moving(ui.ctx());
        let time = ui.input(|i| i.time);
        0.5 - 0.5 * (time * std::f64::consts::TAU / 2.4).cos() as f32
    } else {
        0.5
    };
    let left = x.min + (x.span() - part) * place;
    let bar = Rect::from_min_size(pos2(left, y - 1.25), vec2(part, 2.5));
    theme::moving_rect(painter, bar, 1.25, theme::IVORY);
}
