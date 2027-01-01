//! A chord, a scale or a mode: what it is made of, where it lies, and how it sounds. A lesson takes the place of everything
//! above the neck. Its notes stand on the neck or on the keys, whichever was in use. Only a change of the lesson or of the
//! tuning runs the search for shapes.

mod fretboard;
mod piano;
mod sound;
mod terms;

use super::{keyboard::Keyboard, tiles::about, Layout};
use crate::{
    studio::Studio,
    theme::{self, size, Measures},
    ui::{
        ai::parts::{aloud, link_at},
        widgets::{
            balanced, choices, focus_ring, form, icon_button, line, line_width, scrolling, square,
            touched, Button, Choice, Icon, Item, Places,
        },
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align, Align2, Color32, OpenUrl, Pos2, Rect, Sense, Ui, WidgetInfo,
};
use rh_ai::tools::PhraseNote;
use rh_guitar::harmony::{feedback, lesson, Kind, Lesson, Selection, Shape};
use std::{
    rc::Rc,
    time::{Duration, Instant},
};

/// In the order of the words above a lesson.
const KINDS: [Kind; 3] = [Kind::Chord, Kind::Scale, Kind::Mode];
/// So many lessons lead back.
const STEPS: usize = 16;
/// The part of the player's guide about all this.
const GUIDE: &str = "https://getroadie.cloud/guide/play-and-change-sounds/#learn-a-chord-or-scale";
/// What can be touched reaches so far out of the text edges.
const OUT: f32 = 16.0;

type LessonKey = (Selection, [u8; 6], i8);

/// A lesson on the instrument as it is tuned.
struct Topic {
    study: Selection,
    data: Lesson,
    transpose: i8,
}

impl Topic {
    fn new((study, tuning, transpose): LessonKey) -> Self {
        Self {
            study,
            data: lesson(study, tuning, transpose),
            transpose,
        }
    }

    fn is_chord(&self) -> bool {
        self.study.kind == Kind::Chord
    }

    /// The chosen shape and its place among all. There is none for a scale, and for a few chords in rare tunings.
    fn shape(&self) -> Option<(usize, &Shape)> {
        let all = &self.data.shapes;
        let chosen = all.get(self.study.shape);
        let chosen = chosen.map(|shape| (self.study.shape, shape));
        chosen.or_else(|| all.first().map(|shape| (0, shape)))
    }

    fn has(&self, key: u8) -> bool {
        let sounds = (i16::from(key) + i16::from(self.transpose)).rem_euclid(12);
        let mut tones = self.data.tones.iter();
        tones.any(|tone| i16::from(tone.pitch) == sounds)
    }
}

/// What the notes of a lesson lie on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum On {
    Neck,
    /// The neck turned as in a book of chords, beside the lesson.
    Standing,
    Keys,
}

#[derive(Default)]
pub struct Learn {
    study: Selection,
    /// The last lesson of each kind.
    kept: [Selection; 3],
    /// The lessons before this one.
    history: Vec<Selection>,
    cache: Option<(LessonKey, Rc<Topic>)>,
    menu: Option<&'static str>,
    degrees: bool,
    vertical: bool,
    short_sustain: bool,
    slower: bool,
    repeat: bool,
    playing: bool,
    single_note: bool,
    /// When what is playing comes to its end.
    until: Option<Instant>,
    /// The fret that was tapped last: its string, from 0, and its number.
    tapped: Option<(usize, u8)>,
    verdict: Verdict,
    /// What the chord that led here was there for.
    led: Option<String>,
    /// The chord to try that somebody looked at in the last frame.
    looks: Option<usize>,
}

impl super::Play {
    /// Off-screen examples for the guide and layout checks.
    pub(crate) fn picture_lesson(&mut self, state: &str) {
        self.learning = true;
        self.learn.vertical = state != "horizontal";
        self.learn.short_sustain = state == "short";
        match state {
            "scale" => self.learn.study.kind = Kind::Scale,
            "mode" => {
                self.learn.study.kind = Kind::Mode;
                self.learn.study.index = 1;
                self.learn.degrees = true;
            }
            _ => {}
        }
    }

    pub(crate) fn picture_sounds(&mut self) {
        self.learn.menu = Some(sound::MENU);
    }
}

// ---------------------------------------------------------------- what was played

/// What the lesson says to the notes that were played last. It stays when they have ended, because whoever plays looks at
/// their fingers first.
#[derive(Default)]
struct Verdict {
    words: String,
    /// The keys that were down in the last frame.
    keys: [u32; 4],
    /// The note that was too much has gone. What still rings is judged then, unless the hand comes up altogether.
    again: Option<f64>,
}

impl Verdict {
    /// So long a hand takes to come up.
    const COMES_UP: f64 = 0.3;

    fn listen(&mut self, ui: &Ui, topic: &Topic, keys: [u32; 4]) {
        let now = ui.input(|i| i.time);
        let before = std::mem::replace(&mut self.keys, keys);
        let is_new = |i: usize| keys[i] & !before[i] != 0;
        let wrong = |keys| held(keys).any(|key| !topic.has(key));
        if (0..4).any(is_new) {
            self.judge(topic);
        } else if keys == [0; 4] {
            self.again = None;
        } else if wrong(before) && !wrong(keys) {
            self.again = Some(now + Self::COMES_UP);
        }
        match self.again {
            Some(at) if now >= at => self.judge(topic),
            Some(at) => ui
                .ctx()
                .request_repaint_after_secs((at - now) as f32 + 0.005),
            None => {}
        }
    }

    fn judge(&mut self, topic: &Topic) {
        self.again = None;
        let keys: Vec<u8> = held(self.keys).collect();
        self.words = feedback(topic.study, &keys, topic.transpose);
    }

    /// These keys are an example, and nobody has to hear what is right about it.
    fn overhear(&mut self, keys: [u32; 4]) {
        (self.keys, self.again) = (keys, None);
    }
}

fn held(keys: [u32; 4]) -> impl Iterator<Item = u8> {
    (0..128u8).filter(move |&key| keys[key as usize / 32] >> (key % 32) & 1 == 1)
}

// ---------------------------------------------------------------- where things go

/// How high the rows of a lesson are; nothing where the content of one stands in another. It follows from the room and not
/// from the lesson, so that nothing moves when another chord is chosen.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Plan {
    on: On,
    /// Nothing has room beside anything else.
    tight: bool,
    /// The frets of the shape stand beside it, in the line of the title.
    frets_beside: bool,
    /// Chords, scales and modes, and the menus.
    ways: f32,
    title: f32,
    shape: f32,
    legend: f32,
    tones: f32,
    tip: f32,
    tools: f32,
    sound: f32,
    links: f32,
    /// The chords to try begin here, beside the rest, so far from the text edge.
    column: Option<f32>,
    /// So many of them in a line.
    across: usize,
}

impl Plan {
    /// From this width on the frets of a shape stand beside it.
    const ROOMY: f32 = 860.0;
    /// Below this one every part has its own line.
    const TIGHT: f32 = 600.0;
    /// From this one on the chords to try stand beside the rest.
    const SIDE_BY_SIDE: f32 = 1060.0;
    /// Before the chords to try, when they stand beside the rest.
    const BETWEEN: f32 = 48.0;
    /// Of the words above the chords to try.
    const HEAD: f32 = 20.0;
    /// The most that is left free between two rows.
    const AIR: f32 = 44.0;
    /// Around the words of a chord to try.
    const AROUND: f32 = 10.0;
    /// So much room has one that could stand in the place of a chord, for all of its words.
    const WORDS: f32 = 142.0;

    fn new(width: f32, look: &Measures, on: On, kind: Kind) -> Self {
        let chord = kind == Kind::Chord;
        // They begin where the sliders begin, and the chord that is heard.
        let column = look.column(width + look.left + look.right) - look.left;
        let column = (on != On::Standing && width >= Self::SIDE_BY_SIDE).then_some(column);
        let room = width - column.unwrap_or(0.0);
        // There are at most so many, and they need so much for all of their words.
        let (most, least) = if chord { (3, Self::WORDS) } else { (7, 92.0) };
        let across = ((room / least) as usize).clamp(1, most);
        let links = Self::HEAD + most.div_ceil(across) as f32 * size::TOUCH;
        let plan = Self {
            on,
            tight: false,
            frets_beside: width >= Self::ROOMY,
            ways: 60.0,
            title: 50.0,
            shape: 0.0,
            legend: if width >= Self::ROOMY { 22.0 } else { 40.0 },
            tones: size::TOUCH,
            tip: 0.0,
            tools: size::TOUCH,
            sound: 0.0,
            links: if column.is_some() { 0.0 } else { links },
            column,
            across,
        };
        if width >= Self::TIGHT {
            return plan;
        }
        let shape = chord && on != On::Keys;
        Self {
            tight: true,
            ways: 100.0,
            title: size::TOUCH,
            shape: if shape { size::TOUCH } else { 0.0 },
            legend: if chord { 36.0 } else { 22.0 },
            tones: 44.0,
            tip: 42.0,
            sound: size::TOUCH,
            ..plan
        }
    }

    fn rows(&self) -> [f32; 9] {
        [
            self.ways,
            self.title,
            self.shape,
            self.legend,
            self.tones,
            self.tip,
            self.tools,
            self.sound,
            self.links,
        ]
    }

    fn height(&self) -> f32 {
        self.rows().iter().sum()
    }

    /// Between two rows, when there is so much room for all of them.
    fn gap(&self, room: f32) -> f32 {
        let rows = self.rows().iter().filter(|row| **row > 0.0).count();
        ((room - self.height()) / (rows - 1) as f32).clamp(0.0, Self::AIR)
    }

    /// The rows below the title end where the chords to try begin.
    fn width(&self, all: f32) -> f32 {
        self.column.map_or(all, |from| from - Self::BETWEEN)
    }
}

impl Learn {
    fn on(&self, keys: bool) -> On {
        match (keys, self.vertical) {
            (true, _) => On::Keys,
            (false, true) => On::Standing,
            (false, false) => On::Neck,
        }
    }

    /// Share the height between the lesson and its notes. A neck that stands takes its room from the side, and the line
    /// with the surfaces goes to the foot.
    pub(super) fn layout(&self, layout: &mut Layout, keys: bool) {
        let on = self.on(keys);
        if on == On::Standing {
            let bottom = layout.surface.bottom() + 16.0;
            let down = bottom - layout.header.bottom();
            layout.header = layout.header.translate(vec2(0.0, down));
            let body = layout.above.with_max_y(layout.header.top() - 8.0);
            let width = (body.width() * 0.31).clamp(190.0, 390.0);
            layout.surface = body.with_min_x(body.right() - width);
            layout.above = body.with_max_x(layout.surface.left() - 20.0);
            return;
        }
        let plan = Plan::new(layout.above.width(), layout.look, on, self.study.kind);
        let room = layout.above.height() + layout.surface.height();
        let most = (room * 0.5).clamp(276.0, 480.0);
        let notes = (room - plan.height()).clamp(Layout::LOWEST, most);
        let down = layout.surface.height() - notes;
        layout.above.max.y += down;
        layout.header = layout.header.translate(vec2(0.0, down));
        layout.surface.min.y += down;
    }

    /// Horizontal or vertical, for a lesson on the neck. Begins here and returns where it ends.
    pub(super) fn turn(&mut self, ui: &Ui, left: Pos2) -> f32 {
        let labels = ["Horizontal", "Vertical"];
        let ways = Places::new("lesson neck", &labels, usize::from(self.vertical)).gap(22.0);
        let end = left.x + ways.width(ui);
        if let Some(i) = ways.at(ui, left) {
            self.vertical = i == 1;
            ui.ctx().request_repaint();
        }
        end
    }
}

// ---------------------------------------------------------------- another lesson

impl Learn {
    fn topic(&mut self, studio: &mut Studio) -> Rc<Topic> {
        let input = &studio.view().input;
        let key = (self.study, input.tuning, input.transpose);
        if let Some((_, topic)) = self.cache.as_ref().filter(|(last, _)| *last == key) {
            return topic.clone();
        }
        self.stop(studio);
        // What rings on was meant for the lesson before.
        self.verdict = Verdict::default();
        self.verdict.overhear(studio.status().keys);
        let topic = Rc::new(Topic::new(key));
        self.cache = Some((key, topic.clone()));
        topic
    }

    /// Another shape of the same chord is no lesson of its own.
    fn change(&mut self, ui: &Ui, next: Selection) {
        let shape = next.shape;
        if next
            != (Selection {
                shape,
                ..self.study
            })
        {
            if self.history.len() >= STEPS {
                self.history.remove(0);
            }
            self.history.push(self.study);
            self.led = None;
        }
        self.open(ui, next);
    }

    fn back(&mut self, ui: &Ui) {
        if let Some(before) = self.history.pop() {
            self.led = None;
            self.open(ui, before);
        }
    }

    fn open(&mut self, ui: &Ui, next: Selection) {
        self.study = next;
        self.kept[next.kind as usize] = next;
        ui.ctx().request_repaint();
    }

    /// The last lesson of this kind, in the key of the current one.
    fn last(&self, kind: Kind) -> Selection {
        let last = Selection {
            kind,
            ..self.kept[kind as usize]
        };
        if last.root == self.study.root {
            return last;
        }
        Selection {
            root: self.study.root,
            inversion: 0,
            shape: 0,
            ..last
        }
    }
}

// ---------------------------------------------------------------- hearing it

impl Learn {
    pub fn stop(&mut self, studio: &mut Studio) {
        (self.menu, self.looks) = (None, None);
        if self.playing {
            studio.stop_demo();
            self.playing = false;
        }
    }

    fn play(&mut self, studio: &mut Studio, notes: &[PhraseNote], single: bool) {
        let end = notes.iter().map(|n| n.at + n.secs).fold(0.0, f32::max);
        // A moment earlier, because every note is rounded by itself.
        let end = Duration::from_secs_f32((end - 0.02).max(0.0));
        self.until = Some(Instant::now() + end);
        studio.play_phrase(notes);
        (self.playing, self.single_note) = (true, single);
    }

    /// Everything that is marked. `keys` are the ones in sight while the lesson lies on those.
    fn listen(&mut self, studio: &mut Studio, topic: &Topic, keys: Option<(u8, u8)>) {
        let on_keys = keys.map(|keys| piano::in_sight(topic, keys));
        let sounds = |key: u8| key.saturating_add_signed(topic.transpose).min(127);
        let keys = on_keys.map(|keys| keys.into_iter().map(sounds).collect());
        let keys: Vec<u8> = keys.unwrap_or_else(|| topic.data.preview.clone());
        let notes = example_notes(&keys, topic.is_chord(), !self.short_sustain);
        let notes = if self.slower {
            slowed(notes, topic.is_chord())
        } else {
            notes
        };
        self.verdict.words.clear();
        self.play(studio, &notes, false);
    }

    /// An example that has come to its end begins again, if that is wanted. One that was stopped elsewhere does not.
    fn carry_on(&mut self, studio: &mut Studio, topic: &Topic, keys: Option<(u8, u8)>) {
        if !self.playing || studio.demo_is_playing() {
            return;
        }
        let ended = self.until.is_some_and(|until| Instant::now() >= until);
        self.playing = false;
        if ended && self.repeat && !self.single_note {
            self.listen(studio, topic, keys);
        }
    }

    /// How much higher than what is shown an example sounds, for a transposition.
    pub(super) fn shift(&self, studio: &Studio) -> i8 {
        if self.playing {
            studio.view().input.transpose
        } else {
            0
        }
    }
}

/// Keep scale steps distinct and hold only the final tonic.
fn example_notes(keys: &[u8], together: bool, long: bool) -> Vec<PhraseNote> {
    keys.iter()
        .enumerate()
        .map(|(i, &key)| PhraseNote {
            key,
            vel: 82,
            at: i as f32 * if together { 0.024 } else { 0.36 },
            secs: (if together { 1.6 } else { 0.32 })
                + if long && (together || i + 1 == keys.len()) {
                    3.5
                } else {
                    0.0
                },
        })
        .collect()
}

/// With time to follow: a scale half as fast, and the notes of a chord one after the other until all of them ring.
fn slowed(mut notes: Vec<PhraseNote>, together: bool) -> Vec<PhraseNote> {
    let last = notes.last().map_or(0.0, |note| note.at);
    for note in &mut notes {
        if together {
            note.secs += (last - note.at) * 10.0;
            note.at *= 10.0;
        } else {
            note.at *= 2.0;
            note.secs += 0.32;
        }
    }
    notes
}

// ---------------------------------------------------------------- what stands above the notes

impl Learn {
    /// Everything but the notes. `keys` are the lowest and the highest one in sight while the lesson lies on the keys.
    /// Returns whether somebody wants to look through all sounds.
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        studio: &mut Studio,
        keys: Option<(u8, u8)>,
    ) -> bool {
        let topic = self.topic(studio);
        self.carry_on(studio, &topic, keys);
        let now = studio.status().keys;
        if self.playing {
            self.verdict.overhear(now);
        } else {
            self.verdict.listen(ui, &topic, now);
        }
        let look = theme::measures(ui.ctx());
        let on = self.on(keys.is_some());
        let plan = Plan::new(rect.width(), look, on, topic.study.kind);
        if plan.height() <= rect.height() + 0.5 {
            return self.rows(ui, rect, studio, &topic, &plan, keys);
        }
        let mut all = false;
        let around = rect.expand2(vec2(OUT, 0.0));
        scrolling(ui, around, "lesson", plan.height(), |ui, area| {
            let area = area.shrink2(vec2(OUT, 0.0));
            all = self.rows(ui, area, studio, &topic, &plan, keys);
        });
        all
    }

    fn rows(
        &mut self,
        ui: &Ui,
        area: Rect,
        studio: &mut Studio,
        topic: &Topic,
        plan: &Plan,
        keys: Option<(u8, u8)>,
    ) -> bool {
        let gap = plan.gap(area.height());
        let (all, part) = (area.width(), plan.width(area.width()));
        let mut y = area.top();
        let mut row = |high: f32, wide: f32| {
            let row = Rect::from_min_size(pos2(area.left(), y), vec2(wide, high));
            y += if high > 0.0 { high + gap } else { 0.0 };
            row
        };
        let (ways, title, shape) = (
            row(plan.ways, all),
            row(plan.title, all),
            row(plan.shape, all),
        );
        let (legend, tones, tip) = (
            row(plan.legend, part),
            row(plan.tones, part),
            row(plan.tip, part),
        );
        let (tools, sound) = (row(plan.tools, part), row(plan.sound, part));
        let links = row(plan.links, all);

        self.choose(ui, ways, topic, plan);
        let after = self.head(ui, title, topic, plan);
        if self.example(ui, pos2(after, title.center().y)) {
            if self.playing && !self.single_note {
                self.stop(studio);
            } else {
                self.listen(studio, topic, keys);
            }
        }
        let after = pos2(after + LISTEN, title.center().y);
        if plan.tight {
            self.shape(ui, shape.left_center() - vec2(OUT - 4.0, 0.0), topic, true);
        } else if plan.on != On::Keys && topic.is_chord() {
            self.shape(ui, after, topic, plan.frets_beside);
        } else {
            self.labels(ui, after + vec2(20.0, 0.0));
        }
        legend_of(ui, legend, topic, plan);
        let end = tones_of(ui, tones, topic);
        let tip = if plan.tight {
            tip
        } else {
            tones.with_min_x(end + 24.0)
        };
        self.says(ui, tip, topic);

        let end = self.tools(ui, tools);
        let mut beside = if plan.tight {
            sound.with_min_x(sound.left() - Button::AIR)
        } else {
            tools.with_min_x(end)
        };
        if plan.tight && !topic.is_chord() {
            beside.max.x -= 160.0;
            self.labels(ui, pos2(beside.right() + 24.0, beside.center().y));
        }
        let did = sound::picker(ui, beside, studio, &mut self.menu);
        if did != sound::Did::Nothing {
            self.stop(studio);
        }
        match plan.column {
            // The words on the line of the legend, and the chords on those below it.
            Some(from) => {
                let column = |row: Rect| {
                    let wide = all - from;
                    Rect::from_min_size(
                        pos2(area.left() + from, row.center().y - size::TOUCH / 2.0),
                        vec2(wide, size::TOUCH),
                    )
                };
                let head = pos2(area.left() + from, legend.center().y);
                self.links(ui, head, [column(tones), column(tools)], topic, plan);
            }
            None => {
                let head = pos2(links.left(), links.top() + Plan::HEAD / 2.0);
                let first = Rect::from_min_size(
                    pos2(links.left(), links.top() + Plan::HEAD),
                    vec2(links.width(), size::TOUCH),
                );
                let second = first.translate(vec2(0.0, size::TOUCH));
                self.links(ui, head, [first, second], topic, plan);
            }
        }
        did == sound::Did::WantsAll
    }

    /// Chords, scales and modes, the menus for what was chosen of those, and the way to the guide.
    fn choose(&mut self, ui: &Ui, row: Rect, topic: &Topic, plan: &Plan) {
        /// From the middle of a word up to the middle of what it stands for.
        const NAME: f32 = 26.0;
        let study = topic.study;
        let labels = ["Chords", "Scales", "Modes"];
        let kinds = Places::new("study", &labels, study.kind as usize).gap(26.0);
        let words = row.bottom() - size::TOUCH / 2.0;
        let (first, mut x) = if plan.tight {
            (row.top() + size::TOUCH / 2.0, row.left() - Button::AIR)
        } else {
            (words, row.left() + kinds.width(ui) + 22.0)
        };
        if let Some(i) = kinds.at(ui, pos2(row.left(), first)) {
            self.change(ui, self.last(KINDS[i]));
        }
        let pattern = ["Chord", "Scale", "Mode"][study.kind as usize];
        let inversions: Vec<&str> = topic.data.inversions.iter().map(String::as_str).collect();
        let menus: [(&'static str, &[&str], usize); 3] = [
            ("Root", &topic.data.roots, study.root as usize),
            (pattern, &topic.data.options, study.index),
            ("Lowest note", &inversions, study.inversion),
        ];
        for (which, (name, all, chosen)) in menus.into_iter().enumerate() {
            let Some(value) = all.get(chosen) else {
                continue;
            };
            let button = Button::new(value).opens().known_as(name).tag("lesson");
            let corner = pos2(x, words - size::TOUCH / 2.0);
            let at = Rect::from_min_size(corner, button.size(ui));
            x = at.right();
            let (over, left) = (
                pos2(at.left() + Button::AIR, words - NAME),
                Align2::LEFT_CENTER,
            );
            let small = theme::text(size::SMALL);
            line(ui.painter(), over, left, name, &small, theme::QUIET, 100.0);
            let response = button.at(ui, at);
            about(ui, &response, name);
            if response.clicked() {
                self.menu = Some(name);
            }
            let Some(picked) = self.picked(ui, at, name, all, chosen) else {
                continue;
            };
            let begins = Selection {
                inversion: 0,
                shape: 0,
                ..study
            };
            let next = match which {
                0 => Selection {
                    root: picked as u8,
                    ..begins
                },
                1 => Selection {
                    index: picked,
                    ..begins
                },
                _ => Selection {
                    inversion: picked,
                    ..begins
                },
            };
            if picked != chosen {
                self.change(ui, next);
            }
        }
        let guide = "Guide";
        let wide = line_width(ui.painter(), guide, &theme::label(size::LABEL));
        let start = pos2(row.right() - wide, first);
        if !plan.tight && x + 12.0 > start.x {
            return;
        }
        if link_at(
            ui,
            start,
            guide,
            "How to learn a chord or a scale, in the guide",
        )
        .1
        {
            ui.ctx().open_url(OpenUrl::new_tab(GUIDE));
        }
    }

    /// What was chosen in the menu under this button, if that is open.
    fn picked(
        &mut self,
        ui: &Ui,
        at: Rect,
        name: &'static str,
        labels: &[&str],
        chosen: usize,
    ) -> Option<usize> {
        if self.menu != Some(name) {
            return None;
        }
        let item = |(i, label)| Item::new(label).checked(i == chosen);
        let items: Vec<Item> = labels.iter().copied().enumerate().map(item).collect();
        let choice = choices(ui.ctx(), ("learn", name), at, &items);
        if choice != Choice::Open {
            self.menu = None;
        }
        match choice {
            Choice::Picked(i) => Some(i),
            _ => None,
        }
    }

    /// The way back, and what the lesson is about. Returns where the next thing in the line begins.
    fn head(&mut self, ui: &Ui, row: Rect, topic: &Topic, plan: &Plan) -> f32 {
        let y = row.center().y;
        let at = pos2(row.left() - OUT + size::TOUCH / 2.0, y);
        let back = icon_button(Icon::ChevronLeft, "Back").icon_size(18.0);
        let back = back.enabled(!self.history.is_empty());
        let at = square(at, size::TOUCH);
        if back.at(ui, at).clicked() {
            self.back(ui);
        }
        let left = at.right() + 2.0;
        let after = match (plan.tight, topic.is_chord() && plan.on != On::Keys) {
            (true, _) => 0.0,
            (false, true) if plan.frets_beside => STEPPER + FRETS,
            (false, true) => STEPPER,
            (false, false) => 150.0,
        };
        let room = row.right() - left - 6.0 - LISTEN - after;
        let largest = match (plan.tight, theme::measures(ui.ctx()).wide) {
            (true, _) => 32.0,
            (false, false) => 38.0,
            (false, true) => 44.0,
        };
        let name = &topic.data.title;
        let painter = ui.painter();
        let fits = |size: &f32| {
            *size <= largest && line_width(painter, name, &theme::medium(*size)) <= room
        };
        let mut sizes = [44.0, 38.0, 32.0, 28.0, 24.0].into_iter();
        let font = theme::medium(sizes.find(fits).unwrap_or(size::VIEW));
        let (at, from) = (pos2(left, y), Align2::LEFT_CENTER);
        let title = line(painter, at, from, name, &font, theme::IVORY, room);
        aloud(
            ui,
            title,
            "lesson",
            Role::Heading,
            &terms::title_aloud(topic),
        );
        title.right() + 6.0
    }

    /// Whether somebody wants to hear it, or has heard enough.
    fn example(&self, ui: &Ui, left: Pos2) -> bool {
        let (word, icon) = if self.playing && !self.single_note {
            ("Stop example", Icon::Stop)
        } else {
            ("Listen", Icon::Play)
        };
        let button = Button::new(word).icon(icon).known_as("example");
        let corner = left - vec2(0.0, size::TOUCH / 2.0);
        let at = Rect::from_min_size(corner, button.size(ui));
        button.at(ui, at).clicked()
    }

    /// One shape after the other, and the frets of this one from the lowest string to the highest.
    fn shape(&mut self, ui: &Ui, left: Pos2, topic: &Topic, frets: bool) {
        let Some((i, shape)) = topic.shape().filter(|_| topic.is_chord()) else {
            return;
        };
        let count = topic.data.shapes.len();
        let corner = left - vec2(0.0, size::TOUCH / 2.0);
        let area = Rect::from_min_size(corner, vec2(STEPPER, size::TOUCH));
        let words = format!("Shape {} of {count}", i + 1);
        let step = form::stepper(ui, area, "Fingering", &words, i > 0, i + 1 < count);
        if step != 0 {
            let next = Selection {
                shape: i.saturating_add_signed(step as isize),
                ..topic.study
            };
            self.change(ui, next);
        }
        if frets {
            frets_of(ui, pos2(area.right() + 14.0, left.y), shape);
        }
    }

    /// What is written on the notes of a lesson that no finger belongs to.
    fn labels(&mut self, ui: &Ui, left: Pos2) {
        let labels = ["Notes", "Degrees"];
        let chosen = usize::from(self.degrees);
        let ways = Places::new("fret labels", &labels, chosen).gap(26.0);
        if let Some(i) = ways.at(ui, left) {
            self.degrees = i == 1;
        }
    }

    /// What was right and what was not, or else what to listen for. Whoever looks at a chord to try reads about that.
    fn says(&self, ui: &Ui, rect: Rect, topic: &Topic) {
        let verdict = Some(&self.verdict.words).filter(|words| !words.is_empty());
        let known = self.led.as_ref().unwrap_or(&topic.data.tip);
        let said = verdict.unwrap_or(known);
        aloud(ui, rect, "what to listen for", Role::Status, said);
        let sounds = self.verdict.keys != [0; 4] && verdict.is_some();
        let looks = self.looks.and_then(|i| topic.data.links.get(i));
        let looks = looks.map(|link| &link.about);
        let ink = if sounds && looks.is_none() {
            theme::IVORY
        } else {
            theme::CHOICE
        };
        let words = looks.unwrap_or(said);
        two_lines(ui, rect, words, ink, [size::DENSE, size::BODY, size::SMALL]);
    }

    /// How an example is played. Returns where the next thing in the line begins.
    fn tools(&mut self, ui: &Ui, row: Rect) -> f32 {
        let mut left = pos2(row.left() - Button::AIR, row.top());
        let mut long = !self.short_sustain;
        for (word, on) in [
            ("Slower", &mut self.slower),
            ("Repeat", &mut self.repeat),
            ("Long sustain", &mut long),
        ] {
            let button = Button::new(word).lamp(*on);
            let at = Rect::from_min_size(left, button.size(ui));
            if button.at(ui, at).clicked() {
                *on = !*on;
            }
            left.x = at.right();
        }
        self.short_sustain = !long;
        left.x
    }

    /// Chords that could stand in the place of this one, or that belong to the scale: from `head` on, and below it on these
    /// lines. A tap leads to them.
    fn links(&mut self, ui: &Ui, head: Pos2, lines: [Rect; 2], topic: &Topic, plan: &Plan) {
        const AIR: f32 = Plan::AROUND;
        let heading = if topic.is_chord() {
            "Try a substitute"
        } else {
            "Chords in this scale"
        };
        let painter = ui.painter();
        let (left, small) = (Align2::LEFT_CENTER, theme::text(size::SMALL));
        let words = line(painter, head, left, heading, &small, theme::QUIET, 200.0);
        aloud(ui, words, "chords to try", Role::Label, heading);
        let font = theme::label(size::VIEW);
        let mut looks = None;
        let mut x = 0.0;
        for (i, link) in topic.data.links.iter().enumerate() {
            let Some(row) = lines.get(i / plan.across) else {
                break;
            };
            if i % plan.across == 0 {
                x = row.left() - AIR;
            }
            // The chords of a scale stand in columns. A chord has only a few, and their words are of any length.
            let wide = if topic.is_chord() {
                let name = line_width(painter, &link.label, &font);
                name.max(line_width(painter, &link.why, &small)) + 2.0 * AIR
            } else {
                (row.width() / plan.across as f32).min(118.0)
            };
            let hit = Rect::from_min_size(pos2(x, row.top()), vec2(wide, row.height()));
            x = hit.right();
            let response = ui.interact(hit, ui.unique_id().with(("try", i)), Sense::click());
            let name = format!("{}, {}", link.label, link.why);
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
            about(ui, &response, &link.about);
            touched(ui, hit, &response);
            if response.has_focus() {
                focus_ring(ui, hit);
            }
            if response.hovered() || response.has_focus() {
                looks = Some(i);
            }
            let (at, room) = (hit.left_center() + vec2(AIR, 0.0), wide - AIR);
            let (above, below) = (at - vec2(0.0, 10.0), at + vec2(0.0, 12.0));
            line(painter, above, left, &link.label, &font, theme::IVORY, room);
            line(painter, below, left, &link.why, &small, theme::QUIET, room);
            if response.clicked() {
                self.change(ui, link.target);
                (self.led, looks) = (Some(link.about.clone()), None);
            }
        }
        if self.looks != looks {
            self.looks = looks;
            ui.ctx().request_repaint();
        }
    }
}

/// So much the longer one of the two words beside the title takes.
const LISTEN: f32 = 156.0;
/// For one shape after the other.
const STEPPER: f32 = 206.0;
/// For the frets of a shape with two figures on every string, and the space before them.
const FRETS: f32 = 214.0;

/// What a player reads: "× 3 2 0 1 0", from the lowest string. Returns where it ends.
fn frets_of(ui: &Ui, left: Pos2, shape: &Shape) -> f32 {
    let painter = ui.painter();
    let (from, font) = (Align2::LEFT_CENTER, theme::medium(26.0));
    let mut at = left;
    let mut aloud_words = Vec::with_capacity(shape.frets.len());
    for fret in shape.frets.iter().rev() {
        let word = fret.map_or("×".to_owned(), |fret| fret.to_string());
        at.x = line(painter, at, from, &word, &font, theme::IVORY, 40.0).right() + 12.0;
        aloud_words.push(match fret {
            None => "mute".to_owned(),
            Some(0) => "open".to_owned(),
            Some(_) => word,
        });
    }
    let end = at.x - 12.0;
    let all = Rect::from_min_max(left - vec2(0.0, 16.0), pos2(end, left.y + 16.0));
    let words = format!("Frets from low to high: {}", aloud_words.join(", "));
    aloud(ui, all, "frets", Role::Label, &words);
    end
}

/// What the signs mean. Where the title had no room for the frets, those come first.
fn legend_of(ui: &Ui, row: Rect, topic: &Topic, plan: &Plan) {
    let mut row = row;
    let shape = topic.shape().map(|(_, shape)| shape);
    let on_neck = plan.on != On::Keys;
    if let Some(shape) = shape.filter(|_| on_neck && !plan.frets_beside && !plan.tight) {
        row.min.x = frets_of(ui, row.left_center(), shape) + 22.0;
    }
    let words = match (on_neck, topic.is_chord()) {
        (true, true) if shape.is_some() => {
            "Low to high · × mute · 0 open · fingers 1 to 4 from index to little · ring: the root"
        }
        (true, true) => "No complete shape in this tuning. Try another lowest note.",
        (true, false) => "Start and finish on a ringed root. Tap any fret to hear it.",
        (false, true) => {
            "Press the bright keys. Every marked key belongs to this chord. The ring is the root."
        }
        (false, false) => {
            "Start and finish on a ringed root. Every marked key belongs to this scale."
        }
    };
    two_lines(ui, row, words, theme::QUIET, [size::SMALL; 3]);
    // The frets are read out in words, and the signs mean nothing to the ear.
    if words.ends_with('.') {
        aloud(ui, row, "legend", Role::Label, words);
    }
}

/// The notes, each with what it is to the root below it. Returns where they end.
fn tones_of(ui: &Ui, row: Rect, topic: &Topic) -> f32 {
    const BETWEEN: f32 = 10.0;
    let painter = ui.painter();
    let (left, small) = (Align2::LEFT_CENTER, theme::text(size::SMALL));
    let font = theme::label(size::VIEW);
    let mut x = row.left();
    let mut end = x;
    for tone in &topic.data.tones {
        let y = row.center().y;
        let degree = terms::degree(tone.degree);
        let (above, below) = (pos2(x, y - 12.0), pos2(x, y + 11.0));
        let name = line(painter, above, left, &tone.name, &font, theme::IVORY, 60.0);
        let below = line(painter, below, left, &degree, &small, theme::QUIET, 60.0);
        end = name.right().max(below.right());
        x = end + BETWEEN;
    }
    let aloud_words = topic.data.tones.iter().map(terms::tone_aloud);
    let words = format!("Notes: {}", aloud_words.collect::<Vec<_>>().join("; "));
    aloud(ui, row.with_max_x(end), "notes", Role::Label, &words);
    end
}

/// A sentence in the middle of this height, in the first of these sizes in which two lines are enough for it.
fn two_lines(ui: &Ui, rect: Rect, words: &str, ink: Color32, sizes: [f32; 3]) {
    let painter = ui.painter();
    let lay = |size| {
        let font = theme::text(size);
        balanced(painter, words, &font, ink, rect.width(), Align::LEFT)
    };
    let mut texts = sizes.into_iter().map(lay);
    let text = texts.find(|text| text.rows.len() <= 2);
    let text = text.unwrap_or_else(|| lay(size::SMALL));
    let corner = pos2(rect.left(), rect.center().y - text.size().y / 2.0);
    painter.galley(corner, text, ink);
}

// ---------------------------------------------------------------- the notes

impl Learn {
    /// The notes on the neck. A tap plays any fret.
    pub(super) fn on_neck(&mut self, ui: &Ui, area: Rect, studio: &mut Studio) {
        let topic = self.topic(studio);
        let board = fretboard::Board {
            topic: &topic,
            degrees: self.degrees,
            standing: self.vertical,
            playing: self.playing,
            tapped: self.tapped,
        };
        if let Some((string, fret)) = board.show(ui, area, studio) {
            self.tapped = Some((string, fret));
            let key = (topic.data.open[string] + fret).min(127);
            self.play(studio, &example_notes(&[key], false, false), true);
        }
    }

    /// The notes on the keys, which are there already and can be played with a finger. Somebody without one plays what is
    /// marked.
    pub(super) fn on_keys(
        &mut self,
        ui: &Ui,
        rect: Rect,
        studio: &mut Studio,
        keyboard: &Keyboard,
    ) {
        let topic = self.topic(studio);
        let marks = piano::Marks {
            topic: &topic,
            degrees: self.degrees,
            bright: piano::in_sight(&topic, keyboard.range(rect.width())),
            shift: self.shift(studio),
        };
        if let Some(key) = marks.show(ui, &keyboard.in_sight(rect), studio) {
            self.play(studio, &example_notes(&[key], false, false), true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_sustain_extends_the_release_without_changing_the_phrase() {
        for together in [false, true] {
            let keys = [48, 52, 55, 60];
            let short = example_notes(&keys, together, false);
            let long = example_notes(&keys, together, true);
            assert_eq!(long.len(), keys.len());
            for (i, (a, b)) in short.iter().zip(&long).enumerate() {
                assert_eq!((a.key, a.at, a.vel), (b.key, b.at, b.vel));
                assert_eq!(a.secs, if together { 1.6 } else { 0.32 });
                let extra = if together || i == keys.len() - 1 {
                    3.5
                } else {
                    0.0
                };
                assert!((b.secs - a.secs - extra).abs() < 0.0001);
            }
        }
        assert_eq!(example_notes(&[60], false, false)[0].secs, 0.32);
    }

    #[test]
    fn a_slow_example_keeps_its_notes_and_a_slow_chord_ends_together() {
        let keys = [48, 52, 55, 60];
        for together in [false, true] {
            let usual = example_notes(&keys, together, true);
            let slow = slowed(example_notes(&keys, together, true), together);
            let steps: Vec<f32> = slow.windows(2).map(|n| n[1].at - n[0].at).collect();
            let least = if together { 0.2 } else { 0.7 };
            assert!(steps.iter().all(|step| *step >= least), "{steps:?}");
            let names = |notes: &[PhraseNote]| notes.iter().map(|n| n.key).collect::<Vec<_>>();
            assert_eq!(names(&slow), names(&usual));
            if together {
                let ends: Vec<f32> = slow.iter().map(|n| n.at + n.secs).collect();
                assert!(
                    ends.iter().all(|end| (end - ends[0]).abs() < 0.001),
                    "{ends:?}"
                );
            }
        }
    }

    #[test]
    fn every_chord_to_try_has_room_for_all_of_its_words() {
        let ctx = eframe::egui::Context::default();
        theme::install(&ctx);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let begin = Selection::default();
            let count = lesson(begin, [60; 6], 0).options.len();
            for index in 0..count {
                for link in lesson(Selection { index, ..begin }, [60; 6], 0).links {
                    let small = theme::text(size::SMALL);
                    let wide = line_width(ui.painter(), &link.why, &small) + 2.0 * Plan::AROUND;
                    assert!(wide <= Plan::WORDS, "{}: {wide}", link.why);
                }
            }
        });
        output.textures_delta.clear();
    }

    #[test]
    fn a_lesson_fits_wherever_it_is_shown() {
        // The widths of the rows and the heights that are left for them: on the neck, and beside one that stands.
        for (width, high, look, on) in [
            (1076.0, 475.0 - 222.0, &theme::NARROW, On::Neck),
            (676.0, 475.0 - 150.0, &theme::NARROW, On::Neck),
            (1116.0, 535.0 - 222.0, &theme::NARROW, On::Keys),
            (1008.0, 644.0 - 150.0, &theme::WIDE, On::Neck),
            (1448.0, 644.0 - 222.0, &theme::WIDE, On::Neck),
            (722.0, 483.0, &theme::NARROW, On::Standing),
            (446.0, 483.0, &theme::NARROW, On::Standing),
            (474.0, 543.0, &theme::NARROW, On::Standing),
            (602.0, 591.0, &theme::NARROW, On::Standing),
            (1038.0, 664.0, &theme::WIDE, On::Standing),
        ] {
            for kind in KINDS {
                let plan = Plan::new(width, look, on, kind);
                let what = format!("{width}, {on:?}, {kind:?}: {plan:?}");
                assert!(plan.height() <= high, "{what}");
                assert!((0.0..=Plan::AIR).contains(&plan.gap(high)), "{what}");
                let most: usize = if kind == Kind::Chord { 3 } else { 7 };
                let lines = most.div_ceil(plan.across);
                assert!(
                    lines <= 2,
                    "there are two lines for the chords to try: {what}"
                );
            }
        }
    }
}
