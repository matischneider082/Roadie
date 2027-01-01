//! Play a song the way a player meets it: with fingers, mouse and keys, and found by what a screen reader says.

use super::*;
use crate::ui::{tests::Stage, typing::pretend as desk, widgets::by_keyboard::walk, OpenSheet};
use eframe::egui::{
    accesskit::Role, style::ScrollAnimation, Color32, Modifiers, MouseWheelSource, MouseWheelUnit,
    RawInput, Shape, Vec2,
};
use rh_model::Template;
use std::sync::atomic::Ordering;

const SMALLEST: Vec2 = Vec2::new(1140.0, 660.0);

/// The page as it opens from the song sheet, with this song open in Arrange.
fn page(name: &str, template: Template) -> Stage {
    let mut stage = Stage::new(name);
    stage.screen = SMALLEST;
    stage.studio().new_song(template);
    stage.ui.state.sheet = Some(OpenSheet::Songs);
    stage.rest(4);
    stage.tap(Role::Button, "Play a song");
    stage
}

/// One of the pictures of the page, with the example in it.
pub(super) fn at(name: &str, state: &str) -> Stage {
    let mut stage = Stage::new(name);
    stage.screen = SMALLEST;
    stage.studio().new_song(Template::SlowSoul);
    stage.rest(2);
    let Stage { ui, studio, .. } = &mut stage;
    ui.picture_practice(studio.as_mut().unwrap(), state);
    stage.rest(3);
    stage
}

pub(super) fn practice(stage: &mut Stage) -> &mut Practice {
    stage.ui.practice.as_mut().expect("the page is open")
}

fn bars(stage: &mut Stage) -> (u32, u32) {
    let s = practice(stage).settings;
    (s.first, s.last)
}

/// Until the worker has read a song or made its sound.
pub(super) fn settle(stage: &mut Stage) {
    let start = std::time::Instant::now();
    while practice(stage).loading.is_some() {
        let late = start.elapsed() > Duration::from_secs(60);
        assert!(!late, "worker took too long");
        std::thread::sleep(Duration::from_millis(5));
        stage.rest(1);
    }
    stage.rest(2);
}

/// From the set-up into the run.
pub(super) fn start(stage: &mut Stage) {
    stage.tap(Role::Button, "Start playing");
    settle(stage);
}

#[test]
fn bars_are_chosen_with_one_drag() {
    let mut stage = at("bars-drag", "setup");
    let strip = stage.find(Role::Group, "Bars");
    let bar = |n: f32| strip.lerp_inside(Vec2::new((n - 0.5) / 8.0, 0.5));
    stage.press(1, bar(3.0));
    stage.drag(1, bar(4.0));
    stage.drag(1, bar(5.0));
    stage.lift(1, bar(5.0));
    stage.rest(2);
    assert_eq!(bars(&mut stage), (3, 5));
    // The other way round it is the same passage.
    stage.press(1, bar(7.0));
    stage.drag(1, bar(6.0));
    stage.drag(1, bar(2.0));
    stage.lift(1, bar(2.0));
    stage.rest(2);
    assert_eq!(bars(&mut stage), (2, 7));
    stage.tap(Role::Button, "Whole song");
    assert_eq!(bars(&mut stage), (1, 0));
}

#[test]
fn two_taps_choose_a_passage_and_the_third_begins_anew() {
    let mut stage = at("bars-taps", "setup");
    let strip = stage.find(Role::Group, "Bars");
    let bar = |n: f32| strip.lerp_inside(Vec2::new((n - 0.5) / 8.0, 0.5));
    stage.tap_at(bar(6.0));
    assert_eq!(bars(&mut stage), (6, 6));
    stage.tap_at(bar(3.0));
    assert_eq!(bars(&mut stage), (3, 6));
    stage.tap_at(bar(8.0));
    assert_eq!(bars(&mut stage), (8, 0), "the last bar is the end");
}

#[test]
fn a_bar_number_can_be_typed() {
    let mut stage = at("bars-typed", "setup");
    let mut write = |name: &str, words: &str| {
        stage.tap(Role::TextInput, name);
        stage.frame(vec![eframe::egui::Event::Text(words.into())]);
        stage.key(Modifiers::NONE, Key::Enter);
        bars(&mut stage)
    };
    assert_eq!(write("First bar", "4"), (4, 0));
    assert_eq!(write("Last bar", "6"), (4, 6));
    // A first bar behind the last one takes it along, and nothing is beyond the song.
    assert_eq!(write("First bar", "7"), (7, 7));
    assert_eq!(write("Last bar", "99"), (7, 0));
    assert_eq!(write("Last bar", "2"), (2, 2));
    assert_eq!(write("First bar", "nothing"), (2, 2));
}

#[test]
fn a_newcomer_can_play_the_example() {
    let mut stage = page("newcomer", Template::JustPlay);
    // The song in Arrange has no notes, which can be seen without tapping it.
    assert!(stage.has("Slow soul"), "{:?}", stage.controls);
    stage.tap(Role::Button, "Slow soul");
    settle(&mut stage);
    let song = practice(&mut stage).song.as_ref().unwrap();
    assert_eq!((song.name.as_str(), song.bars()), ("Slow soul", 8));
    start(&mut stage);
    assert!(practice(&mut stage).run.is_some());
    // It is a copy. The song in Arrange is as empty as before.
    let project = &stage.studio().view().project;
    assert!(project.tracks.iter().all(|track| track.regions.is_empty()));
}

#[test]
fn an_empty_song_says_so_before_it_is_tapped() {
    let mut stage = page("empty-song", Template::JustPlay);
    let name = stage.studio().view().project.name.clone();
    let row = stage.find(Role::Button, &name);
    stage.tap_at(row.center());
    assert!(practice(&mut stage).loading.is_none());
    assert!(practice(&mut stage).song.is_none());
}

#[test]
fn the_page_leads_to_its_guide() {
    let mut stage = page("guide", Template::JustPlay);
    stage.tap(Role::Link, "How this works");
    let mut stage = at("guide-setup", "setup");
    stage.tap(Role::Link, "How this works");
    let guide = "https://getroadie.cloud/guide/play-a-song/";
    assert_eq!(desk::pages(), [guide, guide]);
}

#[test]
fn every_part_is_listed_and_can_be_chosen() {
    let mut stage = at("parts", "setup");
    let names: Vec<String> = {
        let song = practice(&mut stage).song.as_ref().unwrap();
        song.parts.iter().map(|part| part.name.clone()).collect()
    };
    assert_eq!(names.len(), 3);
    for (i, name) in names.iter().enumerate() {
        stage.tap(Role::RadioButton, name);
        assert_eq!(practice(&mut stage).settings.part, i);
    }
}

#[test]
fn escape_pauses_and_nothing_is_lost() {
    let mut stage = at("escape", "setup");
    practice(&mut stage).settings.last = 2;
    start(&mut stage);
    assert!(!stage.has("Songs"), "a tap that ends the run unasked");
    stage.key(Modifiers::NONE, Key::Escape);
    let paused = |stage: &mut Stage| {
        let run = practice(stage)
            .run
            .as_ref()
            .expect("the run is still there");
        run.clock.paused.load(Ordering::Acquire)
    };
    assert!(paused(&mut stage));
    for name in [
        "Resume",
        "Change settings and start over",
        "Finish this run",
    ] {
        assert!(stage.has(name), "{name}");
    }
    // The keys have led here, so they go on from here.
    stage.key(Modifiers::NONE, Key::Enter);
    assert!(!paused(&mut stage));
    stage.key(Modifiers::NONE, Key::P);
    assert!(paused(&mut stage));
    stage.tap(Role::Button, "Change settings and start over");
    assert_eq!(bars(&mut stage), (1, 2));
    assert!(stage.has("Start playing"));
}

#[test]
fn the_space_bar_pauses_where_it_is_not_a_beat() {
    let mut stage = at("space", "setup");
    start(&mut stage);
    stage.key(Modifiers::NONE, Key::Space);
    assert!(stage.has("Resume"));
    stage.key(Modifiers::NONE, Key::Space);
    assert!(!stage.has("Resume"));
    stage.tap(Role::Button, "Pause");
    stage.tap(Role::Button, "Change settings and start over");
    stage.tap(Role::Button, "Rhythm");
    start(&mut stage);
    stage.key(Modifiers::NONE, Key::Space);
    assert!(!stage.has("Resume"), "here it is the beat");
}

#[test]
fn a_run_without_a_note_says_so_and_is_no_best() {
    let mut stage = at("silent", "setup");
    practice(&mut stage).settings.last = 1;
    start(&mut stage);
    play_on(&mut stage, 8.0);
    assert!(says(&stage, "Roadie heard no notes"));
    assert!(!says(&stage, "0%"));
    assert!(!stage.controls.iter().any(|c| c.1.starts_with("Practise")));
    let id = {
        let page = practice(&mut stage);
        let (song, s) = (page.song.as_ref().unwrap(), page.settings);
        format!(
            "{}:{}:{}:{}:{}:{}:{}:{}",
            song.id, s.part, s.level, s.speed, s.first, s.last, song.bpm, song.offset
        )
    };
    assert_eq!(stage.studio().practice_best(&id, 0, 0), (0, 0));
    stage.tap(Role::Button, "Song settings");
    assert!(stage.has("Start playing"));
}

#[test]
fn corrections_can_be_dropped_and_brought_back() {
    let mut stage = at("corrections", "recording");
    let changes = |stage: &mut Stage| {
        let page = practice(stage);
        let (song, original) = (page.song.as_ref(), page.original.as_ref());
        corrections::changes(song.unwrap(), original.unwrap())
    };
    assert_eq!(changes(&mut stage), None);
    assert!(!says(&stage, "Drop") && !says(&stage, "Bring back"));
    stage.tap(Role::Button, "Tempo, more");
    stage.tap(Role::Button, "Tempo, more");
    stage.tap(Role::Button, "First beat, more");
    let put_right = changes(&mut stage);
    assert!(put_right.is_some());
    into_sight(&mut stage, "Drop 2 corrections");
    stage.tap(Role::Button, "Drop 2 corrections");
    assert_eq!(changes(&mut stage), None);
    stage.tap(Role::Button, "Bring back 2 corrections");
    assert_eq!(changes(&mut stage), put_right);
    // Whoever puts something else right means that and not what was dropped.
    stage.tap(Role::Button, "Drop 2 corrections");
    practice(&mut stage).song.as_mut().unwrap().bpm += 5.0;
    stage.rest(2);
    assert!(stage.has("Drop 1 correction"), "{:?}", stage.controls);
    assert!(!says(&stage, "Bring back"));
}

/// Turn the wheel over the left column until this lies in it.
#[track_caller]
fn into_sight(stage: &mut Stage, name: &str) {
    for _ in 0..60 {
        let bottom = stage.find(Role::Heading, "Bars").top();
        let here = stage.controls.iter().find(|c| c.1 == name);
        if here.is_some_and(|c| c.2.bottom() < bottom) {
            return;
        }
        turn(stage, Vec2::new(300.0, 300.0), -60.0);
    }
    panic!("{name} never came into sight: {:?}", stage.controls);
}

/// Turn the wheel here.
pub(in crate::ui) fn turn(stage: &mut Stage, at: Vec2, by: f32) {
    use eframe::egui::Event::{MouseWheel, PointerMoved};
    stage.frame(vec![
        PointerMoved(at.to_pos2()),
        MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: Vec2::new(0.0, by),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        },
    ]);
    stage.rest(20);
    // Otherwise the next finger would seem to come from there.
    stage.frame(vec![Event::PointerGone]);
}

#[test]
fn what_was_chosen_is_there_the_next_time() {
    let mut stage = page("remembered", Template::SlowSoul);
    stage.tap(Role::Button, "Slow soul");
    stage.tap(Role::RadioButton, "Soft Shoe Brushes");
    stage.tap(Role::Button, "Groove");
    stage.tap(Role::Button, "Speed, less");
    stage.tap(Role::Button, "Repeat these bars");
    stage.tap(Role::Button, "Computer keyboard");
    let chosen = |stage: &mut Stage| {
        let page = practice(stage);
        (page.settings, page.repeat, page.input.way)
    };
    let before = chosen(&mut stage);
    assert_eq!((before.0.part, before.0.level, before.0.speed), (2, 2, 95));
    assert!(before.1 && before.2 == Way::Typing);
    // Another song has its own part, level and speed, and the way to play stays.
    stage.tap(Role::Button, "Songs");
    let mut other = practice(&mut stage).song.clone();
    assert!(other.is_none());
    stage.tap(Role::Button, "Slow soul");
    assert_eq!(chosen(&mut stage), before);
    other = practice(&mut stage).song.clone();
    // Away from the page altogether and back.
    stage.tap(Role::Button, "Songs");
    stage.tap(Role::Button, "Back");
    assert!(stage.ui.practice.is_none());
    stage.ui.state.sheet = Some(OpenSheet::Songs);
    stage.rest(4);
    stage.tap(Role::Button, "Play a song");
    stage.tap(Role::Button, "Slow soul");
    assert_eq!(chosen(&mut stage), before);
    let ctx = stage.ctx.clone();
    let mut other = other.unwrap();
    other.id = "another song".into();
    let Stage { ui, studio, .. } = &mut stage;
    let (page, studio) = (ui.practice.as_mut().unwrap(), studio.as_ref().unwrap());
    page.take_up(other, String::new(), &ctx, studio);
    let now = chosen(&mut stage);
    assert_eq!((now.0.part, now.0.level, now.0.speed), (0, 1, 100));
    assert_eq!((now.1, now.2), (false, Way::Typing));
}

#[test]
fn the_microphone_says_which_levels_it_takes_away_and_gives_them_back() {
    let mut stage = at("levels", "setup");
    stage.tap(Role::Button, "Full part");
    assert_eq!(practice(&mut stage).settings.level, 3);
    stage.tap(Role::Button, "Microphone or line input");
    let why = "The microphone follows one note at a time, so Groove and Full part need MIDI.";
    let is_said = |stage: &Stage| {
        let mut said = stage.controls.iter().filter(|c| c.0 == Role::Label);
        said.any(|c| c.1.contains(why))
    };
    assert!(is_said(&stage), "{:?}", stage.controls);
    let turn = |stage: &mut Stage| {
        let page = practice(stage);
        playable(page.settings, page.song.as_ref().unwrap(), page.input.way).level
    };
    assert_eq!(turn(&mut stage), 1);
    let groove = stage.find(Role::Button, "Groove").center();
    stage.tap_at(groove);
    assert_eq!(turn(&mut stage), 1, "it cannot be chosen now");
    stage.tap(Role::Button, "MIDI or touch");
    assert!(!is_said(&stage));
    assert_eq!(turn(&mut stage), 3, "what was chosen was not forgotten");
}

#[test]
fn the_system_is_asked_once_for_its_inputs() {
    let mut stage = at("inputs", "microphone");
    let begun = Instant::now();
    // Whether it has any or not.
    while practice(&mut stage).input.is_looking() {
        assert!(begun.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(5));
        stage.rest(1);
    }
    for _ in 0..5 {
        stage.rest(1);
        assert!(!practice(&mut stage).input.is_looking());
    }
}

#[test]
fn escape_takes_back_what_was_typed_and_stays() {
    let mut stage = at("typed-back", "setup");
    stage.tap(Role::TextInput, "First bar");
    stage.frame(vec![Event::Text("5".into())]);
    stage.key(Modifiers::NONE, Key::Escape);
    assert_eq!(bars(&mut stage), (1, 0));
    assert!(stage.has("Start playing"), "the page is still there");
    stage.key(Modifiers::NONE, Key::Escape);
    assert!(stage.has("Your own file"), "now it leads back");
}

#[test]
fn everything_begins_at_the_same_edge() {
    for (screen, edge) in [(SMALLEST, 36.0), (Vec2::new(1536.0, 864.0), 48.0)] {
        for (state, left) in [
            ("chooser", vec!["Ready to play"]),
            ("setup", vec!["Part", "Bars"]),
            ("recording", vec!["Put right what was misheard", "Bars"]),
            ("playing", vec!["Slow soul"]),
        ] {
            let mut stage = at(&format!("edges-{state}-{edge}"), state);
            stage.screen = screen;
            stage.rest(3);
            for name in left {
                let at = stage.find(Role::Heading, name).left();
                assert!((at - edge).abs() < 1.5, "{state}: {name} at {at}");
            }
            let right = match state {
                "chooser" => vec!["Your own file", "Bring your own copy"],
                "playing" => vec![],
                _ => vec!["Difficulty", "Play with"],
            };
            let places = right.iter().map(|name| stage.find(Role::Heading, name));
            let places: Vec<f32> = places.map(|at| at.left()).collect();
            assert!(places.windows(2).all(|two| two[0] == two[1]), "{places:?}");
        }
    }
}

#[test]
fn nothing_scrolls_in_the_smallest_window_without_a_microphone() {
    let mut stage = at("scrolls", "setup");
    let before = stage.controls.clone();
    for x in [300.0, 850.0] {
        turn(&mut stage, Vec2::new(x, 250.0), -200.0);
        assert_eq!(stage.controls, before);
    }
}

#[test]
fn the_keys_lead_through_every_page() {
    for state in [
        "chooser",
        "setup",
        "microphone",
        "recording",
        "playing",
        "keys",
        "paused",
        "interrupted",
        "results",
        "silent",
    ] {
        let mut stage = at(&format!("walk-{state}"), state);
        if state == "playing" || state == "keys" {
            // Otherwise the song would be over before every control had its turn.
            let page = practice(&mut stage);
            page.run.as_mut().unwrap().pause(String::new());
        }
        // The walk does not wait until a column has come to rest.
        let jump = ScrollAnimation::none();
        stage
            .ctx
            .all_styles_mut(|style| style.scroll_animation = jump);
        let stops = walk(&mut stage);
        assert!(stops.len() > 1, "{state}");
        for stop in stops {
            assert!(!stop.name.is_empty(), "{state}: silent at {:?}", stop.rect);
            let seen = stop.seen.expand(1.0);
            assert!(
                seen.contains_rect(stop.rect),
                "{state}: {} is at {:?}, seen {:?}",
                stop.name,
                stop.rect,
                stop.seen
            );
        }
    }
}

#[test]
fn the_keys_lead_backwards_to_the_end_of_a_column() {
    let mut stage = at("backwards", "recording");
    let (name, end) = ("Remove this note", stage.find(Role::Heading, "Bars").top());
    assert!(
        stage.find(Role::Button, name).top() > end,
        "it begins out of sight"
    );
    for _ in 0..40 {
        stage.key(Modifiers::SHIFT, Key::Tab);
        stage.rest(30);
        let focused = stage.ctx.memory(|m| m.focused());
        let place = focused.and_then(|id| Some(stage.ctx.read_response(id)?.rect));
        let button = stage.find(Role::Button, name);
        if place == Some(button) {
            return assert!(button.bottom() < end, "{button:?} {end}");
        }
    }
    panic!("the keys never came to it");
}

#[test]
fn a_row_that_asks_for_a_file_says_so_before_it_is_tapped() {
    let mut stage = at("asks", "chooser");
    let mut rows = stage.controls.clone();
    rows.retain(|c| c.0 == Role::Button && c.1 != "Back");
    let texts = texts(&painted(&mut stage));
    let asks = |row: &Rect| {
        let mut words = texts.iter().filter(|text| text.words == "Choose a file");
        words.any(|text| row.contains(text.place.center()))
    };
    let (ask, play): (Vec<_>, Vec<_>) = rows.iter().partition(|row| asks(&row.2));
    let play: Vec<_> = play.iter().map(|row| row.1.as_str()).collect();
    assert_eq!(play, ["Slow soul"], "it plays without any file");
    assert_eq!(ask.len(), 1 + TITLES.len());
}

#[test]
fn a_bar_of_a_recording_can_be_heard_with_its_beat_and_with_its_notes() {
    let sounds = |stage: &mut Stage| {
        let (mut left, mut right) = ([0.0; 4096], [0.0; 4096]);
        stage.end.render(&mut stage.rig, &mut left, &mut right);
        left.iter().any(|sample| *sample != 0.0)
    };
    let hear = |stage: &mut Stage, name: &str| {
        stage.tap(Role::Button, name);
        assert!(stage.has("Stop"), "{name}");
        let begun = Instant::now();
        while !sounds(stage) {
            assert!(begun.elapsed() < Duration::from_secs(60), "{name}");
            std::thread::sleep(Duration::from_millis(5));
            stage.rest(1);
        }
    };
    let mut stage = at("by-ear", "recording");
    assert!(!sounds(&mut stage));
    for name in ["Hear the beat", "Hear the notes"] {
        hear(&mut stage, name);
        // It ends by itself, for there is only one bar of it.
        play_on(&mut stage, 5.0);
        assert!(!stage.has("Stop") && stage.has(name), "{name}");
        assert!(!sounds(&mut stage), "{name}");
    }
    hear(&mut stage, "Hear the beat");
    stage.tap(Role::Button, "Stop");
    assert!(!stage.has("Stop") && !sounds(&mut stage));
    // Nor does it go on behind the page.
    hear(&mut stage, "Hear the notes");
    stage.tap(Role::Button, "Songs");
    assert!(!sounds(&mut stage));
}

#[test]
fn the_ground_is_that_of_the_whole_app() {
    let ground = |stage: &mut Stage| {
        let is_mesh = |shape: &Shape| matches!(shape, Shape::Mesh(_));
        painted(stage).into_iter().find(is_mesh)
    };
    let mut app = Stage::new("ground");
    app.screen = SMALLEST;
    app.rest(2);
    let everywhere = ground(&mut app);
    assert!(everywhere.is_some());
    for state in ["chooser", "setup", "playing", "paused", "results"] {
        let here = ground(&mut at(&format!("ground-{state}"), state));
        assert!(here == everywhere, "{state}");
    }
}

/// Whether a screen reader meets something that begins like this.
#[track_caller]
pub(super) fn says(stage: &Stage, words: &str) -> bool {
    stage.controls.iter().any(|c| c.1.starts_with(words))
}

/// Let so much of the guide sound, without drawing every picture of it.
pub(super) fn play_on(stage: &mut Stage, seconds: f64) {
    let (mut left, mut right) = ([0.0; 4096], [0.0; 4096]);
    for _ in 0..(seconds * 48_000.0 / 4096.0).ceil() as usize {
        stage.end.render(&mut stage.rig, &mut left, &mut right);
    }
    stage.rest(3);
}

/// Words as they are painted.
pub(in crate::ui) struct Text {
    pub words: String,
    pub ink: Color32,
    pub place: Rect,
    /// They end in "…", because there was no room for all of them.
    pub cut: bool,
}

/// Everything in the next picture, one thing after the other.
pub(in crate::ui) fn painted(stage: &mut Stage) -> Vec<Shape> {
    fn flat(shape: Shape, all: &mut Vec<Shape>) {
        match shape {
            Shape::Vec(shapes) => shapes.into_iter().for_each(|one| flat(one, all)),
            one => all.push(one),
        }
    }
    stage.time += 1.0 / 60.0;
    let input = RawInput {
        time: Some(stage.time),
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, stage.screen)),
        ..RawInput::default()
    };
    let Stage {
        ctx, ui, studio, ..
    } = stage;
    let studio = studio.as_mut().unwrap();
    let mut output = ctx.run_ui(input, |root| ui.show(root, studio));
    output.textures_delta.clear();
    let mut all = Vec::new();
    for shape in output.shapes {
        flat(shape.shape, &mut all);
    }
    all
}

pub(in crate::ui) fn texts(shapes: &[Shape]) -> Vec<Text> {
    let text = |shape: &Shape| match shape {
        Shape::Text(it) => {
            let own = it.galley.job.sections[0].format.color;
            Some(Text {
                words: it.galley.text().into(),
                ink: it.override_text_color.unwrap_or(own),
                place: it.galley.rect.translate(it.pos.to_vec2()),
                cut: it.galley.elided || it.galley.text().ends_with('…'),
            })
        }
        _ => None,
    };
    shapes.iter().filter_map(text).collect()
}
