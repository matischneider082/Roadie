//! How the editor looks: keyboard, grid, notes with their bends, and the loudness lane.

use super::{key_name, page, roll::Roll, Editor, Hold, Layout, Page, NAME};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::{
        arrange::{
            heard::{self, Heard},
            paint::{self, Pixels},
            rolling, scene, status,
            time::{self, Line},
            words,
        },
        state::UiState,
        widgets::{
            line, line_width,
            paint::{across, curve, divider, fade_sides, handle, Lines},
        },
    },
};
use eframe::egui::{
    epaint::Mesh, pos2, vec2, Align2, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Ui,
};
use rh_model::{NoteId, RegionId, Tick, TransportState, PPQ};
use std::collections::HashSet;

/// The thickest a note is drawn, however high its row is.
const NOTE: f32 = 26.0;
/// The height that the name of a key needs for itself.
const KEY_NAME: f32 = 16.0;
/// Without room for all white keys these are named, C, E and A, which are never closer than that.
const LANDMARKS: [u8; 3] = [0, 4, 9];

impl Editor {
    pub(super) fn paint(
        &self,
        ui: &Ui,
        studio: &Studio,
        state: &UiState,
        id: RegionId,
        at: &Layout,
        roll: &Roll,
    ) {
        let Some(page) = page(studio, id) else { return };
        let region = page.region;
        let selected: HashSet<NoteId> = state.selected_notes.iter().copied().collect();
        let axis = &roll.axis;
        let lines = grid_lines(roll, at, &page, self.grid);

        let painter = ui.painter_at(at.grid);
        let edge = |t: Tick| at.grid.left() + axis.x(t as f64);
        let (start, end) = (edge(region.start), edge(region.start + region.len));
        let status = studio.status();
        let now = rolling(studio).then_some(status.tick as Tick);
        self.rows(&painter, at, roll, &page, start, end);
        paint::grid(&painter, at.grid, axis, &lines, 14.0);
        seams(&painter, at, roll, &page);
        self.notes(&painter, at, roll, &page, &selected, now);
        if let Hold::Box { from, to, .. } = &self.hold {
            paint::frame(&painter, Rect::from_two_pos(*from, *to));
        }
        if region.notes.is_empty() {
            let see = Rect::from_min_max(
                pos2(start.max(at.grid.left()), at.grid.top()),
                pos2(end.min(at.grid.right()), at.grid.bottom()),
            );
            let galley = painter.layout(
                "Tap here to add a note.".into(),
                theme::medium(size::TITLE),
                theme::QUIET,
                see.width().max(200.0),
            );
            painter.galley(see.center() - galley.size() / 2.0, galley, theme::QUIET);
        }

        if let Some(lane) = at.loudness {
            self.loudness(ui, lane, at, roll, &page, &selected);
        }
        self.keyboard(ui, studio, at, roll, &page, &selected);
        self.title(ui, at, studio, state, &page);
        self.ruler(ui, at, roll, &page, &lines);
        if roll.axis.from > region.start as f64 {
            let hidden = ((roll.axis.from - region.start as f64) * roll.axis.scale) as f32;
            let part = at.ruler.with_min_y(at.ruler.top() + 3.0);
            let part = part.union(at.loudness.unwrap_or(at.grid));
            fade_sides(&ui.painter_at(part), part, [hidden, 0.0]);
        }
        self.playhead(ui, studio, at, roll);
        self.tags(ui, studio, at, roll, &page);
    }

    /// The name of the region, whose it is and where, under the line that can be pulled. Once there are notes
    /// selected, which.
    fn title(&self, ui: &Ui, at: &Layout, studio: &Studio, state: &UiState, page: &Page) {
        let painter = ui.painter();
        let line_y = at.title.top();
        divider(painter, at.title.left()..=at.ruler.right(), line_y + 0.5);
        let middle = pos2(at.foot.center().x, line_y + 0.5);
        handle(painter, middle, vec2(48.0, 4.0), theme::ENGRAVED);
        let region = page.region;
        let bars = words::bars(region.start, region.len, page.sig);
        let project = &studio.view().project;
        let track = scene::find(project, region.id).map(|(i, _)| &project.tracks[i].name);
        let room = at.title.right() - at.text.min - 20.0;
        let (font, small) = (theme::medium(size::TITLE), theme::text(size::SMALL));
        let whole = track.map(|name| format!("{name}, {}", bars.to_lowercase()));
        let whole = whole.filter(|w| line_width(painter, w, &small) <= room);
        let about = self.words(page, state);
        let says = about.as_deref().unwrap_or("No note selected");
        status(ui, at.title, "chosen notes", says);
        let ink = match about {
            Some(_) => theme::IVORY,
            None => theme::QUIET,
        };
        let below = about.or(whole).unwrap_or(bars);
        let from = Align2::LEFT_CENTER;
        let place = |y: f32| pos2(at.text.min, line_y + y);
        line(
            painter,
            place(20.0),
            from,
            &region.name,
            &font,
            theme::IVORY,
            room,
        );
        line(painter, place(42.0), from, &below, &small, ink, room);
    }

    /// A line under every C, a thinner one between E and F, as on a keyboard; on drums one for each of them.
    fn rows(&self, painter: &Painter, at: &Layout, roll: &Roll, page: &Page, start: f32, end: f32) {
        let mut lines = Lines::new(painter);
        let left = start.max(at.grid.left());
        let right = end.min(at.grid.right()).max(left);
        for (row, key) in roll.visible(at.grid.height()) {
            let share = match (page.drums, key % 12) {
                (true, _) => 0.45,
                (_, 0) => 1.0,
                (_, 5) => 0.5,
                _ => continue,
            };
            let y = at.grid.top() + roll.y(row) + roll.row;
            lines.across(left..=right, y, 1.0, theme::HAIR.gamma_multiply(share));
        }
        lines.paint(painter);
    }

    fn notes(
        &self,
        painter: &Painter,
        at: &Layout,
        roll: &Roll,
        page: &Page,
        selected: &HashSet<NoteId>,
        now: Option<Tick>,
    ) {
        let (from, to) = roll.span(at.grid);
        // Bends can reach into view from above or below.
        let (low, high) = (roll.row_at(at.grid.height()) - 13, roll.row_at(0.0) + 13);
        let (mut early, mut late) = (vec![], vec![]);
        heard::between(page.region, from, to, |h| {
            if !(low..=high).contains(&roll.rows.row(h.key)) {
                return;
            }
            if h.repeat == 0 && selected.contains(&h.note.id) {
                late.push(h);
            } else {
                early.push(h);
            }
        });
        if early.len() + late.len() > MANY {
            return crowd(painter, at.grid, roll, page, &early, &late);
        }
        let sounds = |h: &Heard| now.is_some_and(|now| (h.start..h.end).contains(&now));
        for h in &early {
            note(painter, at.grid, roll, page, h, false, sounds(h));
        }
        // Selected notes lie on top, with their handles.
        for h in &late {
            note(painter, at.grid, roll, page, h, true, true);
        }
        if let [h] = late[..] {
            if !matches!(self.hold, Hold::Move(_)) {
                let rect = drawn(roll.note(at.grid, &h));
                let tall = (rect.height() - 2.0).clamp(10.0, 22.0);
                let at = pos2(rect.right() + 3.0, rect.center().y);
                handle(painter, at, vec2(5.0, tall), theme::IVORY);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn loudness(
        &self,
        ui: &Ui,
        lane: Rect,
        at: &Layout,
        roll: &Roll,
        page: &Page,
        selected: &HashSet<NoteId>,
    ) {
        let font = theme::text(size::SMALL);
        let place = pos2(at.text.min, lane.bottom() - 30.0);
        let ink = theme::QUIET;
        let from = Align2::LEFT_CENTER;
        line(ui.painter(), place, from, "Loudness", &font, ink, 120.0);

        let painter = ui.painter_at(lane);
        let px = Pixels::of(&painter);
        let floor = lane.bottom() - 6.0;
        let tall = lane.height() - 20.0;
        let mut mesh = Mesh::default();
        let mut heads = vec![];
        self.stems(page.region, roll, at.grid, |x, h| {
            let y = floor - tall * h.note.vel as f32 / 127.0;
            let on = h.repeat == 0 && selected.contains(&h.note.id);
            let fade = if h.repeat > 0 {
                0.4
            } else if on || selected.is_empty() {
                1.0
            } else {
                0.55
            };
            let color = theme::string_color(h.note.string);
            let ink = if on {
                color
            } else {
                theme::recorded(color).gamma_multiply(fade)
            };
            let x = px.at(x);
            let stem = Rect::from_min_max(pos2(x, px.at(y)), pos2(px.at(x + STEM), floor));
            mesh.add_colored_rect(stem, ink);
            if on {
                heads.push(pos2(x + STEM / 2.0, y));
            }
        });
        painter.add(Shape::mesh(mesh));
        // What a finger can take: a handle on those that are selected.
        for at in heads.into_iter().take(MANY) {
            handle(&painter, at, vec2(9.0, 3.5), theme::IVORY);
        }
        let ink = theme::HAIR;
        across(&painter, lane.x_range(), floor + 0.5, 1.0, ink);
    }

    /// Where the stems of the loudness lane stand. Those of a chord stand beside each other.
    pub(super) fn stems<'a>(
        &self,
        region: &'a rh_model::Region,
        roll: &Roll,
        area: Rect,
        mut each: impl FnMut(f32, Heard<'a>),
    ) {
        let (from, to) = roll.span(area);
        let mut last = f32::NEG_INFINITY;
        // No further than this from where a note begins, however many there are.
        const FAR: f32 = 24.0;
        heard::between(region, from, to, |h| {
            let x = area.left() + roll.axis.x(h.start as f64);
            let beside = last + STEM + 1.0;
            let x = if beside - x <= FAR { x.max(beside) } else { x };
            last = x;
            each(x, h);
        });
    }

    /// The names of the white keys, and bars for the black ones. What sounds is ivory, and so are the names of what is
    /// selected and of the row that the pointer is on.
    fn keyboard(
        &self,
        ui: &Ui,
        studio: &Studio,
        at: &Layout,
        roll: &Roll,
        page: &Page,
        selected: &HashSet<NoteId>,
    ) {
        let painter = ui.painter_at(at.keys);
        let chosen = page.region.notes.iter();
        let chosen = chosen.filter(|n| selected.contains(&n.id));
        let mut meant: Vec<i32> = chosen.map(|n| roll.rows.row(page.sounds(n.key))).collect();
        meant.extend(self.pointed_row(ui, at, roll));
        let live = studio.status().keys;
        let sounding = |key: u8| {
            self.pressed.iter().any(|(_, k)| *k == Some(key))
                || self.ringing.iter().any(|(_, k, _)| *k == key)
                || (live[(key as usize / 32).min(3)] >> (key % 32)) & 1 == 1
        };
        let font = theme::label(size::SMALL);
        let names = names_beside(roll, at.keys.height(), &meant);
        for (number, key) in roll.visible(at.keys.height()) {
            let row = row_rect(at.keys, roll, number);
            let on = sounding(key);
            let ink = match on || meant.contains(&number) {
                true => theme::IVORY,
                false => theme::QUIET,
            };
            let end = row.right() - 6.0;
            if page.drums {
                if roll.row >= 13.0 {
                    let text = key_name(key, true);
                    let place = pos2(end - 4.0, row.center().y);
                    line(
                        &painter,
                        place,
                        Align2::RIGHT_CENTER,
                        &text,
                        &font,
                        ink,
                        NAME,
                    );
                }
                continue;
            }
            if words::is_black(key) || on {
                let bar = Rect::from_min_max(
                    pos2(end - 20.0, row.top() + 1.0),
                    pos2(end, row.bottom() - 1.0),
                );
                let fill = if on { theme::IVORY } else { theme::HAIR };
                painter.rect_filled(bar, 1, fill);
            }
            if names.contains(&number) {
                let place = pos2(end - 28.0, row.center().y);
                let (text, right) = (words::key(key), Align2::RIGHT_CENTER);
                line(&painter, place, right, &text, &font, ink, 46.0);
            }
        }
    }

    /// The row under the pointer, if it is over the keys or the notes.
    fn pointed_row(&self, ui: &Ui, at: &Layout, roll: &Roll) -> Option<i32> {
        let pos = ui.input(|i| i.pointer.hover_pos().filter(|_| !i.any_touches()))?;
        let mine = ui.ctx().layer_id_at(pos).is_none_or(|l| l == ui.layer_id());
        let over = at.keys.contains(pos) || at.grid.contains(pos);
        (mine && over).then(|| roll.row_at(pos.y - at.grid.top()))
    }

    fn ruler(&self, ui: &Ui, at: &Layout, roll: &Roll, page: &Page, lines: &[(Tick, Line)]) {
        // Only the line above it belongs to both columns.
        let below = at.ruler.with_min_y(at.ruler.top() + 3.0);
        let region = page.region;
        let matters = region.start..region.start + region.len;
        let (painter, axis) = (ui.painter_at(below), &roll.axis);
        paint::ruler(&painter, at.ruler, axis, lines, page.sig, matters);
    }

    fn playhead(&self, ui: &Ui, studio: &Studio, at: &Layout, roll: &Roll) {
        let status = studio.status();
        let x = at.grid.left() + roll.axis.x(status.tick);
        if !(at.grid.left() - 1.0..at.grid.right() + 8.0).contains(&x) {
            return;
        }
        let recording = status.state == TransportState::Recording;
        let color = if recording {
            theme::RECORD
        } else {
            theme::IVORY
        };
        let area = at
            .ruler
            .union(at.loudness.unwrap_or(at.grid))
            .union(at.grid);
        let painter = ui.painter_at(area);
        let top = at.ruler.bottom() - paint::FLAG + 3.0;
        let end = at.loudness.map_or(area.bottom(), |l| l.bottom() - 6.0);
        paint::playhead(&painter, x, top, end, color);
    }

    /// What a finger would otherwise hide.
    fn tags(&self, ui: &Ui, studio: &Studio, at: &Layout, roll: &Roll, page: &Page) {
        let painter = ui.painter_at(at.ruler.union(at.grid));
        let area = at.ruler.union(at.grid);
        match &self.hold {
            Hold::Move(edit) => {
                let Some(key) = roll.rows.key(edit.heard) else {
                    return;
                };
                let name = key_name(key, page.drums);
                let y = at.grid.top() + roll.y(edit.heard) - 24.0;
                let Some(pos) = ui.input(|i| i.pointer.latest_pos()) else {
                    return;
                };
                paint::tag(&painter, pos2(pos.x, y), &name, area);
            }
            Hold::Louder { was, .. } => {
                let Some(first) = was.first() else { return };
                let now = page.region.notes.iter().find(|n| n.id == first.id);
                let (Some(now), Some(lane)) = (now, at.loudness) else {
                    return;
                };
                let x = roll.axis.x((page.region.start + now.start) as f64);
                let whole = ui.painter_at(area.union(lane));
                let place = pos2(at.grid.left() + x, lane.top() - 20.0);
                paint::tag(&whole, place, &words::loudness(now.vel), area);
            }
            Hold::Stretch(edit) => {
                let Some(first) = edit.was.first() else {
                    return;
                };
                let now = page.region.notes.iter().find(|n| n.id == first.id);
                let Some(now) = now else { return };
                let Some(pos) = ui.input(|i| i.pointer.latest_pos()) else {
                    return;
                };
                let y = at.grid.top() + roll.y(edit.row) - 24.0;
                let words = words::beats(now.len, page.sig);
                paint::tag(&painter, pos2(pos.x, y), &words, area);
            }
            _ => {}
        }
        let _ = studio;
    }
}

/// The rows whose names are written beside them. Two never touch, and those in `first` go before the others.
fn names_beside(roll: &Roll, height: f32, first: &[i32]) -> Vec<i32> {
    let apart = (KEY_NAME / roll.row).ceil() as i32;
    let all_white = roll.row >= 20.0;
    let meant = roll.visible(height).filter(|(row, _)| first.contains(row));
    let others = roll.visible(height).filter(|(_, key)| match all_white {
        true => !words::is_black(*key),
        false => LANDMARKS.contains(&(key % 12)),
    });
    let mut shown: Vec<i32> = vec![];
    for (row, _) in meant.chain(others) {
        if shown.iter().all(|other| (other - row).abs() >= apart) {
            shown.push(row);
        }
    }
    shown
}

fn row_rect(keys: Rect, roll: &Roll, row: i32) -> Rect {
    let top = keys.top() + roll.y(row);
    Rect::from_min_max(pos2(keys.left(), top), pos2(keys.right(), top + roll.row))
}

/// The lines of the chosen grid, as far as they are not too close together.
fn grid_lines(roll: &Roll, at: &Layout, page: &Page, grid: Tick) -> Vec<(Tick, Line)> {
    let (from, to) = roll.span(at.grid);
    let mut lines = time::lines(&roll.axis, page.sig, from as f64, to as f64);
    let beat = page.sig.beat_ticks();
    if grid < beat && roll.axis.width(grid) >= 9.0 {
        lines.retain(|(_, l)| *l != Line::Part);
        let first = time::floor(from as f64, grid);
        let more = (0..).map(|i| first + i * grid).take_while(|t| *t < to);
        lines.extend(more.filter(|t| t % beat != 0).map(|t| (t, Line::Part)));
        lines.sort_by_key(|(t, _)| *t);
    } else if grid >= PPQ {
        lines.retain(|(_, l)| *l != Line::Part);
    }
    lines
}

/// Where the content starts over.
fn seams(painter: &Painter, at: &Layout, roll: &Roll, page: &Page) {
    let region = page.region;
    let (from, to) = roll.span(at.grid);
    let edge = |t: Tick| at.grid.left() + roll.axis.x(t as f64);
    let mut ends = Lines::new(painter);
    for t in [region.start, region.start + region.len] {
        ends.down(edge(t), at.grid.y_range(), 1.5, theme::ENGRAVED);
    }
    ends.paint(painter);
    let turns = region.len / region.content_len.max(1);
    if roll.axis.width(region.content_len) < 8.0 {
        return;
    }
    let first = ((from - region.start) / region.content_len).max(1);
    for n in first..=turns {
        let t = region.start + n * region.content_len;
        if t > to || t >= region.start + region.len {
            break;
        }
        let dash = Shape::dashed_line(
            &[
                pos2(edge(t), at.grid.top()),
                pos2(edge(t), at.grid.bottom()),
            ],
            Stroke::new(1.5, theme::ENGRAVED),
            6.0,
            6.0,
        );
        painter.extend(dash);
    }
}

/// More notes than this at once are drawn as plain blocks: they are too small for details, and the
/// picture has to stay smooth.
const MANY: usize = 900;

/// The width of a stem in the loudness lane.
const STEM: f32 = 3.0;

/// The part of its row that a note fills: high rows are for fingers, not for thick notes.
fn drawn(rect: Rect) -> Rect {
    let more = ((rect.height() - NOTE) / 2.0).max(0.0);
    rect.shrink2(vec2(0.0, more))
}

fn crowd(painter: &Painter, area: Rect, roll: &Roll, page: &Page, early: &[Heard], late: &[Heard]) {
    let px = Pixels::of(painter);
    let mut mesh = Mesh::default();
    mesh.reserve_triangles(2 * early.len() + 4 * late.len());
    mesh.reserve_vertices(4 * early.len() + 8 * late.len());
    let ink = |h: &Heard| paint::note_color(h.note, if h.repeat > 0 { 0.42 } else { 1.0 });
    for h in early {
        mesh.add_colored_rect(px.rect(drawn(roll.note(area, h))), ink(h));
    }
    for h in late {
        let rect = px.rect(drawn(roll.note(area, h)));
        mesh.add_colored_rect(rect.expand(1.5), theme::IVORY);
        mesh.add_colored_rect(rect, ink(h));
    }
    painter.add(Shape::mesh(mesh));
    if page.drums {
        return;
    }
    for h in early
        .iter()
        .chain(late)
        .filter(|h| !h.note.bends.is_empty())
    {
        let rect = roll.note(area, h);
        if rect.width() > 24.0 {
            bend(painter, rect, roll, h, ink(h));
        }
    }
}

fn note(
    painter: &Painter,
    area: Rect,
    roll: &Roll,
    page: &Page,
    h: &Heard,
    selected: bool,
    pure: bool,
) {
    let px = Pixels::of(painter);
    let rect = px.rect(drawn(roll.note(area, h)));
    let strength = if h.repeat > 0 { 0.42 } else { 1.0 };
    let ink = if pure {
        paint::sounding_color(h.note)
    } else {
        paint::note_color(h.note, strength)
    };
    let radius = (rect.height() / 2.0).min(rect.width() / 2.0).min(3.0);
    let bent = !h.note.bends.is_empty() && !page.drums;
    if bent {
        // The body steps back so that the bend is what one sees.
        painter.rect_filled(rect, radius, ink.gamma_multiply(0.42));
    } else {
        painter.rect_filled(rect, radius, ink);
    }
    if selected {
        let edge = Stroke::new(1.5, theme::IVORY);
        painter.rect_stroke(rect.expand(3.0), 5, edge, StrokeKind::Inside);
    }
    if bent {
        bend(painter, rect, roll, h, ink);
    } else if rect.width() > 40.0 && rect.height() >= 17.0 && h.repeat == 0 {
        let name = key_name(h.key, page.drums);
        let font = theme::label(size::SMALL);
        let at = pos2(rect.left() + 7.0, rect.center().y);
        line(
            painter,
            at,
            Align2::LEFT_CENTER,
            &name,
            &font,
            theme::LOW,
            rect.width() - 12.0,
        );
    }
}

/// The pitch as it was played, drawn where it sounds: a full tone up is two rows higher.
fn bend(painter: &Painter, rect: Rect, roll: &Roll, h: &Heard, ink: Color32) {
    let len = h.end - h.start;
    let at = |t: Tick, value: f32| -> Pos2 {
        let x = rect.left() + (rect.width() * t as f32 / len.max(1) as f32);
        pos2(x, rect.center().y - value * roll.row)
    };
    let mut points = vec![at(0, heard::value_at(&h.note.bends, 0, 0.0))];
    let mut last = points[0];
    for p in h.note.bends.iter().filter(|p| p.at > 0 && p.at < len) {
        let next = at(p.at, p.value);
        // More points than pixels only cost time.
        if (next - last).length_sq() > 1.0 {
            points.push(next);
            last = next;
        }
    }
    points.push(at(len, heard::value_at(&h.note.bends, len, 0.0)));
    let wide = (roll.row * 0.2).clamp(2.0, 4.0);
    curve(painter, points, wide, ink);
}
