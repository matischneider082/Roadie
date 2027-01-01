//! Copying, pasting and repeating, for blocks and for whole sections.

use super::*;
use rh_session::{heard, HeardNote};

/// `Intro` 4 bars, `Verse` 8, `Chorus` 8, `Verse` 8, `Ending` 4. One block of drums runs through all of it, the bass
/// has one for every eight bars, and the pad plays from the first chorus on.
fn whole_song(name: &str) -> Bench {
    let mut b = Bench::new(name, Template::SlowSoul);
    let (bass, pad, drums) = (b.region(1).id, b.region(2).id, b.region(3).id);
    let len = 32 * BAR;
    let to_track = b.project().tracks[2].id;
    for action in [
        Action::ResizeRegion { region: drums, len },
        Action::MoveRegion {
            region: pad,
            to_track,
            start: 12 * BAR,
        },
        Action::DuplicateRegion { region: bass },
    ] {
        b.studio.dispatch(action);
        b.studio.dispatch(Action::EndGesture);
    }
    for (bar, name) in [
        (0, "Intro"),
        (4, "Verse"),
        (12, "Chorus"),
        (20, "Verse"),
        (28, "Ending"),
    ] {
        let (at, name) = (bar * BAR, name.into());
        b.studio.dispatch(Action::AddSection { at, name });
    }
    b.rest(2);
    b.studio.dispatch(Action::Seek { tick: 0 });
    b.rest(2);
    b.press("Show all");
    b
}

/// Names and bars, as `Verse 5-12`.
fn sections(b: &Bench) -> Vec<String> {
    let sections = b.studio.view().sections.iter();
    sections
        .map(|s| format!("{} {}-{}", s.name, s.start / BAR + 1, s.end / BAR))
        .collect()
}

/// What a track plays in these bars, counted from the first of them.
fn plays(project: &Project, track: usize, from: Tick, to: Tick) -> Vec<(Tick, Tick, u8)> {
    let (from, to) = (from * BAR, to * BAR);
    let notes = heard(&project.tracks[track], project.tempo, from, to);
    let place = |n: &HeardNote| (n.start - from, n.end - from, n.key);
    notes.iter().map(place).collect()
}

fn bar_of_the_playhead(b: &Bench) -> i64 {
    (b.studio.status().tick / BAR as f64).floor() as i64 + 1
}

impl Bench {
    /// Tap the name of a section in the row above the timeline, the `nth` of that name.
    fn tap_section(&mut self, name: &str, nth: usize) {
        let row = 0.0..super::super::sections::ROW;
        let names = self.texts.iter();
        let mut names = names.filter(|(t, r)| t == name && row.contains(&r.center().y));
        let place = names.nth(nth).expect("its name is there").1;
        self.tap(place.center());
    }

    fn undo_is(&self) -> &str {
        &self.studio.view().undo_label
    }

    fn select(&mut self, regions: &[RegionId]) {
        self.state.selected = regions.to_vec().into();
        self.rest(2);
    }
}

#[test]
fn a_chorus_comes_again_with_four_taps_and_goes_with_one_undo() {
    let mut b = whole_song("chorus");
    let before = b.project().clone();
    assert!(!b.says("Paste at bar 1"), "nothing was copied yet");
    b.press("Chorus");
    assert!(b.says("Bars 13 to 20"));
    assert_eq!(bar_of_the_playhead(&b), 13, "it is also the way there");
    b.press("Copy");
    assert_eq!(content(b.project()), content(&before));
    b.press("Ending");
    assert!(b.says("Chorus, moves the rest later"));
    b.press("Paste at bar 29");

    let wanted = [
        "Intro 1-4",
        "Verse 5-12",
        "Chorus 13-20",
        "Verse 21-28",
        "Chorus 29-36",
        "Ending 37-40",
    ];
    assert_eq!(sections(&b), wanted);
    let made = b.studio.view().sections[4].id;
    assert_eq!(b.state.selected.section(), Some(made), "the new one");
    assert!(b.says("Bars 29 to 36"));
    let after = b.project().clone();
    for track in 0..4 {
        // The chorus twice, and nothing before or after it is any different.
        let first = plays(&after, track, 12, 20);
        assert_eq!(plays(&after, track, 28, 36), first, "track {track}");
        let same = plays(&before, track, 0, 28);
        assert_eq!(plays(&after, track, 0, 28), same, "track {track}");
        let ending = plays(&before, track, 28, 32);
        assert_eq!(plays(&after, track, 36, 40), ending, "track {track}");
    }
    assert!(!plays(&after, 3, 28, 36).is_empty(), "with its drums");
    assert_eq!(b.undo_is(), "Paste section");
    b.undoes(&before);
    b.studio.dispatch(Action::Undo);
    b.rest(2);
    assert_eq!(*b.project(), before, "exactly the same song");
    assert!(b.state.selected.is_empty(), "what it made is gone");
    assert!(b.says("Paste at bar 29"), "the copy is still there");
}

#[test]
fn a_section_is_repeated_right_after_itself_as_often_as_asked() {
    let mut b = whole_song("again");
    let before = b.project().clone();
    b.press("Chorus");
    b.press("Duplicate");
    let first = b.state.selected.section().unwrap();
    b.press("Duplicate");
    assert_ne!(b.state.selected.section(), Some(first), "the last one");
    let wanted = [
        "Intro 1-4",
        "Verse 5-12",
        "Chorus 13-20",
        "Chorus 21-28",
        "Chorus 29-36",
        "Verse 37-44",
        "Ending 45-48",
    ];
    assert_eq!(sections(&b), wanted);
    for track in 0..4 {
        let chorus = plays(&before, track, 12, 20);
        for bar in [12, 20, 28] {
            assert_eq!(plays(b.project(), track, bar, bar + 8), chorus);
        }
    }
    // One step each.
    for bars in [40, 32] {
        b.studio.dispatch(Action::Undo);
        assert_eq!(b.studio.view().sections.last().unwrap().end, bars * BAR);
    }
    assert_eq!(content(b.project()), content(&before));
}

#[test]
fn a_section_that_is_deleted_or_cut_closes_the_gap() {
    let mut b = whole_song("gap");
    let before = b.project().clone();
    let closed = ["Intro 1-4", "Verse 5-12", "Verse 13-20", "Ending 21-24"];
    b.press("Chorus");
    // The keys only work on blocks.
    b.key(Key::Delete, Modifiers::NONE);
    b.key(Key::Backspace, Modifiers::NONE);
    assert_eq!(content(b.project()), content(&before));
    b.press("Delete");
    assert_eq!(sections(&b), closed);
    assert!(b.state.selected.is_empty());
    let rest = plays(&before, 3, 20, 32);
    assert_eq!(plays(b.project(), 3, 12, 24), rest, "the drums go on");
    b.undoes(&before);
    b.studio.dispatch(Action::Undo);
    b.rest(2);

    b.tap_section("Chorus", 0);
    b.press("More");
    assert!(b.says("Moves the rest of the song earlier"));
    assert!(!b.says("Split at playhead"));
    let mutes = b.texts.iter().filter(|(text, _)| text == "Mute").count();
    assert_eq!(mutes, b.project().tracks.len(), "only beside the tracks");
    b.press("Cut");
    assert_eq!(sections(&b), closed);
    assert_eq!(b.undo_is(), "Cut section");
    // At the start of the song again: what was cut out is all there.
    b.studio.dispatch(Action::Seek { tick: 0 });
    b.rest(2);
    b.press("Paste at bar 1");
    assert_eq!(sections(&b)[..2], ["Chorus 1-8", "Intro 9-12"]);
    for track in 0..4 {
        let chorus = plays(&before, track, 12, 20);
        assert_eq!(plays(b.project(), track, 0, 8), chorus);
    }
}

#[test]
fn blocks_are_copied_to_the_bar_of_the_playhead_and_replace_what_is_there() {
    let mut b = whole_song("blocks");
    let before = b.project().clone();
    let [bass, pad] = [1, 2].map(|track| b.region(track).id);
    b.select(&[bass, pad]);
    b.press("Copy");
    assert_eq!(content(b.project()), content(&before));
    assert_eq!(b.undo_is(), "Add section", "copying is no step");
    assert!(b.says("2 blocks, replace what is there"));
    // Anywhere in bar 6 will do, and the button goes along with the playhead.
    b.studio.dispatch(Action::Seek {
        tick: 5 * BAR + BAR / 2,
    });
    b.rest(2);
    b.press("Paste at bar 6");
    let starts = |b: &Bench, track: usize| -> Vec<Tick> {
        let regions = b.project().tracks[track].regions.iter();
        regions.map(|r| r.start / BAR).collect()
    };
    assert_eq!(starts(&b, 1), [0, 5, 13], "where it replaced something");
    assert_eq!(starts(&b, 2), [12, 17]);
    assert_eq!(b.project().sections, before.sections, "no time was moved");
    let selected = b.state.selected.regions().to_vec();
    assert_eq!(selected.len(), 2);
    assert!(!selected.contains(&bass) && !selected.contains(&pad));
    assert!(b.says("2 blocks") && b.says("Bars 6 to 25"));
    let notice = b.studio.take_notice().expect("something was covered");
    assert!(notice.contains("This replaced part of another block."));
    b.undoes(&before);
}

#[test]
fn several_blocks_move_repeat_fall_silent_and_go_as_one_step() {
    let mut b = Bench::new("together", Template::SlowSoul);
    let before = b.project().clone();
    let ids = [1, 2, 3].map(|track| b.region(track).id);
    b.select(&ids);
    b.press("Duplicate");
    let copies = b.state.selected.regions().to_vec();
    b.press("Duplicate");
    assert_ne!(b.state.selected.regions(), copies, "on from the last ones");
    for track in 1..4 {
        let regions = b.project().tracks[track].regions.iter();
        let starts: Vec<Tick> = regions.map(|r| r.start / BAR).collect();
        assert_eq!(starts, [0, 8, 16]);
    }
    b.studio.dispatch(Action::Undo);
    b.studio.dispatch(Action::Undo);
    assert_eq!(content(b.project()), content(&before), "a step each");

    b.select(&ids);
    b.press("Show all");
    let (from, to) = (b.at(2.0, 1), b.at(6.0, 1));
    b.swipe(from, to);
    let starts = [1, 2, 3].map(|track| b.region(track).start);
    assert_eq!(starts, [4 * BAR; 3]);
    b.undoes(&before);
    b.studio.dispatch(Action::Undo);

    b.select(&ids);
    b.press("More");
    b.press("Mute");
    assert!((1..4).all(|track| b.region(track).muted));
    b.press("More");
    b.press("Unmute");
    b.studio.dispatch(Action::Undo);
    b.undoes(&before);
    b.studio.dispatch(Action::Undo);

    b.select(&ids);
    b.key(Key::Delete, Modifiers::NONE);
    assert!(b.project().tracks.iter().all(|t| t.regions.is_empty()));
    assert!(b.state.selected.is_empty());
    b.undoes(&before);
}

#[test]
fn everything_can_be_cut_and_put_back() {
    let mut b = Bench::new("cut all", Template::SlowSoul);
    let before = b.project().clone();
    b.key(Key::A, Modifiers::COMMAND);
    b.press("More");
    b.press("Cut");
    assert!(b.project().tracks.iter().all(|t| t.regions.is_empty()));
    assert_eq!(b.undo_is(), "Cut blocks");
    b.press("Paste at bar 1");
    for track in 0..4 {
        let was = plays(&before, track, 0, 8);
        assert_eq!(plays(b.project(), track, 0, 8), was);
    }
}

#[test]
fn copy_cut_and_paste_have_their_usual_keys() {
    let mut b = whole_song("clipboard keys");
    let before = b.project().clone();
    let copied = |b: &Bench| b.studio.view().clip.as_ref().map(words_of);
    // With nothing selected they do nothing, and leave alone what somebody has copied elsewhere.
    b.frame(vec![Event::Copy, Event::Cut, Event::Paste("a word".into())]);
    assert_eq!(copied(&b), None);
    assert_eq!(content(b.project()), content(&before));
    b.key(Key::V, Modifiers::COMMAND);

    b.press("Chorus");
    b.frame(vec![Event::Copy]);
    assert_eq!(copied(&b), Some("Chorus".into()));
    b.press("Ending");
    // egui passes on whatever the system has by now, be it a picture.
    let picture = egui::ColorImage::filled([1, 1], egui::Color32::WHITE);
    b.frame(vec![Event::PasteImage(std::sync::Arc::new(picture))]);
    b.rest(2);
    assert_eq!(sections(&b)[4], "Chorus 29-36");
    // A key that is held down comes again and again.
    b.rest(30);
    b.frame(vec![Event::Paste("a word".into())]);
    b.rest(2);
    assert_eq!(sections(&b).len(), 6, "once is enough");
    b.key(Key::V, Modifiers::COMMAND);
    b.key(Key::D, Modifiers::COMMAND);
    assert_eq!(sections(&b)[5], "Chorus 37-44");
    b.frame(vec![Event::Cut]);
    b.rest(2);
    b.frame(vec![Event::Cut]);
    b.rest(2);
    assert_eq!(sections(&b).len(), 6, "the second one had nothing to cut");

    // While notes are open, nobody copies a block by accident.
    b.studio.dispatch(Action::Undo);
    b.studio.dispatch(Action::Undo);
    b.studio.dispatch(Action::Undo);
    b.state.selected.clear();
    b.press("Show all");
    b.edit(1);
    b.frame(vec![Event::Copy, Event::Cut, Event::Paste("a word".into())]);
    b.rest(2);
    assert_eq!(copied(&b), Some("Chorus".into()));
    assert_eq!(content(b.project()), content(&before));
}

fn words_of(clip: &ClipInfo) -> String {
    crate::ui::arrange::words::copied(clip)
}

#[test]
fn paste_goes_where_it_said_when_the_finger_came_down() {
    let mut b = whole_song("aim");
    b.press("Chorus");
    b.press("Copy");
    let tick = 29 * BAR - 60;
    b.studio.dispatch(Action::Seek { tick });
    b.studio.dispatch(Action::PlayStop);
    let mut place = None;
    for _ in 0..8 {
        let said = b.texts.iter().find(|(t, _)| t == "Paste at bar 29");
        place = place.or(said.map(|(_, rect)| rect.center()));
        if place.is_some() {
            break;
        }
        b.rest(1);
    }
    let place = place.expect("it is in bar 29 for a moment");
    let down = b.finger(1, TouchPhase::Start, place);
    b.frame(down);
    while bar_of_the_playhead(&b) < 30 {
        b.rest(1);
    }
    b.rest(2);
    assert!(
        b.says("Paste at bar 29"),
        "it stays while a finger is on it"
    );
    let up = b.finger(1, TouchPhase::End, place);
    b.frame(up);
    assert_eq!(sections(&b)[4], "Chorus 29-36");
    b.rest(2);
    assert!(!b.says("Paste at bar 29"), "and then goes on");
}

#[test]
fn sections_wait_for_the_end_of_a_recording() {
    let mut b = whole_song("recording");
    b.press("Chorus");
    b.press("Copy");
    let metronome = Metronome {
        count_in_bars: 0,
        ..Metronome::default()
    };
    b.studio.dispatch(Action::SetMetronome { metronome });
    b.studio.dispatch(Action::ToggleRecord);
    b.rest(10);
    assert_eq!(b.studio.status().state, TransportState::Recording);
    let before = b.project().clone();
    while b.studio.take_notice().is_some() {}
    // It is selected, and the playhead goes on recording where it was.
    b.press("Ending");
    assert!(b.says("Bars 29 to 32"));
    assert_eq!(bar_of_the_playhead(&b), 13);
    assert_eq!(b.studio.take_notice(), None);
    let ending = b.state.selected.section();
    b.press("Delete");
    b.press("Duplicate");
    assert_eq!(content(b.project()), content(&before));
    assert_eq!(b.state.selected.section(), ending, "still there to be used");
    let notice = b.studio.take_notice().expect("why nothing happened");
    assert!(notice.starts_with("Finish recording first."));
}

#[test]
fn a_tap_on_a_section_lights_it_and_a_tap_on_a_block_lets_go() {
    let mut b = whole_song("light");
    b.tap_section("Verse", 1);
    let verse = b.studio.view().sections[3].id;
    assert_eq!(b.state.selected.section(), Some(verse));
    assert_eq!(bar_of_the_playhead(&b), 21);
    // The ruler moves the playhead, and what is selected stays.
    b.studio.dispatch(Action::Seek { tick: 2 * BAR });
    b.rest(2);
    assert_eq!(b.state.selected.section(), Some(verse));
    b.tap_section("Verse", 1);
    assert_eq!(b.state.selected.section(), Some(verse));
    assert_eq!(bar_of_the_playhead(&b), 21, "a tap leads there again");
    b.tap_section("Verse", 1);
    assert!(b.state.selected.is_empty(), "and one more lets go");
    assert_eq!(bar_of_the_playhead(&b), 21);

    b.tap_section("Verse", 0);
    let id = b.region(1).id;
    let place = b.at(2.0, 1);
    b.tap(place);
    assert_eq!(b.state.selected.only(), Some(id));
    b.press("Select");
    b.tap_section("Verse", 0);
    assert!(b.state.selected.regions().is_empty());
    b.tap(place);
    assert_eq!(b.state.selected.regions(), [id], "not together with it");
    b.tap_section("Verse", 0);
    b.key(Key::Escape, Modifiers::NONE);
    assert!(b.state.selected.is_empty());
}

#[test]
fn a_section_out_of_sight_comes_into_view() {
    let mut b = whole_song("far away");
    b.arrange(|a| a.axis.scale *= 6.0);
    b.rest(2);
    b.press("Ending");
    b.rest(2);
    let start = b.axis().x(28.0 * BAR as f64);
    assert!((0.0..1000.0).contains(&start), "{start}");
}

#[test]
fn the_names_are_there_only_when_there_are_some_and_no_notes_are_open() {
    let mut b = Bench::new("no names", Template::SlowSoul);
    assert!(!b.says("Sections"));
    let lanes = b.arrange(|a| a.section_button);
    let (at, name) = (0, "Verse".into());
    b.studio.dispatch(Action::AddSection { at, name });
    b.rest(2);
    assert!(b.says("Sections") && b.says("Verse"));
    assert_eq!(b.arrange(|a| a.section_button), lanes, "the foot stays");
    b.edit(1);
    assert!(!b.says("Sections") && !b.says("Verse"));
    b.press("Done");
    b.rest(2);
    b.studio.dispatch(Action::Undo);
    b.rest(2);
    assert!(!b.says("Sections"));
}

#[test]
fn a_new_section_gets_its_name_with_one_tap() {
    let mut b = Bench::new("new section", Template::SlowSoul);
    let before = b.project().clone();
    b.studio.dispatch(Action::Seek {
        tick: 2 * BAR + 100,
    });
    b.rest(2);
    b.press("Section");
    assert!(b.says("New section at bar 3"));
    assert!(!b.says("Section ends here"), "there is none that could end");
    b.press("Verse");
    assert!(!b.says("New section at bar 3"));
    assert_eq!(sections(&b), ["Verse 3-8"]);
    let verse = b.studio.view().sections[0].id;
    assert_eq!(b.state.selected.section(), Some(verse), "it lights up");
    b.undoes(&before);

    // Another one with the key, under a name of its own.
    b.studio.dispatch(Action::Seek { tick: 4 * BAR });
    b.rest(2);
    b.key(Key::M, Modifiers::NONE);
    assert!(b.says("New section at bar 5"));
    b.press("Add");
    assert!(b.says("New section at bar 5"), "a name is missing");
    let field = b.texts.iter().find(|(t, _)| t == "Own name").unwrap().1;
    b.tap(field.center());
    b.frame(vec![Event::Text("   ".into())]);
    b.key(Key::Enter, Modifiers::NONE);
    assert!(b.says("New section at bar 5"), "that is none");
    b.tap(field.center());
    b.frame(vec![Event::Text("Middle eight".into())]);
    b.press("Add");
    assert_eq!(sections(&b), ["Verse 3-4", "Middle eight 5-8"]);

    // Where one begins already, that one gets another name.
    b.key(Key::M, Modifiers::NONE);
    assert!(b.says("Rename section"));
    b.key(Key::Escape, Modifiers::NONE);

    let before = b.project().clone();
    b.studio.dispatch(Action::Seek { tick: 6 * BAR });
    b.rest(2);
    b.key(Key::M, Modifiers::NONE);
    assert!(b.says("Middle eight stops before bar 7"));
    b.press("Section ends here");
    let wanted = ["Verse 3-4", "Middle eight 5-6", " 7-8"];
    assert_eq!(sections(&b), wanted);
    b.rest(2);
    let row: Vec<&str> = b.texts.iter().map(|(t, _)| t.as_str()).collect();
    assert!(!row.contains(&""), "it has no button without a name");
    b.undoes(&before);
}

#[test]
fn the_bar_of_a_new_section_stays_while_the_song_plays_on() {
    let mut b = Bench::new("section while playing", Template::SlowSoul);
    b.studio.dispatch(Action::Seek {
        tick: 2 * BAR - 240,
    });
    b.studio.dispatch(Action::PlayStop);
    b.rest(2);
    b.key(Key::M, Modifiers::NONE);
    while bar_of_the_playhead(&b) < 3 {
        b.rest(1);
    }
    assert!(b.says("New section at bar 2"));
    b.press("Chorus");
    assert_eq!(b.project().sections[0].start, BAR);
}

#[test]
fn a_section_is_renamed_and_its_start_moved_and_the_music_stays() {
    let mut b = whole_song("rename");
    let music = |b: &Bench| b.project().tracks.clone();
    let tracks = music(&b);
    let before = b.project().clone();
    b.press("Chorus");
    b.press("Rename");
    assert!(b.says("Rename section") && b.says("13"));
    b.press("Bridge");
    assert_eq!(sections(&b)[2], "Bridge 13-20");
    let named = b.project().clone();
    let [minus, plus] = stepper(&b, "13");
    b.tap(plus);
    b.tap(plus);
    b.tap(minus);
    assert_eq!(sections(&b)[1..3], ["Verse 5-13", "Bridge 14-20"]);
    // It stops a bar away from the one before.
    for _ in 0..12 {
        b.tap(minus);
    }
    assert_eq!(sections(&b)[1..3], ["Verse 5-5", "Bridge 6-20"]);
    b.press("Done");
    assert!(!b.says("Rename section"));
    assert_eq!(music(&b), tracks);
    b.undoes(&named);
    b.studio.dispatch(Action::Undo);
    b.undoes(&before);

    // Typed: Escape leaves the old name, and Enter takes the new one.
    b.state.selected.clear();
    b.rest(2);
    for (key, wanted) in [(Key::Escape, "Bridge 13-20"), (Key::Enter, "Outro 13-20")] {
        b.press("Bridge");
        if b.state.selected.is_empty() {
            b.press("Bridge");
        }
        b.press("Rename");
        // The field is the last to say the name.
        b.press("Bridge");
        b.frame(vec![Event::Text("Outro".into())]);
        b.key(key, Modifiers::NONE);
        // One Escape is for the field.
        b.key(key, Modifiers::NONE);
        b.rest(2);
        assert!(!b.says("Rename section"), "{key:?}");
        assert_eq!(sections(&b)[2], wanted, "{key:?}");
        b.state.selected.clear();
        b.rest(2);
    }

    let before = b.project().clone();
    b.press("Outro");
    b.press("Rename");
    assert!(b.says("The blocks stay where they are"));
    b.press("Remove name");
    assert_eq!(sections(&b)[1..3], ["Verse 5-20", "Verse 21-28"]);
    assert_eq!(music(&b), tracks);
    assert!(b.state.selected.is_empty());
    b.undoes(&before);
}

/// The buttons on both sides of a number.
fn stepper(b: &Bench, number: &str) -> [Pos2; 2] {
    let found = b.texts.iter().rev().find(|(t, _)| t == number);
    let middle = found.expect("the number is there").1.center();
    [-64.0, 64.0].map(|x| middle + vec2(x, 0.0))
}

#[test]
fn a_section_says_before_the_tap_that_it_makes_room_or_closes_the_gap() {
    let mut b = whole_song("which of the two");
    let [duplicate, delete] = ["Makes room", "Closes the gap"];
    // In a wide window under each word, and in a smaller one in the line above the row.
    let above = "Duplicate makes room, Delete closes the gap";
    let place = |b: &Bench, word: &str| b.texts.iter().rev().find(|(t, _)| t == word).unwrap().1;
    for (size, wide) in [
        (vec2(1500.0, 740.0), true),
        (vec2(1180.0, 600.0), true),
        (vec2(1140.0, 540.0), false),
        // As much as is left beside a panel.
        (vec2(740.0, 540.0), false),
    ] {
        b.size = size;
        b.state.selected.clear();
        b.rest(2);
        let says = |b: &Bench| [duplicate, delete, above].map(|words| b.says(words));
        assert_eq!(says(&b), [false; 3], "{size}: nothing is selected");
        let lanes = b.arrange(|a| a.row);
        b.tap_section("Chorus", 0);
        assert_eq!(says(&b), [wide, wide, !wide], "{size}");
        assert_eq!(b.arrange(|a| a.row), lanes, "{size}: the tracks stay");
        for copied in [false, true] {
            if copied {
                b.press("Copy");
            }
            let paste = b
                .texts
                .iter()
                .filter(|(t, _)| t.ends_with(", moves the rest later"));
            let paste: Vec<Rect> = paste.map(|(_, rect)| *rect).collect();
            assert_eq!(paste.len(), copied as usize, "{size}: {:?}", b.texts);
            let words = if wide {
                vec![duplicate, delete]
            } else {
                vec![above]
            };
            for words in words {
                let said = place(&b, words);
                assert!(said.right() <= size.x && said.bottom() <= size.y, "{size}");
                let apart = paste
                    .iter()
                    .all(|p| !p.expand2(vec2(12.0, 0.0)).intersects(said));
                assert!(apart, "{size}: {paste:?} {said:?}");
            }
        }
        // Blocks replace what they land on, and leave a gap.
        let bass = b.region(1).id;
        b.select(&[bass]);
        assert_eq!(says(&b), [false; 3], "{size}: that is about sections");
        b.studio.dispatch(Action::LoadProject {
            json: serde_json::to_string(b.project()).unwrap(),
        });
        b.rest(2);
    }
}

#[test]
fn a_smaller_window_says_above_the_row_what_paste_will_do() {
    let mut b = whole_song("small window");
    b.size = vec2(1140.0, 540.0);
    b.rest(2);
    b.press("Chorus");
    let place = |b: &Bench, word: &str| b.texts.iter().rev().find(|(t, _)| t == word).unwrap().1;
    let was = ["Rename", "Delete", "Track"].map(|word| place(&b, word));
    b.press("Copy");
    assert!(b.says("Paste at bar 13: Chorus, moves the rest later"));
    let now = ["Rename", "Delete", "Track"].map(|word| place(&b, word));
    assert_eq!(was, now, "nothing moves away from the finger");
    b.press("Ending");
    b.press("Paste at bar 29");
    assert_eq!(sections(&b)[4], "Chorus 29-36");
}
