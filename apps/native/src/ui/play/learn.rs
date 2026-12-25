//! A lesson takes the place of the sound picker. Only a change of chord or tuning runs the search.
use crate::{
    studio::Studio,
    theme,
    ui::widgets::{choices, focus_ring, line, Button, Choice, Icon, Item, Places},
};
use eframe::egui::{accesskit::Role, pos2, vec2, Align2, Rect, Sense, Stroke, Ui, WidgetInfo};
use rh_ai::tools::PhraseNote;
use rh_guitar::harmony::{lesson, Kind, Lesson, Selection};

type LessonKey = (Selection, [u8; 6], i8);

#[derive(Default)]
pub struct Learn {
    study: Selection,
    history: Vec<Selection>,
    cache: Option<(LessonKey, Lesson)>,
    menu: Option<&'static str>,
    degrees: bool,
    playing: bool,
    single_note: bool,
    last_keys: [u32; 4],
    hint: String,
}

impl Learn {
    pub fn stop(&mut self, studio: &mut Studio) {
        self.menu = None;
        if self.playing {
            studio.stop_demo();
            self.playing = false;
        }
    }

    pub fn show(&mut self, ui: &Ui, rect: Rect, neck: Rect, studio: &mut Studio) {
        let input = &studio.view().input;
        let key = (self.study, input.tuning, input.transpose);
        if self.cache.as_ref().is_none_or(|(last, _)| *last != key) {
            self.stop(studio);
            self.last_keys = [0; 4];
            self.cache = Some((key, lesson(key.0, key.1, key.2)));
        }
        let Some((_, data)) = &self.cache else { return };
        let current = self.study;
        let mut next = current;
        let chord = current.kind == Kind::Chord;
        let left = rect.left();
        let width = rect.width();
        let start = rect.top() + 26.0;
        let ways = Places::new(
            "study",
            &["Chords", "Scales", "Modes"],
            current.kind as usize,
        )
        .gap(26.0);
        let mut x = left + ways.width(ui) + 24.0;
        if let Some(i) = ways.at(ui, pos2(left, start)) {
            next = Selection {
                root: current.root,
                kind: [Kind::Chord, Kind::Scale, Kind::Mode][i],
                ..Selection::default()
            };
        }
        let mut menu = |name: &'static str, labels: &[&str], selected: usize| {
            let text = *labels.get(selected)?;
            let button = Button::new(text).opens().tag(name);
            let size = button.size(ui);
            let hit = Rect::from_min_size(pos2(x, start - size.y / 2.0), size);
            x += size.x;
            if button.at(ui, hit).clicked() {
                self.menu = Some(name);
            }
            if self.menu != Some(name) {
                return None;
            }
            let items: Vec<_> = labels
                .iter()
                .enumerate()
                .map(|(i, label)| Item::new(label).checked(i == selected))
                .collect();
            match choices(ui.ctx(), ("learn", name), hit, &items) {
                Choice::Open => None,
                Choice::Closed => {
                    self.menu = None;
                    None
                }
                Choice::Picked(i) => {
                    self.menu = None;
                    Some(i)
                }
            }
        };
        if let Some(root) = menu("Root", &data.roots, current.root as usize) {
            next = Selection {
                root: root as u8,
                inversion: 0,
                shape: 0,
                ..current
            };
        }
        if let Some(index) = menu("Pattern", &data.options, current.index) {
            next = Selection {
                index,
                inversion: 0,
                shape: 0,
                ..current
            };
        }
        let inversions: Vec<_> = data.inversions.iter().map(String::as_str).collect();
        if let Some(inversion) = menu("Inversion", &inversions, current.inversion) {
            next = Selection {
                inversion,
                shape: 0,
                ..current
            };
        }

        let y = start + 56.0;
        let font = theme::medium(if width > 950.0 { 48.0 } else { 32.0 });
        let title = line(
            ui.painter(),
            pos2(left, y),
            Align2::LEFT_CENTER,
            &data.title,
            &font,
            theme::IVORY,
            width * 0.5,
        );
        self.playing &= studio.demo_is_playing();
        let example = self.playing && !self.single_note;
        let (label, icon) = if example {
            ("Stop example", Icon::Stop)
        } else {
            ("Listen", Icon::Play)
        };
        let button = Button::new(label).icon(icon).tag("example");
        let at = Rect::from_min_size(pos2(title.right() + 14.0, y - 24.0), button.size(ui));
        if button.at(ui, at).clicked() {
            if example {
                studio.stop_demo();
            } else {
                preview(studio, &data.preview, chord);
            }
            self.single_note = false;
            self.playing = !example;
        }
        let mut from = rect.right();
        if !self.history.is_empty() {
            from -= 76.0;
            if Button::new("Back")
                .tag("lesson")
                .at(ui, slot(from, y, 76.0))
                .clicked()
            {
                next = self.history.pop().unwrap_or(current);
            }
        }
        if data.shapes.len() > 1 {
            let i = if current.shape < data.shapes.len() {
                current.shape
            } else {
                0
            };
            let count = data.shapes.len();
            let area = slot(from - 210.0, y, 210.0);
            let label = format!("Shape {} of {count}", i + 1);
            let step = crate::ui::widgets::form::stepper(
                ui,
                area,
                "Fingering",
                &label,
                i > 0,
                i + 1 < count,
            );
            if step != 0 {
                next.shape = i.saturating_add_signed(step as isize);
            }
        } else if !chord {
            let labels = Places::new(
                "fret labels",
                &["Notes", "Degrees"],
                usize::from(self.degrees),
            );
            let x = from - labels.width(ui) - 12.0;
            if let Some(i) = labels.at(ui, pos2(x, y)) {
                self.degrees = i == 1;
            }
        }

        let tones = data
            .tones
            .iter()
            .map(|n| format!("{} ({})", n.name, n.degree))
            .collect::<Vec<_>>()
            .join("    ");
        let text = |y, text: &str, loud| {
            let (font, ink) = if loud {
                (theme::label(20.0), theme::IVORY)
            } else {
                (theme::text(17.0), theme::CHOICE)
            };
            line(
                ui.painter(),
                pos2(left, y),
                Align2::LEFT_CENTER,
                text,
                &font,
                ink,
                width,
            );
        };
        text(y + 43.0, &tones, true);
        let keys = studio.status().keys;
        if self.playing || keys == [0; 4] {
            text(y + 71.0, &data.tip, false);
        } else {
            if self.last_keys != keys {
                self.last_keys = keys;
                let held: Vec<_> = (0..128u8)
                    .filter(|&k| keys[k as usize / 32] & (1 << (k % 32)) != 0)
                    .collect();
                self.hint = rh_guitar::harmony::feedback(current, &held, key.2);
            }
            text(y + 71.0, &self.hint, false);
        }

        let row = (rect.bottom() - 64.0).max(y + 113.0);
        let heading = if chord { "Substitutes" } else { "Chords" };
        let head = line(
            ui.painter(),
            pos2(left, row),
            Align2::LEFT_CENTER,
            heading,
            &theme::label(18.0),
            theme::QUIET,
            108.0,
        );
        let x = head.right() + 16.0;
        let cell = ((rect.right() - x) / data.links.len().max(1) as f32).min(if chord {
            222.0
        } else {
            108.0
        });
        for (i, link) in data.links.iter().enumerate() {
            let hit = slot(x + cell * i as f32, row, cell);
            let response = ui.interact(hit, ui.unique_id().with(("try", i)), Sense::click());
            response.widget_info(|| {
                WidgetInfo::labeled(Role::Button, true, format!("{}, {}", link.label, link.why))
            });
            if response.has_focus() {
                focus_ring(ui, hit);
            }
            if response.clicked() {
                if self.history.len() >= 16 {
                    self.history.remove(0);
                }
                self.history.push(current);
                next = link.target;
            }
            let ink = if response.hovered() {
                theme::IVORY
            } else {
                theme::CHOICE
            };
            for (s, offset, font) in [
                (&link.label, -10.0, theme::label(21.0)),
                (&link.why, 11.0, theme::text(15.0)),
            ] {
                line(
                    ui.painter(),
                    hit.center() + vec2(0.0, offset),
                    Align2::CENTER_CENTER,
                    s,
                    &font,
                    ink,
                    cell - 4.0,
                );
            }
        }
        let shape = data
            .shapes
            .get(current.shape)
            .or_else(|| data.shapes.first());
        let guide = match shape {
            Some(shape) => {
                let tab = shape
                    .frets
                    .iter()
                    .rev()
                    .map(|f| f.map_or("x".to_owned(), |f| f.to_string()))
                    .collect::<Vec<_>>()
                    .join("  ");
                format!("{tab}     Low to high     x mute     0 open     Fingers 1 to 4 from index to little")
            }
            None if chord => "No complete shape in this tuning. Try another bass note.".to_owned(),
            _ => "Start and finish on a ringed root. Tap any marked note to hear it.".to_owned(),
        };
        text(row + 39.0, &guide, false);
        if let Some(key) = practice(ui, neck, data, current, self.degrees, studio, self.playing) {
            preview(studio, &[key], false);
            self.playing = true;
            self.single_note = true;
        }
        if next != current {
            self.study = next;
            ui.ctx().request_repaint();
        }
    }
}

fn slot(x: f32, y: f32, width: f32) -> Rect {
    Rect::from_min_size(pos2(x, y - 24.0), vec2(width, 48.0))
}

fn preview(studio: &mut Studio, keys: &[u8], together: bool) {
    let notes: Vec<_> = keys
        .iter()
        .enumerate()
        .map(|(i, &key)| PhraseNote {
            key,
            vel: 82,
            at: i as f32 * if together { 0.024 } else { 0.36 },
            secs: if together { 1.6 } else { 0.32 },
        })
        .collect();
    studio.play_phrase(&notes);
}

fn practice(
    ui: &Ui,
    area: Rect,
    data: &Lesson,
    study: Selection,
    degrees: bool,
    studio: &Studio,
    playing: bool,
) -> Option<u8> {
    let look = theme::measures(ui.ctx());
    let painter = ui.painter();
    let left = area.left() + look.left;
    let nut = left + 78.0;
    let right = area.right() - look.right;
    let step = (right - nut) / 12.0;
    let row = area.height() / 6.0;
    let shape = data.shapes.get(study.shape).or_else(|| data.shapes.first());
    let mut play = None;
    let pressed = ui.input(|input| input.pointer.primary_pressed());
    let center = |j: usize| {
        if j == 0 {
            nut - 22.0
        } else {
            nut + (j as f32 - 0.5) * step
        }
    };
    for (j, fret) in data.frets.iter().enumerate() {
        let x = nut + j as f32 * step;
        let stroke = if j == 0 {
            Stroke::new(3.0, theme::QUIET)
        } else {
            Stroke::new(1.0, theme::HAIR)
        };
        painter.vline(x, area.y_range(), stroke);
        line(
            painter,
            pos2(center(j), area.bottom() + 12.0),
            Align2::CENTER_CENTER,
            &fret.to_string(),
            &theme::label(15.0),
            theme::QUIET,
            step,
        );
    }
    for (i, &open) in data.open.iter().enumerate() {
        let y = area.top() + (i as f32 + 0.5) * row;
        let ink = theme::string_color(i as u8 + 1);
        let label = data.roots[open as usize % 12];
        line(
            painter,
            pos2(left, y),
            Align2::LEFT_CENTER,
            label,
            &theme::label(17.0),
            ink,
            30.0,
        );
        painter.hline(
            nut..=right,
            y,
            Stroke::new(1.2 + 0.4 * i as f32, theme::at_rest(ink)),
        );
        if shape.is_some_and(|s| s.frets[i].is_none()) {
            line(
                painter,
                pos2(center(0), y),
                Align2::CENTER_CENTER,
                "x",
                &theme::label(18.0),
                ink,
                40.0,
            );
        }
        for (j, &fret) in data.frets.iter().enumerate() {
            if study.kind == Kind::Chord && shape.is_none_or(|s| s.frets[i] != Some(fret)) {
                continue;
            }
            let key = open + fret;
            if key > 127 {
                continue;
            }
            let Some(note) = data.tones.iter().find(|n| n.pitch == key % 12) else {
                continue;
            };
            let at = pos2(center(j), y);
            let hit = Rect::from_center_size(at, vec2(if j == 0 { 44.0 } else { step }, row));
            let response = ui.interact(hit, ui.unique_id().with(("hear", i, j)), Sense::click());
            response.widget_info(|| {
                WidgetInfo::labeled(
                    Role::Button,
                    true,
                    format!("String {}, fret {fret}, {}", i + 1, note.name),
                )
            });
            if response.has_focus() {
                focus_ring(ui, hit);
            }
            // Sound on press. Also accept a complete tap between frames or keyboard activation.
            if (pressed && response.is_pointer_button_down_on())
                || (response.clicked()
                    && (pressed || !response.clicked_by(eframe::egui::PointerButton::Primary)))
            {
                play = Some(key);
            }
            let r = (row * 0.36).min(17.0);
            let source = if playing {
                key as i16
            } else {
                key as i16 - i16::from(studio.view().input.transpose)
            };
            let held = (0..128).contains(&source)
                && studio.status().keys[source as usize / 32] & (1 << (source % 32)) != 0;
            painter.circle_filled(
                at,
                r,
                if held || response.hovered() {
                    theme::IVORY
                } else {
                    ink
                },
            );
            if note.degree == "1" {
                painter.circle_stroke(at, r + 3.0, Stroke::new(1.5, theme::IVORY));
            }
            let label = match shape {
                Some(s) => s.fingers[i].to_string(),
                None if degrees => note.degree.to_owned(),
                None => note.name.clone(),
            };
            line(
                painter,
                at,
                Align2::CENTER_CENTER,
                &label,
                &theme::sounding((r * 1.2).min(17.0)),
                theme::LOW,
                r * 2.0,
            );
        }
    }
    play
}
