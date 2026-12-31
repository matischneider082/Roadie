//! The first line: the song, the transport, where it is, the tools, and how loud everything is.

use super::{meter, popups::Popup, pulse, RecordHow, Shell};
use crate::{
    studio::Studio,
    theme::{self, size, Measures},
    ui::{
        keys::{toggle_click, toggle_cycle},
        mix::level,
        state::{OpenSheet, UiState},
        widgets::{
            focus_ring, icon_button, in_words, line, line_width, long_pressed,
            paint::{halo, touched},
            square, Button, Fader, Icon,
        },
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, FontId, Pos2, Rect, Response, Sense, Stroke, Ui,
    WidgetInfo,
};
use rh_model::{Action, TransportState};

/// Where everything in the first line goes. What can be touched never overlaps and is at least 48 pixels wide, the
/// transport 64.
struct Bar {
    look: &'static Measures,
    song: Rect,
    rewind: Rect,
    play: Rect,
    record: Rect,
    /// The arrow beside it.
    how: Rect,
    /// The left end of the word.
    capture: Pos2,
    /// Bar and beat begin here, and there is so much room for them.
    place: Pos2,
    place_room: f32,
    tempo: Rect,
    cycle: Pos2,
    click: Pos2,
    undo: Rect,
    redo: Rect,
    /// The meter and the volume under it.
    master: Rect,
}

/// Around a word that can be touched, on each side.
const AIR: f32 = 10.0;
/// Between a lamp and its word.
const LAMP: f32 = 13.0;
/// From the end of the song's place to the middle of rewind.
const SONG_END: f32 = 40.0;

impl Bar {
    /// `name` is how wide the name of the song is. A long one moves the transport to the right, as far as there is
    /// room before Cycle.
    fn new(width: f32, name: f32) -> Self {
        Self::at(width, name, theme::measures_at(width).first_line)
    }

    fn at(width: f32, name: f32, y: f32) -> Self {
        let look = theme::measures_at(width);
        // The tools and the volume keep to the right part of the window.
        let more = look.column(width) - look.column(if look.wide { 1536.0 } else { 1180.0 });
        let x = if look.wide {
            [246.0, 318.0, 390.0, 480.0, 580.0, 718.0]
        } else {
            [184.0, 250.0, 316.0, 406.0, 492.0, 612.0]
        };
        let right = if look.wide {
            [936.0, 1022.0, 1108.0, 1160.0, 1288.0].map(|x| x + more)
        } else {
            // In the narrowest windows the volume gives way.
            [716.0, 795.0, 870.0, 918.0, 985.0].map(|x| x + more.max(0.0))
        };
        let wanted = (name + 1.0).ceil() - (x[0] - SONG_END - 4.0 - look.left);
        let free = right[0] - LAMP - 8.0 - SONG_END / 2.0 - (x[5] + 80.0);
        let x = x.map(|x| x + wanted.min(free).max(0.0));
        let around = |x: f32| square(pos2(x, y), size::TRANSPORT);
        let tool = |x: f32| Rect::from_center_size(pos2(x, y), vec2(size::TOUCH, 64.0));
        let record = around(x[2]);
        let how = record.right()..=record.right() + size::TOUCH;
        let tempo = Rect::from_x_y_ranges(x[5] - AIR..=x[5] + 80.0, y - 32.0..=y + 32.0);
        Self {
            look,
            song: Rect::from_min_max(
                pos2(look.left - AIR - 4.0, y - 32.0),
                pos2(x[0] - SONG_END, y + 32.0),
            ),
            rewind: around(x[0]),
            play: around(x[1]),
            record,
            how: Rect::from_x_y_ranges(how, record.y_range()),
            capture: pos2(x[3], y),
            place: pos2(x[4], y),
            place_room: tempo.left() - x[4] - 4.0,
            tempo,
            cycle: pos2(right[0], y),
            click: pos2(right[1], y),
            undo: tool(right[2]),
            redo: tool(right[3]),
            master: Rect::from_min_max(
                // Long enough to be set, in the narrowest of the wide windows as well.
                pos2(right[4].min(width - look.right - 156.0), y - 32.0),
                pos2(width - look.right, y + 32.0),
            ),
        }
    }

    /// What can be touched of a switch: its lamp and its word.
    fn switch(word: Pos2, wide: f32) -> Rect {
        const AIR: f32 = 8.0;
        let across = word.x - LAMP - AIR..=word.x + wide + AIR;
        Rect::from_x_y_ranges(across, word.y - 32.0..=word.y + 32.0)
    }
}

impl Shell {
    pub fn top_line(
        &mut self,
        ui: &mut Ui,
        studio: &mut Studio,
        state: &mut UiState,
        popup: &mut Option<Popup>,
    ) {
        let width = ui.ctx().content_rect().width();
        let name = &studio.view().project.name;
        let name = line_width(ui.painter(), name, &song_font(theme::measures_at(width)));
        let bar = if studio.workspace().transport_bottom {
            Bar::at(width, name, ui.ctx().content_rect().bottom() - 36.0)
        } else {
            Bar::new(width, name)
        };
        self.anchors.record = bar.record;
        self.anchors.tempo = bar.tempo;
        if song_button(ui, &bar, studio).clicked() {
            state.sheet = Some(OpenSheet::Songs);
        }
        transport(ui, &bar, studio, popup);
        place(ui, &bar, studio);
        if tempo_button(ui, &bar, studio).clicked() {
            *popup = Some(Popup::Tempo);
        }
        self.anchors.click = tools(ui, &bar, studio, popup);
        self.main_volume(ui, &bar, studio);
        if studio.status().state == TransportState::Recording {
            // To be seen from the corner of an eye, wherever one looks.
            let window = ui.ctx().content_rect();
            let edge = window.with_max_y(window.top() + 3.0);
            ui.painter().rect_filled(edge, 0, theme::RECORD);
        }
    }

    fn main_volume(&mut self, ui: &Ui, bar: &Bar, studio: &mut Studio) {
        let across = bar.master.x_range();
        let y = bar.play.center().y;
        let mut volume = studio.view().project.master_volume;
        // The finger may use the meter as well.
        let middle = pos2(bar.master.center().x, y + 8.0);
        let rect = Rect::from_center_size(middle, vec2(across.span() + 5.0, size::TOUCH));
        let drag = Fader::horizontal("Main volume")
            .neutral(0.8)
            .words(level::fader_words)
            .travel_px(260.0)
            .at(ui, rect, &mut volume);
        if drag.changed {
            studio.dispatch(Action::SetMaster { volume });
        }
        if drag.ended {
            studio.dispatch(Action::EndGesture);
        }
        let levels = self.master.follow(ui, studio.status().master_peak);
        for (level, y) in levels.into_iter().zip([y - 16.0, y - 11.0]) {
            meter::paint_across(ui.painter(), across, y, level);
        }
    }
}

fn song_font(look: &Measures) -> FontId {
    theme::medium(if look.wide { 20.0 } else { 18.0 })
}

fn song_button(ui: &Ui, bar: &Bar, studio: &Studio) -> Response {
    let saved = match (studio.song_path(), studio.has_unsaved_changes()) {
        (None, _) => "Not saved yet",
        (Some(_), true) => "Unsaved changes",
        (Some(_), false) => "Saved",
    };
    let name = studio.view().project.name.as_str();
    let response = ui.interact(bar.song, ui.unique_id().with("Song"), Sense::click());
    response.widget_info(|| {
        let words = format!("Song: {name}, {saved}");
        WidgetInfo::labeled(Role::Button, true, words)
    });
    touched(ui, bar.song, &response);
    if response.has_focus() {
        focus_ring(ui, bar.song);
    }
    let (painter, left) = (ui.painter(), Align2::LEFT_CENTER);
    let (x, y) = (bar.look.left, bar.play.center().y);
    let room = bar.song.right() - x - 4.0;
    let font = song_font(bar.look);
    line(
        painter,
        pos2(x, y - 10.0),
        left,
        name,
        &font,
        theme::IVORY,
        room,
    );
    let font = theme::text(size::SMALL);
    line(
        painter,
        pos2(x, y + 13.0),
        left,
        saved,
        &font,
        theme::QUIET,
        room,
    );
    response
}

fn transport(ui: &Ui, bar: &Bar, studio: &mut Studio, popup: &mut Option<Popup>) {
    let running = studio.status().state;
    let rolling = running != TransportState::Stopped;
    let rewind = icon_button(Icon::Rewind, "Rewind").icon_size(25.0);
    if rewind.at(ui, bar.rewind).clicked() {
        studio.dispatch(Action::Rewind);
    }
    let (icon, name) = if rolling {
        (Icon::Stop, "Stop")
    } else {
        (Icon::Play, "Play")
    };
    let play = icon_button(icon, name).icon_size(48.6).tag("transport");
    let play = if rolling {
        halo(ui.painter(), bar.play.center(), 24.0, 0.6);
        play.ink(theme::LAMP)
    } else {
        play
    };
    if play.at(ui, bar.play).clicked() {
        studio.dispatch(Action::PlayStop);
    }
    let record = record_button(ui, bar.record, running);
    let how = how_button(ui, bar.how).clicked();
    if how || long_pressed(ui, &record) || record.secondary_clicked() {
        *popup = Some(Popup::Record);
    } else if record.clicked() && popup.is_none() {
        let record = RecordHow::of(studio).action();
        studio.dispatch(record);
    }
    let capture = Button::new("Capture").enabled(studio.view().can_capture);
    let wide = line_width(ui.painter(), "Capture", &theme::label(size::LABEL));
    let across = bar.capture.x - AIR..=bar.capture.x + wide + AIR;
    let y = bar.capture.y;
    let around = Rect::from_x_y_ranges(across, y - 32.0..=y + 32.0);
    if capture.at(ui, around).clicked() {
        studio.dispatch(Action::Capture);
    }
}

fn record_button(ui: &Ui, rect: Rect, state: TransportState) -> Response {
    let response = ui.interact(rect, ui.unique_id().with("record"), Sense::click());
    let on = state == TransportState::Recording;
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, "Record"));
    touched(ui, rect, &response);
    let painter = ui.painter();
    painter.circle_filled(rect.center(), 12.5, theme::RECORD);
    let ring = match state {
        TransportState::Recording => 1.0,
        // Not yet, but soon.
        TransportState::CountIn | TransportState::Waiting => 0.25 + 0.75 * pulse(ui),
        _ => 0.0,
    };
    if ring > 0.0 {
        let line = Stroke::new(2.0, theme::RECORD.gamma_multiply(ring));
        painter.circle_stroke(rect.center(), 18.5, line);
    }
    if response.has_focus() {
        focus_ring(ui, rect);
    }
    response
}

/// The arrow beside Record. Holding Record opens the same menu.
fn how_button(ui: &Ui, rect: Rect) -> Response {
    const HOW: &str = "How recording starts";
    let response = ui.interact(rect, ui.unique_id().with("how"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, HOW));
    touched(ui, rect, &response);
    // Nearer to Record than to the word after it.
    let at = pos2(rect.left() + 16.0, rect.center().y);
    Icon::ChevronDown.paint(ui.painter(), square(at, 18.0), theme::QUIET);
    if response.has_focus() {
        focus_ring(ui, rect);
    }
    in_words(&response, HOW);
    response
}

/// Bar and beat.
fn place(ui: &Ui, bar: &Bar, studio: &Studio) {
    let status = studio.status();
    let sig = studio.view().project.time_sig;
    let tick = status.tick.max(0.0) as i64;
    let (now, beat) = (
        tick / sig.bar_ticks() + 1,
        tick % sig.bar_ticks() / sig.beat_ticks() + 1,
    );
    let ink = match status.state {
        TransportState::Recording => theme::RECORD,
        _ => theme::IVORY,
    };
    let painter = ui.painter();
    // Sized by the number of digits only, so that it holds still while the song runs.
    let words = format!("{now}.{beat}");
    let sizes = [bar.look.place, 46.0, 40.0, 34.0].into_iter();
    let fonts = sizes.filter(|s| *s <= bar.look.place).map(theme::label);
    let fits = |font: &_| theme::tabular_width(painter, &words, font) <= bar.place_room;
    let font = fonts.into_iter().find(fits).unwrap_or(theme::label(28.0));
    theme::tabular(painter, bar.place, Align2::LEFT_CENTER, &words, font, ink);
}

/// Tempo and time signature, one place to touch.
fn tempo_button(ui: &Ui, bar: &Bar, studio: &Studio) -> Response {
    let project = &studio.view().project;
    let sig = project.time_sig;
    let number = tempo_words(project.tempo);
    let response = ui.interact(bar.tempo, ui.unique_id().with("tempo"), Sense::click());
    response.widget_info(|| {
        let words = format!("Tempo {number}, {}/{}", sig.num, sig.den);
        WidgetInfo::labeled(Role::Button, true, words)
    });
    touched(ui, bar.tempo, &response);
    if response.has_focus() {
        focus_ring(ui, bar.tempo);
    }
    let (painter, left) = (ui.painter(), Align2::LEFT_CENTER);
    let (x, y) = (bar.tempo.left() + AIR, bar.play.center().y);
    let at = pos2(x, y - 10.0);
    let said = line(
        painter,
        at,
        left,
        &number,
        &theme::label(20.0),
        theme::IVORY,
        80.0,
    );
    // On the same baseline.
    let at = pos2(said.right() + 5.0, y - 8.25);
    let font = theme::label(size::SMALL);
    line(painter, at, left, "bpm", &font, theme::QUIET, 40.0);
    let at = pos2(x, y + 12.0);
    let signature = format!("{}/{}", sig.num, sig.den);
    let font = theme::label(size::DENSE);
    line(painter, at, left, &signature, &font, theme::QUIET, 80.0);
    response
}

pub fn tempo_words(bpm: f32) -> String {
    let text = format!("{bpm:.1}");
    text.strip_suffix(".0").unwrap_or(&text).to_string()
}

/// Cycle, Click, Undo and Redo. Returns where Click is, for what opens there.
fn tools(ui: &Ui, bar: &Bar, studio: &mut Studio, popup: &mut Option<Popup>) -> Rect {
    let view = studio.view();
    let (cycle, metronome) = (view.project.cycle, view.project.metronome);
    let (can_undo, can_redo) = (view.can_undo, view.can_redo);
    let wide = |word: &str| line_width(ui.painter(), word, &theme::label(size::LABEL));
    let place = Bar::switch(bar.cycle, wide("Cycle"));
    let button = Button::new("Cycle").lamp(cycle.on);
    if button.at(ui, place).clicked() {
        studio.dispatch(toggle_cycle(cycle));
    }
    let place = Bar::switch(bar.click, wide("Click"));
    let click = Button::new("Click").lamp(metronome.on).at(ui, place);
    if long_pressed(ui, &click) || click.secondary_clicked() {
        *popup = Some(Popup::Click);
    } else if click.clicked() && popup.is_none() {
        studio.dispatch(toggle_click(metronome));
    }
    for (rect, icon, name, enabled, action) in [
        (bar.undo, Icon::Undo, "Undo", can_undo, Action::Undo),
        (bar.redo, Icon::Redo, "Redo", can_redo, Action::Redo),
    ] {
        if icon_button(icon, name)
            .enabled(enabled)
            .at(ui, rect)
            .clicked()
        {
            studio.dispatch(action);
        }
    }
    place
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{tests::Stage, widgets::by_keyboard::Room};
    use eframe::egui::{Key, Rangef};

    #[test]
    fn the_volume_and_the_arrow_beside_record_say_what_they_are() {
        let mut room = Room::new(Stage::new("top bar"), |ui, s| {
            s.ui.show(ui, s.studio.as_mut().unwrap());
        });
        assert_eq!(room.values("Main volume"), ["0 dB"]);
        let how = "How recording starts";
        assert_eq!(room.inks(how).len(), 0);
        while room.focused() != how {
            room.key(Key::Tab);
        }
        room.rest(2);
        assert_eq!(room.inks(how).len(), 1);
    }

    #[test]
    fn the_first_line_fits_at_every_width() {
        // Of the words, in the font that is used.
        const CAPTURE: f32 = 57.0;
        const CYCLE: f32 = 41.0;
        const CLICK: f32 = 36.0;
        let widths = [
            1140.0, 1180.0, 1280.0, 1366.0, 1400.0, 1488.0, 1536.0, 1920.0,
        ];
        // The name of the song, from short to far too long.
        let all = widths.map(|width| [60.0, 180.0, 900.0].map(|name| (width, name)));
        for (width, name) in all.into_iter().flatten() {
            let bar = Bar::new(width, name);
            let capture = bar.capture.x - AIR..=bar.capture.x + CAPTURE + AIR;
            let row = [
                bar.song.x_range(),
                bar.rewind.x_range(),
                bar.play.x_range(),
                bar.record.x_range(),
                bar.how.x_range(),
                (*capture.start()..=*capture.end()).into(),
                Rangef::new(bar.place.x, bar.place.x + bar.place_room),
                bar.tempo.x_range(),
                Bar::switch(bar.cycle, CYCLE).x_range(),
                Bar::switch(bar.click, CLICK).x_range(),
                bar.undo.x_range(),
                bar.redo.x_range(),
                bar.master.x_range().expand(3.0),
            ];
            for (i, pair) in row.windows(2).enumerate() {
                assert!(pair[1].min >= pair[0].max, "{width}: {i} {pair:?}");
            }
            for part in &row {
                assert!(part.span() >= size::TOUCH, "{width}: {part:?}");
            }
            assert!(bar.master.right() <= width - bar.look.right + 0.1);
            assert!(bar.master.width() >= 150.0, "{width}: {:?}", bar.master);
            // Bar 128, beat 4.
            let least = if bar.look.wide { 124.0 } else { 106.0 };
            assert!(bar.place_room >= least, "{width}: {}", bar.place_room);
        }
    }

    #[test]
    fn a_long_name_of_the_song_takes_the_room_that_is_free() {
        let room = |bar: &Bar| bar.song.right() - bar.look.left - 4.0;
        for width in [1180.0, 1536.0, 1920.0] {
            let (short, long) = (Bar::new(width, 90.0), Bar::new(width, 900.0));
            let usual = if short.look.wide { 246.0 } else { 184.0 };
            assert_eq!(short.rewind.center().x, usual, "it stays where it is");
            assert!(room(&long) >= room(&short));
            assert_eq!(long.cycle, short.cycle);
        }
        let bar = Bar::new(1536.0, 240.0);
        assert!(room(&bar) >= 240.0, "{}", room(&bar));
    }

    #[test]
    fn tempo_is_written_without_needless_decimals() {
        assert_eq!(tempo_words(86.0), "86");
        assert_eq!(tempo_words(128.5), "128.5");
    }
}
