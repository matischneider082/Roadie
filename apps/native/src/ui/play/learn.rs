//! A lesson takes the place of the sound picker. Only a change of chord or tuning runs the search.
mod sound;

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
    vertical: bool,
    short_sustain: bool,
    playing: bool,
    single_note: bool,
    last_keys: [u32; 4],
    hint: String,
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

impl Learn {
    pub fn stop(&mut self, studio: &mut Studio) {
        self.menu = None;
        if self.playing {
            studio.stop_demo();
            self.playing = false;
        }
    }

    /// Keep the surface tabs clear of both the diagram and the lesson controls.
    pub(super) fn layout(&self, layout: &mut super::Layout) {
        let rect = layout.above;
        if self.vertical {
            let bottom = layout.surface.bottom() + 16.0;
            layout.header = layout
                .header
                .translate(vec2(0.0, bottom - layout.header.bottom()));
            let body = rect.with_max_y(layout.header.top() - 8.0);
            let width = (body.width() * 0.31).clamp(190.0, 390.0);
            layout.surface = body.with_min_x(body.right() - width);
            layout.above = body.with_max_x(layout.surface.left() - 20.0);
        } else {
            let extra = (302.0 - rect.height()).max(0.0);
            layout.above.max.y += extra;
            layout.header = layout.header.translate(vec2(0.0, extra));
            layout.surface.min.y += extra;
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
        let vertical = self.vertical;
        let compact = width < 610.0;
        let start = rect.top() + 26.0;
        let menus_y = if compact { start + 48.0 } else { start };
        let ways = Places::new(
            "study",
            &["Chords", "Scales", "Modes"],
            current.kind as usize,
        )
        .gap(26.0);
        let mut x = if compact {
            left
        } else {
            left + ways.width(ui) + 24.0
        };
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
            let mut size = button.size(ui);
            let reserve = if name == "Pattern" && chord {
                138.0
            } else {
                0.0
            };
            size.x = size.x.min((rect.right() - x - reserve).max(48.0));
            let hit = Rect::from_min_size(pos2(x, menus_y - size.y / 2.0), size);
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

        let spare = if vertical && !compact {
            (rect.height() - 320.0).max(0.0)
        } else {
            0.0
        };
        let tools = menus_y + 50.0 + spare * 0.06;
        let orientation = Places::new(
            "lesson neck",
            &["Horizontal", "Vertical"],
            usize::from(vertical),
        )
        .gap(22.0)
        .fitted(ui, (width - 380.0).max(160.0));
        let after = left + orientation.width(ui) + 18.0;
        if let Some(i) = orientation.at(ui, pos2(left, tools)) {
            self.vertical = i == 1;
            ui.ctx().request_repaint();
        }
        let sustain = Button::new("Long sustain").lamp(!self.short_sustain);
        let size = sustain.size(ui);
        let sustain_x = if compact {
            rect.right() - size.x
        } else {
            after
        };
        if sustain.at(ui, slot(sustain_x, tools, size.x)).clicked() {
            self.short_sustain = !self.short_sustain;
        }
        let sound_x = if compact { left } else { after + size.x + 10.0 };
        let sound_y = if compact { tools + 48.0 } else { tools };
        let area = slot(sound_x, sound_y, (rect.right() - sound_x).min(290.0));
        if sound::picker(ui, area, studio, &mut self.menu) {
            self.playing = false;
        }

        let y = sound_y + 51.0 + spare * 0.25;
        let reserved = if compact {
            0.0
        } else if chord {
            210.0
        } else {
            180.0
        };
        let back = if !compact && !self.history.is_empty() {
            76.0
        } else {
            0.0
        };
        let title_width = (width - reserved - back - 180.0).max(85.0);
        let mut font = theme::medium(if width > 720.0 { 48.0 } else { 32.0 });
        let natural = crate::ui::widgets::line_width(ui.painter(), &data.title, &font);
        if natural > title_width {
            font.size = (font.size * title_width / natural).max(19.0);
        }
        let title = line(
            ui.painter(),
            pos2(left, y),
            Align2::LEFT_CENTER,
            &data.title,
            &font,
            theme::IVORY,
            title_width,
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
                studio.play_phrase(&example_notes(&data.preview, chord, !self.short_sustain));
            }
            self.single_note = false;
            self.playing = !example;
        }
        let shape_y = if compact { y + 48.0 } else { y };
        let mut from = rect.right();
        if !self.history.is_empty() {
            from -= 76.0;
            if Button::new("Back")
                .tag("lesson")
                .at(ui, slot(from, shape_y, 76.0))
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
            let area = slot(from - 210.0, shape_y, 210.0);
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
            if let Some(i) = labels.at(ui, pos2(x, shape_y)) {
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
        let y = shape_y + spare * 0.06;
        text(y + 41.0, &tones, true);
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

        let row = (rect.bottom() - 64.0 - spare * 0.28).max(y + 113.0);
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
        text(row + 39.0 + spare * 0.12, &guide, false);
        if let Some(key) = practice(ui, neck, data, self, studio, vertical) {
            studio.play_phrase(&example_notes(&[key], false, false));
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

fn practice(
    ui: &Ui,
    area: Rect,
    data: &Lesson,
    learn: &Learn,
    studio: &Studio,
    vertical: bool,
) -> Option<u8> {
    let look = theme::measures(ui.ctx());
    let painter = ui.painter();
    let study = learn.study;
    // Work in distance along the neck and distance from the first (high E) string.
    // Only positions and hit boxes turn. Text, pitches and string numbers never do.
    let (length, span) = if vertical {
        (area.height(), area.width() - 32.0)
    } else {
        (area.width() - look.left - look.right, area.height())
    };
    let point = |along: f32, across: f32| {
        if vertical {
            pos2(area.right() - across, area.top() + along)
        } else {
            pos2(area.left() + look.left + along, area.top() + across)
        }
    };
    let open_width = if vertical { 36.0 } else { 44.0 };
    let nut = 34.0 + open_width;
    let step = (length - nut) / 12.0;
    let row = span / 6.0;
    let shape = data.shapes.get(study.shape).or_else(|| data.shapes.first());
    let mut play = None;
    let pressed = ui.input(|input| input.pointer.primary_pressed());
    let center = |j: usize| {
        if j == 0 {
            nut - open_width / 2.0
        } else {
            nut + (j as f32 - 0.5) * step
        }
    };
    for (j, fret) in data.frets.iter().enumerate() {
        let x = nut + j as f32 * step;
        let stroke = if j == 0 && data.frets[1] == 1 {
            Stroke::new(3.0, theme::QUIET)
        } else {
            Stroke::new(1.0, theme::HAIR)
        };
        painter.line_segment([point(x, 0.0), point(x, span)], stroke);
        line(
            painter,
            point(center(j), span + 14.0),
            Align2::CENTER_CENTER,
            &fret.to_string(),
            &theme::label(15.0),
            theme::QUIET,
            if vertical { 30.0 } else { step },
        );
    }
    for (i, &open) in data.open.iter().enumerate() {
        let y = (i as f32 + 0.5) * row;
        let ink = theme::string_color(i as u8 + 1);
        let label = data.roots[open as usize % 12];
        line(
            painter,
            point(15.0, y),
            Align2::CENTER_CENTER,
            label,
            &theme::label(17.0),
            ink,
            30.0,
        );
        painter.line_segment(
            [point(nut, y), point(length, y)],
            Stroke::new(1.2 + 0.4 * i as f32, theme::at_rest(ink)),
        );
        if shape.is_some_and(|s| s.frets[i].is_none()) {
            line(
                painter,
                point(center(0), y),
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
            let at = point(center(j), y);
            let cell = if j == 0 { open_width } else { step };
            let size = if vertical {
                vec2(row, cell)
            } else {
                vec2(cell, row)
            };
            let hit = Rect::from_center_size(at, size);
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
            let r = (row.min(cell) * 0.38).min(17.0);
            let source = if learn.playing {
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
                None if learn.degrees => note.degree.to_owned(),
                None => note.name.clone(),
            };
            line(
                painter,
                at,
                Align2::CENTER_CENTER,
                &label,
                &theme::sounding((r * 1.2).clamp(12.0, 17.0)),
                theme::LOW,
                r * 2.0,
            );
        }
    }
    play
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
}
