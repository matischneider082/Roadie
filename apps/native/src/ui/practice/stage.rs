//! A beat grid above the playable strings. Both use the same placement and tuning.
use super::{input::Input, Button, Icon, Move, Run, LEVELS};
use crate::{
    studio::Studio,
    theme,
    ui::{
        frame::{note_name, note_names},
        widgets::{icon_button, line, Fretboard},
    },
};
use eframe::egui::{pos2, vec2, Align2, Key, Rect, Shape, Stroke, StrokeKind, Ui};
use rh_practice::{Chart, Settings, Song};
use std::sync::atomic::Ordering;

pub(super) fn play(
    ui: &Ui,
    studio: &mut Studio,
    song: &Song,
    artist: &str,
    s: &Settings,
    run: &mut Run,
    input: &mut Input,
) -> Move {
    let area = ui.max_rect();
    let top = area.with_max_y(area.top() + 64.0);
    let p = ui.painter();
    let paused = run.clock.paused.load(Ordering::Acquire);
    let time = run.clock.seconds(run.rate);
    if !paused {
        theme::keep_moving(ui.ctx());
        input.collect(ui, studio, run, time);
    }
    if time >= run.judge.chart.duration {
        return Move::Finish;
    }
    let progress = run.judge.advance(input.judgement_time(time));
    let chart = &run.judge.chart;
    let beat = chart.bar / f64::from(song.beats);
    if Button::new("Songs")
        .icon(Icon::ChevronLeft)
        .at(ui, top.with_max_x(top.left() + 120.0))
        .clicked()
    {
        return Move::Songs;
    }
    let pause = top.with_min_x(top.right() - 130.0);
    if Button::new(if paused { "Resume" } else { "Pause" })
        .font(theme::label(22.0))
        .at(ui, pause)
        .clicked()
        || ui.input(|i| i.key_pressed(Key::P))
    {
        run.clock.paused.store(!paused, Ordering::Release);
        if paused {
            input.begin();
        } else {
            input.release(studio);
        }
        ui.ctx().request_repaint();
        return Move::Stay;
    }
    let title = line(
        p,
        top.left_center() + vec2(160.0, 0.0),
        Align2::LEFT_CENTER,
        &song.name,
        &theme::medium(36.0),
        theme::IVORY,
        top.width() * 0.35,
    );
    line(
        p,
        title.right_center() + vec2(24.0, 0.0),
        Align2::LEFT_CENTER,
        artist,
        &theme::text(23.0),
        theme::QUIET,
        (top.right() - title.right() - 385.0).max(0.0),
    );
    line(
        p,
        pause.left_center() - vec2(30.0, 0.0),
        Align2::RIGHT_CENTER,
        &format!("{}   ·   {}%", LEVELS[s.level as usize], s.speed),
        &theme::label(20.0),
        theme::IVORY,
        200.0,
    );
    let y = top.bottom() + 8.0;
    let portion =
        ((time - chart.count_in) / (chart.duration - chart.count_in)).clamp(0.0, 1.0) as f32;
    p.line_segment(
        [pos2(area.left(), y), pos2(area.right(), y)],
        (6.0, theme::HAIR),
    );
    p.line_segment(
        [
            pos2(area.left(), y),
            pos2(area.left() + area.width() * portion, y),
        ],
        (6.0, theme::IVORY),
    );
    let tick = (time / beat).floor() as u32;
    let beats = u32::from(song.beats);
    let where_now = if time < chart.count_in {
        format!("Count in   {}", tick + 1)
    } else {
        format!(
            "{}.{}",
            s.first.saturating_add(tick / beats).saturating_sub(1),
            tick % beats + 1
        )
    };
    let row = area.with_min_y(y + 8.0).with_max_y(y + 74.0);
    let place = line(
        p,
        row.left_center(),
        Align2::LEFT_CENTER,
        &where_now,
        &theme::medium(36.0),
        theme::IVORY,
        240.0,
    );
    if paused {
        if Button::new("Change settings")
            .second()
            .at(ui, Rect::from_center_size(row.center(), vec2(210.0, 52.0)))
            .clicked()
        {
            return Move::Setup;
        }
    } else {
        let words = if input.warning.is_empty() {
            &progress.feedback
        } else {
            &input.warning
        };
        line(
            p,
            place.right_center() + vec2(28.0, 0.0),
            Align2::LEFT_CENTER,
            words,
            &theme::text(23.0),
            theme::CHOICE,
            (row.right() - place.right() - 324.0).max(0.0),
        );
    }
    line(
        p,
        row.right_center(),
        Align2::RIGHT_CENTER,
        &format!("{} in a row", progress.streak),
        &theme::label(26.0),
        theme::IVORY,
        260.0,
    );
    let split = area.top() + area.height() * 0.64;
    let highway = area
        .with_min_y(row.bottom() + 18.0)
        .with_max_y(split - 10.0);
    let tuning = studio.view().input.tuning.map(|k| {
        k.saturating_add_signed(studio.view().input.transpose)
            .min(127)
    });
    draw(ui, highway, chart, time, beat, &tuning, input.keys);
    let strip = area.with_min_y(split).with_max_y(split + 52.0);
    let neck = strip.with_max_x(strip.left() + 90.0);
    let keys = neck.translate(vec2(96.0, 0.0));
    if Button::new("Neck").open(!input.keys).at(ui, neck).clicked() {
        input.keys = false;
    }
    if Button::new("Keys").open(input.keys).at(ui, keys).clicked() {
        input.keys = true;
    }
    let index = chart.cues.partition_point(|cue| cue.time < time - 0.105);
    let upcoming = chart
        .cues
        .get(index)
        .map(|cue| cue.keys.clone())
        .unwrap_or_default();
    let surface = area
        .with_min_y(strip.bottom() + 8.0)
        .with_max_y(area.bottom() - 22.0);
    let frets = Fretboard::new(surface, surface.left() + 52.0).frets;
    let off_neck = upcoming
        .iter()
        .any(|key| rh_guitar::place_on_neck(*key, &tuning, 5).is_none_or(|(_, fret)| fret > frets));
    if input.keys && !input.microphone {
        let down = Rect::from_center_size(keys.right_center() + vec2(300.0, 0.0), vec2(48.0, 48.0));
        let up = down.translate(vec2(56.0, 0.0));
        if icon_button(Icon::Minus, "Lower octave")
            .enabled(input.bottom > 0)
            .at(ui, down)
            .clicked()
        {
            input.lower();
        }
        if icon_button(Icon::Plus, "Higher octave")
            .enabled(input.bottom < 115)
            .at(ui, up)
            .clicked()
        {
            input.raise();
        }
    }
    let label = if input.microphone {
        "Mic or line-in"
    } else if input.keys {
        "Z / X   Change octave"
    } else if s.level == 0 {
        "Tap any note or press Space"
    } else if off_neck {
        "Use Keys for notes off the neck"
    } else {
        "MIDI or touch"
    };
    p.circle_filled(keys.right_center() + vec2(26.0, 0.0), 5.0, theme::LAMP);
    line(
        p,
        keys.right_center() + vec2(42.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        &theme::text(20.0),
        theme::CHOICE,
        350.0,
    );
    let name = upcoming
        .iter()
        .take(8)
        .map(|k| note_name(*k))
        .collect::<Vec<_>>()
        .join("  ");
    line(
        p,
        strip.right_center(),
        Align2::RIGHT_CENTER,
        &name,
        &theme::medium(31.0),
        theme::IVORY,
        strip.width() * 0.42,
    );
    input.surface(ui, surface, studio, run, time, &upcoming);
    Move::Stay
}

fn draw(ui: &Ui, rect: Rect, chart: &Chart, time: f64, beat: f64, tuning: &[u8; 6], keys: bool) {
    let painter = ui.painter();
    let field = rect.with_min_x(rect.left() + 52.0);
    let cursor = field.left() + field.width() * 0.21;
    let scale = field.width() / 16.0;
    let display = if theme::motion() {
        time
    } else {
        (time / beat).floor() * beat
    };
    let x = |t: f64| cursor + ((t - display) / beat) as f32 * scale;
    let y = |string: u8| field.top() + (f32::from(string) - 0.5) * field.height() / 6.0;
    let first = (display / beat).floor() as i32 - 4;
    let meter = (chart.bar / beat).round() as i32;
    for i in first..=first + 18 {
        let at = x(f64::from(i) * beat);
        if !(field.left()..=field.right()).contains(&at) {
            continue;
        }
        let colour = if i % meter == 0 {
            theme::ENGRAVED
        } else {
            theme::HAIR
        };
        painter.line_segment(
            [pos2(at, field.top()), pos2(at, field.bottom())],
            (1.0, colour),
        );
    }
    for string in 1..=6 {
        if chart.level == 0 && string != 3 {
            continue;
        }
        let color = if keys || chart.level == 0 {
            theme::ENGRAVED
        } else {
            theme::string_color(string)
        };
        painter.line_segment(
            [
                pos2(field.left(), y(string)),
                pos2(field.right(), y(string)),
            ],
            (1.4, color),
        );
        if !keys && chart.level != 0 {
            painter.text(
                pos2(rect.left() + 10.0, y(string)),
                Align2::LEFT_CENTER,
                note_names(tuning[usize::from(string) - 1]),
                theme::medium(19.0),
                color,
            );
        }
    }
    painter.line_segment(
        [
            pos2(cursor, field.top() - 2.0),
            pos2(cursor, field.bottom() + 4.0),
        ],
        (2.5, theme::IVORY),
    );
    painter.add(Shape::convex_polygon(
        vec![
            pos2(cursor - 8.0, field.top() - 18.0),
            pos2(cursor + 8.0, field.top() - 18.0),
            pos2(cursor, field.top() - 6.0),
        ],
        theme::IVORY,
        Stroke::NONE,
    ));
    let p = painter.with_clip_rect(field);
    let first = chart
        .cues
        .partition_point(|cue| cue.time < display - 4.0 * beat);
    for cue in chart.cues[first..]
        .iter()
        .take_while(|cue| cue.time <= display + 14.0 * beat)
    {
        let active = (cue.time - time).abs() <= 0.13_f64.min(beat * 0.45);
        for i in 0..cue.keys.len().max(1) {
            let (row, label, color) = match cue.keys.get(i) {
                None => (3, "•".to_string(), theme::IVORY),
                Some(&key) => match rh_guitar::place_on_neck(key, tuning, 5) {
                    Some((string, fret)) if !keys => {
                        (string, fret.to_string(), theme::string_color(string))
                    }
                    _ => (6 - (key % 12) / 2, note_name(key), theme::CHOICE),
                },
            };
            let mid = pos2(x(cue.time), y(row));
            let size = vec2((scale * 0.82).min(58.0), (field.height() / 8.0).min(29.0));
            let chip = Rect::from_center_size(mid, size);
            let fill = if cue.time < time && !active {
                theme::mix(color, theme::LOW, 0.58)
            } else {
                color
            };
            p.rect_filled(chip, 14, fill);
            if active {
                p.rect_stroke(
                    chip.expand(3.0),
                    17,
                    (2.0, theme::IVORY),
                    StrokeKind::Outside,
                );
            }
            p.text(
                mid,
                Align2::CENTER_CENTER,
                label,
                theme::medium(size.y.min(19.0)),
                theme::NECK,
            );
        }
    }
}
