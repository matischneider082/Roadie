//! Track headers: tap to play a track with the guitar, drag the left side to reorder, swipe to
//! scroll. Mute, solo and the menu are ordinary buttons on top.

use super::{
    act,
    gesture::{Gesture, Glide},
    paint,
    scene::Scene,
    sheets::Open,
    Arrange,
};
use crate::{
    studio::jam::Player,
    studio::Studio,
    theme::{self, size},
    ui::{
        jam::Dot,
        mix::level,
        state::UiState,
        widgets::{
            icon_button, line,
            paint::{answer, fade_ends, ground, handle, lamp, surface, Lines},
            square, Button, Icon,
        },
    },
};
use eframe::egui::{pos2, vec2, Align2, Painter, Pos2, Rangef, Rect, Ui, UiBuilder, Vec2};
use rh_model::{Action, Category, Mix, Track, TrackId};
use std::borrow::Cow;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Hold {
    #[default]
    None,
    Scroll,
    Volume {
        track: TrackId,
        was: f32,
        from: f32,
    },
    Reorder {
        track: TrackId,
        /// From the top of the header to the finger.
        down: f32,
        y: f32,
        to: usize,
    },
}

/// Where things are in one header: its name with the sound below, and under them what one does with the track. While
/// notes are edited there is one line with the name, mute and solo; the rest is [`Rect::NOTHING`].
pub(super) struct Parts {
    /// With the dots. The margin before the names does the same.
    handle: Rect,
    /// The middle of its height is that of the letters.
    pub(super) name: Rect,
    pub(super) more: Rect,
    pub(super) mute: Rect,
    solo: Rect,
    pub(super) volume: Rect,
}

pub(super) fn parts(scene: &Scene, head: Rect) -> Parts {
    let (left, right) = (scene.text.min, scene.text.max);
    let cell = |x: f32, y: f32| Rect::from_center_size(pos2(x, y), vec2(size::TOUCH, size::TOUCH));
    let middle = head.center().y;
    if scene.in_lines() {
        let solo = cell(right - 8.0, middle);
        let mute = cell(solo.left() - size::TOUCH / 2.0, middle);
        return Parts {
            handle: Rect::NOTHING,
            // Up to the glyph in the middle of its button.
            name: Rect::from_min_max(
                pos2(left, head.top()),
                pos2(mute.left() + 8.0, head.bottom()),
            ),
            more: Rect::NOTHING,
            mute,
            solo,
            volume: Rect::NOTHING,
        };
    }
    let tall = head.height();
    // Both lines are as far apart as the height allows, and never touch.
    let name = middle - tall * 0.21 - 5.0;
    let below = middle + (tall * 0.27).min(27.0) + 4.0;
    let below = below.min(head.bottom() - size::TOUCH / 2.0);
    let more = cell(right - 8.0, name.max(head.top() + size::TOUCH / 2.0));
    let mute = cell(left + 50.0, below);
    let solo = cell(left + 98.0, below);
    Parts {
        handle: Rect::from_min_max(
            pos2(head.left(), mute.top()),
            pos2(mute.left(), head.bottom()),
        ),
        name: Rect::from_min_max(
            pos2(left, name - 20.0),
            pos2(more.left() + 6.0, name + 20.0),
        ),
        more,
        mute,
        solo,
        volume: Rect::from_min_max(
            pos2(solo.right(), mute.top()),
            pos2(head.right(), mute.bottom()),
        ),
    }
}

/// The line on which the volume moves; it ends where the text does.
fn rail(scene: &Scene, volume: Rect) -> Rect {
    let y = volume.center().y;
    Rect::from_min_max(
        pos2(volume.left() + 10.0, y - 3.0),
        pos2(scene.text.max, y + 3.0),
    )
}

/// How fast the list moves while a track is held at one of its ends, in pixels per second. Above open notes it can be
/// hardly higher than one track, and even then it rests under a finger in the middle.
fn push(y: f32, list: Rangef) -> f32 {
    let end = (list.span() / 3.0).clamp(0.0, 30.0);
    let depth = (y - list.max + end).max(0.0) + (y - list.min - end).min(0.0);
    depth.clamp(-40.0, 40.0) * 12.0
}

/// Where a dragged track belongs: the row whose middle is nearest.
fn landing(top_of_header: f32, first_row: f32, row: f32, tracks: usize) -> usize {
    let row = ((top_of_header - first_row) / row).round();
    (row.max(0.0) as usize).min(tracks.saturating_sub(1))
}

/// Where row `i` is drawn while the track from row `home` is held over row `to`.
fn shifted(i: usize, home: usize, to: usize) -> usize {
    if i > home && i <= to {
        i - 1
    } else if i < home && i >= to {
        i + 1
    } else {
        i
    }
}

impl Arrange {
    /// The row in which a track is drawn; tracks make room for one that is being moved.
    pub(super) fn row_of(&self, tracks: &[Track], i: usize) -> usize {
        let Hold::Reorder { track, to, .. } = self.head_hold else {
            return i;
        };
        match tracks.iter().position(|t| t.id == track) {
            Some(home) if home == i => to,
            Some(home) => shifted(i, home, to),
            None => i,
        }
    }

    pub(super) fn touch_heads(&mut self, ui: &Ui, studio: &mut Studio, scene: &Scene) {
        for gesture in self.heads.track(ui, scene.heads) {
            match gesture {
                Gesture::Down { .. } => self.glide.stop(),
                Gesture::Tap { pos, .. } => self.tap_head(studio, scene, pos),
                Gesture::Drag {
                    from,
                    pos,
                    delta,
                    first,
                    ..
                } => {
                    if first {
                        self.head_hold = self.take_head(studio, scene, from, pos);
                    }
                    self.drag_head(studio, scene, pos, delta);
                }
                Gesture::Drop { velocity } => match std::mem::take(&mut self.head_hold) {
                    Hold::Scroll => {
                        self.glide = Glide::start(vec2(0.0, velocity.y));
                    }
                    Hold::Volume { .. } => studio.dispatch(Action::EndGesture),
                    Hold::Reorder { track, to, .. } => {
                        let tracks = &studio.view().project.tracks;
                        if tracks.iter().position(|t| t.id == track) != Some(to) {
                            let to_index = to as u32;
                            act(studio, Action::MoveTrack { track, to_index });
                        }
                    }
                    Hold::None => {}
                },
                Gesture::Cancel => self.release_head(studio),
                Gesture::Pinch { pan, .. } => self.scroll -= pan.y,
            }
        }
        if !self.heads.is_down() {
            self.release_head(studio);
        }
        if matches!(self.head_hold, Hold::Reorder { .. }) {
            self.push_heads(ui, studio, scene);
        }
    }

    fn release_head(&mut self, studio: &mut Studio) {
        if let Hold::Volume { .. } = std::mem::take(&mut self.head_hold) {
            studio.dispatch(Action::EndGesture);
        }
    }

    fn head_at<'a>(
        &self,
        studio: &'a Studio,
        scene: &Scene,
        pos: Pos2,
    ) -> Option<(usize, &'a Track)> {
        let row = usize::try_from(scene.row_at(pos.y, self.scroll)).ok()?;
        Some((row, studio.view().project.tracks.get(row)?))
    }

    fn tap_head(&mut self, studio: &mut Studio, scene: &Scene, pos: Pos2) {
        let Some((row, track)) = self.head_at(studio, scene, pos) else {
            return;
        };
        let at = parts(scene, scene.head(row, self.scroll));
        // Those have their own buttons.
        if [at.more, at.mute, at.solo].iter().any(|r| r.contains(pos)) {
            return;
        }
        let track = track.id;
        studio.dispatch(Action::ArmTrack { track });
    }

    fn take_head(&self, studio: &Studio, scene: &Scene, from: Pos2, to: Pos2) -> Hold {
        let Some((row, track)) = self.head_at(studio, scene, from) else {
            return Hold::Scroll;
        };
        let head = scene.head(row, self.scroll);
        let at = parts(scene, head);
        let way = to - from;
        if at.volume.contains(from) && way.x.abs() > way.y.abs() {
            Hold::Volume {
                track: track.id,
                was: track.mix.volume,
                from: from.x,
            }
        } else if at.handle.contains(from) || from.x < at.name.left() {
            Hold::Reorder {
                track: track.id,
                down: from.y - head.top(),
                y: from.y,
                to: row,
            }
        } else {
            Hold::Scroll
        }
    }

    fn drag_head(&mut self, studio: &mut Studio, scene: &Scene, pos: Pos2, delta: Vec2) {
        let tracks = &studio.view().project.tracks;
        match &mut self.head_hold {
            Hold::None => {}
            Hold::Scroll => self.scroll -= delta.y,
            Hold::Volume { track, was, from } => {
                let id = *track;
                let Some(track) = tracks.iter().find(|t| t.id == id) else {
                    return;
                };
                let long = scene.text.max - scene.text.min - 132.0;
                let mut volume = (*was + (pos.x - *from) / long).clamp(0.0, 1.0);
                // Unity holds on a little.
                if (volume - 0.8).abs() < 0.02 {
                    volume = 0.8;
                }
                let mix = Mix {
                    volume,
                    ..track.mix
                };
                if mix != track.mix {
                    studio.dispatch(Action::SetMix { track: id, mix });
                }
            }
            Hold::Reorder { down, y, to, .. } => {
                *y = pos.y;
                let first = scene.row_top(0, self.scroll);
                *to = landing(pos.y - *down, first, scene.row, tracks.len());
            }
        }
    }

    /// Scroll while a track is held at the edge of the list.
    fn push_heads(&mut self, ui: &Ui, studio: &mut Studio, scene: &Scene) {
        let Some(pos) = ui.input(|i| i.pointer.latest_pos()) else {
            return;
        };
        let speed = push(pos.y, scene.heads.y_range());
        if speed != 0.0 {
            let deepest = scene.deepest(studio.view().project.tracks.len());
            let dt = ui.input(|i| i.stable_dt).min(0.05);
            self.scroll = (self.scroll + speed * dt).clamp(0.0, deepest);
            self.drag_head(studio, scene, pos, Vec2::ZERO);
            theme::keep_moving(ui.ctx());
        }
    }

    // ------------------------------------------------------------ looks

    pub(super) fn paint_heads(
        &mut self,
        ui: &mut Ui,
        studio: &mut Studio,
        state: &mut UiState,
        scene: &Scene,
        editing: bool,
    ) {
        let mut wanted: Vec<Action> = vec![];
        let mut inner = ui.new_child(UiBuilder::new().max_rect(scene.heads).id_salt("heads"));
        inner.set_clip_rect(scene.heads.intersect(ui.clip_rect()));
        let view = studio.view();
        let tracks = &view.project.tracks;
        let held = match self.head_hold {
            Hold::Reorder { track, down, y, to } => tracks
                .iter()
                .position(|t| t.id == track)
                .map(|home| (home, to, y - down)),
            _ => None,
        };
        let any_solo = tracks.iter().any(|t| t.mix.solo);
        let resting = self.heads.resting();
        let mut one = |ui: &Ui, open: &mut Option<Open>, track: &Track, head: Rect, up: bool| {
            let at = parts(scene, head);
            let touched = resting.is_some_and(|p| {
                let own = [at.more, at.mute, at.solo].iter().any(|r| r.contains(p));
                scene.heads.contains(p) && head.contains(p) && !own
            });
            let look = Look {
                touched,
                armed: view.armed == Some(track.id),
                silent: track.mix.mute || (any_solo && !track.mix.solo),
                lifted: up,
                volume: matches!(self.head_hold, Hold::Volume { track: t, .. } if t == track.id),
                level: self.meters.track(track.id).level,
                guest: studio.jam().player_on(track.id),
            };
            header(ui, scene, track, head, look, open, &mut wanted);
        };
        let mut open = self.open.take();
        for (i, track) in tracks.iter().enumerate() {
            let head = scene.head(self.row_of(tracks, i), self.scroll);
            if held.is_some_and(|(home, ..)| home == i) || !head.intersects(scene.heads) {
                continue;
            }
            one(&inner, &mut open, track, head, false);
        }
        if let Some((home, _, y)) = held {
            let size = vec2(scene.heads.width(), scene.row);
            let head = Rect::from_min_size(pos2(scene.heads.left(), y), size);
            one(&inner, &mut open, &tracks[home], head, true);
        }
        self.open = open;
        // What is scrolled out leaves softly.
        let hidden = scene.deepest(tracks.len()) - self.scroll;
        fade_ends(inner.painter(), scene.heads, [self.scroll, hidden]);
        for action in wanted {
            act(studio, action);
        }
        ground(ui.painter(), scene.corner);
        self.corner(ui, studio, scene, editing);
        self.foot(ui, studio, state, scene);
    }

    /// Zoom without a gesture. "Show all" means the notes below as well.
    fn corner(&mut self, ui: &Ui, studio: &Studio, scene: &Scene, editing: bool) {
        let edge = scene.text.min;
        let cell = |left: f32, wide: f32| {
            Rect::from_center_size(
                pos2(edge + left + wide / 2.0, scene.corner.center().y),
                vec2(wide, 52.0),
            )
        };
        // Closer to the playhead if it is in sight, otherwise to the middle.
        let width = scene.lanes.width();
        let playhead = self.axis.x(studio.status().tick);
        let middle = if (0.0..width).contains(&playhead) {
            playhead
        } else {
            width / 2.0
        };
        let out = icon_button(Icon::Minus, "Zoom out");
        if out.at(ui, cell(-17.0, 48.0)).clicked() {
            self.axis.zoom(middle, 1.0 / 1.5);
        }
        if icon_button(Icon::Plus, "Zoom in")
            .at(ui, cell(31.0, 48.0))
            .clicked()
        {
            self.axis.zoom(middle, 1.5);
        }
        let all = Button::new("Show all");
        let place = cell(79.0, all.size(ui).x);
        if all.at(ui, place).clicked() {
            self.fit(&studio.view().project, scene);
            self.follow = false;
            if editing {
                self.editor.show_all();
            }
        }
    }

    /// What can be added. The words stand under their glyphs, or there would be no room for the third.
    fn foot(&mut self, ui: &Ui, studio: &Studio, state: &mut UiState, scene: &Scene) {
        if scene.foot.height() < 1.0 {
            return;
        }
        let y = scene.foot.center().y;
        let mut left = scene.text.min - 8.0;
        let mut add = |label| {
            let button = Button::new(label).icon(Icon::Plus).icon_size(20.0).over();
            let size = vec2(button.size(ui).x, 52.0);
            let place = Rect::from_min_size(pos2(left, y - 26.0), size);
            left = place.right() + 12.0;
            (button.at(ui, place).clicked(), place)
        };
        let ((track, _), (drummer, _), (section, place)) =
            (add("Track"), add("Drummer"), add("Section"));
        self.section_button = place;
        if track {
            self.open = Some(Open::AddTrack(first_category(studio)));
        }
        if drummer {
            let bars = drummer_bars(studio);
            self.open = Some(Open::AddDrummer { bars });
        }
        if section {
            self.name_section(studio, state, place);
        }
    }
}

/// As long as the cycle when it is on, otherwise two phrases.
fn drummer_bars(studio: &Studio) -> u16 {
    let project = &studio.view().project;
    let cycle = project.cycle;
    let bars = (cycle.end - cycle.start) / project.time_sig.bar_ticks();
    match bars {
        2 | 4 | 8 | 16 | 32 if cycle.on => bars as u16,
        _ => 8,
    }
}

/// The add sheet starts with something the song does not have yet.
fn first_category(studio: &Studio) -> Category {
    let tracks = &studio.view().project.tracks;
    let has = |c: Category| tracks.iter().any(|t| t.patch.category == c);
    [
        Category::Keys,
        Category::Bass,
        Category::Pads,
        Category::Guitar,
    ]
    .into_iter()
    .find(|c| !has(*c))
    .unwrap_or(Category::Keys)
}

struct Look<'a> {
    /// A finger is on it.
    touched: bool,
    armed: bool,
    silent: bool,
    lifted: bool,
    /// Its volume is being dragged.
    volume: bool,
    level: f32,
    /// Who plays on it from another computer.
    guest: Option<&'a Player>,
}

/// Whose track it is and what it plays, in one line under its name.
pub fn sound_of<'a>(track: &'a Track, guest: Option<&Player>) -> Cow<'a, str> {
    match guest {
        // Their track is called something else by now.
        Some(guest) if guest.name != track.name => {
            format!("{}, {}", guest.name, track.patch.name).into()
        }
        None if track.name == track.patch.name => category(track.patch.category).into(),
        _ => track.patch.name.as_str().into(),
    }
}

fn header(
    ui: &Ui,
    scene: &Scene,
    track: &Track,
    head: Rect,
    look: Look,
    open: &mut Option<Open>,
    wanted: &mut Vec<Action>,
) {
    let painter = ui.painter();
    let at = parts(scene, head);
    let y = at.name.center().y;
    let id = track.id;
    if look.lifted {
        painter.rect_filled(head.shrink2(vec2(6.0, 2.0)), size::RADIUS, theme::TOUCH);
    } else {
        let place = Rect::from_min_max(
            pos2(at.name.left() - 26.0, head.top() + 3.0),
            pos2(head.right() - 4.0, head.bottom() - 3.0),
        );
        let share = answer(ui, ui.unique_id().with(("head", id)), look.touched);
        surface(ui, place, share);
    }
    if look.armed {
        lamp(painter, pos2(at.name.left() - 15.0, y), true, 1.0);
    }

    let ink = if look.silent {
        theme::QUIET
    } else {
        theme::IVORY
    };
    let mut left = at.name.left();
    let one_line = scene.in_lines();
    if let Some(guest) = look.guest {
        // A guest's track begins with the ring that is theirs on every screen, beside both lines.
        let middle = if one_line { y } else { y + 10.0 };
        Dot::of(guest).ring(painter, pos2(left + 13.0, middle), 13.0, &guest.name);
        left += 38.0;
    } else if one_line {
        let icon = square(pos2(left + 11.0, y), 22.0);
        Icon::of(track.patch.category).paint(painter, icon, theme::QUIET);
        left += 34.0;
    }
    let letters = match (theme::measures(ui.ctx()).wide, one_line) {
        (true, false) => size::VIEW,
        (false, true) => size::DENSE,
        _ => size::LABEL,
    };
    let font = if look.armed {
        theme::medium(letters)
    } else {
        theme::text(letters)
    };
    let from = Align2::LEFT_CENTER;
    let room = at.name.right() - left;
    line(painter, pos2(left, y), from, &track.name, &font, ink, room);
    if !one_line {
        let sound = sound_of(track, look.guest);
        let small = theme::text(size::SMALL);
        let below = pos2(left, y + 21.5);
        line(painter, below, from, &sound, &small, theme::QUIET, room);
        dots(
            painter,
            pos2(at.name.left() + 3.0, at.mute.center().y),
            look.lifted,
        );
        let more = icon_button(Icon::More, "Track menu").tag(id);
        let more = more.icon_size(23.0).ink(theme::QUIET);
        if more.at(ui, at.more).clicked() {
            *open = Some(Open::Menu {
                track: id,
                anchor: at.more,
            });
        }
        volume(painter, scene, at.volume, track, &look);
    }

    let Mix { mute, solo, .. } = track.mix;
    let quiet = |icon, name, on: bool| {
        let button = icon_button(icon, name).lamp(on).tag(id);
        button.icon_size(24.0).ink(theme::QUIET)
    };
    if quiet(Icon::Mute, "Mute", mute).at(ui, at.mute).clicked() {
        let mix = Mix {
            mute: !mute,
            ..track.mix
        };
        wanted.push(Action::SetMix { track: id, mix });
    }
    if quiet(Icon::Solo, "Solo", solo).at(ui, at.solo).clicked() {
        let mix = Mix {
            solo: !solo,
            ..track.mix
        };
        wanted.push(Action::SetMix { track: id, mix });
    }
}

fn volume(painter: &Painter, scene: &Scene, area: Rect, track: &Track, look: &Look) {
    let rail = rail(scene, area);
    let position = track.mix.volume;
    let x = rail.left() + rail.width() * position;
    let y = rail.center().y;
    let mut lines = Lines::new(painter);
    lines.across(rail.x_range(), y, 1.5, theme::ENGRAVED);
    let ink = if look.silent {
        theme::ENGRAVED
    } else {
        theme::QUIET
    };
    lines.across(rail.left()..=x, y, 2.5, ink);
    // How loud it is right now runs along the same line.
    let level = rail.width() * level::share(look.level);
    if level > 1.0 && !look.silent {
        let end = rail.left() + level.min(rail.width());
        lines.across(rail.left()..=end, y, 2.5, theme::IVORY);
    }
    lines.paint(painter);
    handle(painter, pos2(x, y), vec2(5.0, 18.0), theme::IVORY);
    if look.volume {
        let at = pos2(x, area.top() - 14.0);
        let words = level::fader_words(position);
        paint::tag(painter, at, &words, painter.clip_rect());
    }
}

/// Six dots that say: take me here.
fn dots(painter: &Painter, at: Pos2, held: bool) {
    let ink = if held { theme::IVORY } else { theme::ENGRAVED };
    for row in -1..=1 {
        for x in [-2.75, 2.75] {
            let dot = at + vec2(x, row as f32 * 5.0);
            painter.circle_filled(dot, 1.4, ink);
        }
    }
}

pub fn category(category: Category) -> &'static str {
    match category {
        Category::Keys => "Keys",
        Category::Organ => "Organ",
        Category::Guitar => "Guitar",
        Category::Bass => "Bass",
        Category::Pads => "Pads",
        Category::Leads => "Leads",
        Category::Drums => "Drums",
    }
}

#[cfg(test)]
mod tests {
    use super::{super::scene, *};

    #[test]
    fn the_parts_of_a_header_do_not_overlap() {
        for (window, tall) in [(1180.0, 600.0), (1536.0, 668.0), (1140.0, 540.0)] {
            let area = Rect::from_min_size(pos2(0.0, 120.0), vec2(window, tall));
            for (tracks, editing) in [(1, false), (4, false), (16, false), (4, true)] {
                let scene = Scene::new(area, window, tracks, editing);
                let head = scene.head(0, 0.0);
                let p = parts(&scene, head);
                let all = [p.handle, p.name, p.more, p.mute, p.solo, p.volume];
                let all: Vec<Rect> = all.into_iter().filter(|r| r.is_positive()).collect();
                assert_eq!(all.len(), if editing { 3 } else { 6 });
                for (i, a) in all.iter().enumerate() {
                    assert!(head.expand(0.1).contains_rect(*a), "{a:?}");
                    for b in &all[i + 1..] {
                        let both = a.shrink(0.5).intersect(b.shrink(0.5));
                        // The room for the letters of a name goes a little further than what is touched.
                        let letters = *a == p.name && (*b == p.more || editing);
                        assert!(!both.is_positive() || letters, "{a:?} {b:?}");
                    }
                }
                for touched in [p.mute, p.solo, p.more].iter().filter(|r| r.is_positive()) {
                    assert!(touched.size().min_elem() >= size::TOUCH - 0.1);
                }
            }
        }
    }

    #[test]
    fn only_the_ends_of_the_list_push_however_low_it_is() {
        for high in [0.0, 1.0, 56.0, 60.0, 400.0] {
            let list = Rangef::new(196.0, 196.0 + high);
            assert_eq!(push(list.center(), list), 0.0, "{high}");
            assert!(push(list.min - 1.0, list) < 0.0, "{high}");
            assert!(push(list.max + 1.0, list) > 0.0, "{high}");
        }
        // In a list with room for it the last thirty pixels do, more the further out.
        let list = Rangef::new(200.0, 600.0);
        assert_eq!((push(230.0, list), push(570.0, list)), (0.0, 0.0));
        assert_eq!((push(220.0, list), push(580.0, list)), (-120.0, 120.0));
        assert_eq!((push(0.0, list), push(900.0, list)), (-480.0, 480.0));
    }

    #[test]
    fn a_held_track_makes_room() {
        let row = scene::ROW;
        assert_eq!(landing(20.0, 0.0, row, 4), 0);
        assert_eq!(landing(row * 1.6, 0.0, row, 4), 2);
        assert_eq!(landing(row * 40.0, 0.0, row, 4), 3);
        assert_eq!(landing(-50.0, 0.0, row, 4), 0);
        let order = |home, to| (0..4).map(|i| shifted(i, home, to)).collect::<Vec<_>>();
        assert_eq!(order(1, 1), [0, 1, 2, 3]);
        assert_eq!(order(0, 2)[1..], [0, 1, 3]);
        assert_eq!(order(3, 1)[..3], [0, 2, 3]);
    }
}
