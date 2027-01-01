//! Keyboard shortcuts, the same as in Logic. They never fire while something is being typed.

use super::{
    board::{is_empty_place, nothing_there},
    frame::RecordHow,
    play::{armed_track, typed},
    state::{AskPage, OpenSheet, SongWish, UiState, View},
    tuner,
    widgets::switch,
};
use crate::studio::Studio;
use eframe::egui::{Context, Id, Key, Modifiers, Ui};
use rh_model::{Action, Cycle, Metronome, RemoteCommand};

/// What a key does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Command {
    PlayStop,
    Record,
    Capture,
    Cycle,
    Click,
    Rewind,
    Undo,
    Redo,
    Save,
    /// The sheet in which one is opened and a new one begins. Both ask about what is not saved.
    Songs,
    /// One of the figures 1 to 6: a view, or a footswitch of the pedalboard.
    Figure(usize),
    Track(i32),
    Tuner,
    Ask,
    /// Letters play notes, on or off.
    Letters,
    /// Leave the tuner or the panel. Whatever is on top takes this key first.
    Back,
}

/// For the list in the songs sheet: everywhere, in Arrange, and while notes are edited.
pub const LIST: [(&str, &str); 35] = [
    ("Space", "Play or stop"),
    ("R", "Record"),
    ("Shift + R", "Capture what you just played"),
    ("Enter or ,", "Back to the start"),
    ("C", "Cycle on or off"),
    ("K", "Click on or off"),
    ("T", "Tuner"),
    ("S", "Ask Roadie"),
    ("N", "Play: letters play notes, on or off"),
    ("1, 2, 3", "Play, Arrange, Mix"),
    ("1 to 6", "Footswitches, while the pedalboard is open"),
    ("Up, Down", "Previous or next track"),
    ("Shift", "Faders and knobs in Mix move a tenth as far"),
    ("Ctrl + Z", "Undo"),
    ("Ctrl + Shift + Z", "Redo"),
    ("Ctrl + Y", "Redo"),
    ("Ctrl + S", "Save"),
    ("Ctrl + O, Ctrl + N", "Songs: open one or start a new one"),
    ("Esc", "Close what is open"),
    // See `arrange/mod.rs`.
    ("Left, Right", "Arrange: select a block, then move it"),
    ("Shift + arrows", "Arrange: select the next block as well"),
    ("Ctrl + A", "Arrange: select all blocks"),
    (
        "Ctrl + C, Ctrl + X",
        "Arrange: copy or cut what is selected",
    ),
    ("Ctrl + V", "Arrange: paste at the bar the playhead is in"),
    ("Ctrl + D", "Arrange: duplicate what is selected"),
    ("Delete", "Arrange: delete the selected blocks"),
    ("M", "Arrange: name a new section"),
    ("Enter", "Arrange: open the selected block"),
    ("Esc", "Arrange: let go of what is selected"),
    // See `arrange/editor/mod.rs`.
    ("Up, Down", "Notes: a semitone higher or lower"),
    ("Shift + Up, Down", "Notes: an octave higher or lower"),
    ("Left, Right", "Notes: earlier or later by a step"),
    ("Ctrl + A", "Notes: select all of them"),
    ("Delete", "Notes: delete the selected ones"),
    ("Esc", "Notes: let go of them, then close the block"),
];

/// Below the list, for those who have no hand for the keyboard.
pub const HANDS_FREE: &str = "With both hands on the guitar: two quick plucks of fret 15 to 20 press footswitches 1 to 6 \
    on the A string, and run Capture, Previous sound, Next sound, Undo, Play and Record on the low E string. Switch \
    this on in Guitar and sound, Hands-free. Pedals can learn all of it there as well.";

/// The footswitches of the pedalboard from left to right.
const STOMPS: [RemoteCommand; 6] = [
    RemoteCommand::Stomp1,
    RemoteCommand::Stomp2,
    RemoteCommand::Stomp3,
    RemoteCommand::Stomp4,
    RemoteCommand::Stomp5,
    RemoteCommand::Stomp6,
];

const SHORTCUTS: [(Modifiers, Key, Command); 25] = [
    // The longer combination first, as egui ignores extra Shift and Alt keys.
    (
        Modifiers::COMMAND.plus(Modifiers::SHIFT),
        Key::Z,
        Command::Redo,
    ),
    (Modifiers::COMMAND, Key::Z, Command::Undo),
    (Modifiers::COMMAND, Key::Y, Command::Redo),
    (Modifiers::COMMAND, Key::S, Command::Save),
    (Modifiers::COMMAND, Key::O, Command::Songs),
    (Modifiers::COMMAND, Key::N, Command::Songs),
    (Modifiers::NONE, Key::Space, Command::PlayStop),
    (Modifiers::SHIFT, Key::R, Command::Capture),
    (Modifiers::NONE, Key::R, Command::Record),
    (Modifiers::NONE, Key::C, Command::Cycle),
    (Modifiers::NONE, Key::K, Command::Click),
    (Modifiers::NONE, Key::Enter, Command::Rewind),
    (Modifiers::NONE, Key::Comma, Command::Rewind),
    (Modifiers::NONE, Key::Num1, Command::Figure(1)),
    (Modifiers::NONE, Key::Num2, Command::Figure(2)),
    (Modifiers::NONE, Key::Num3, Command::Figure(3)),
    (Modifiers::NONE, Key::Num4, Command::Figure(4)),
    (Modifiers::NONE, Key::Num5, Command::Figure(5)),
    (Modifiers::NONE, Key::Num6, Command::Figure(6)),
    (Modifiers::NONE, Key::ArrowUp, Command::Track(-1)),
    (Modifiers::NONE, Key::ArrowDown, Command::Track(1)),
    (Modifiers::NONE, Key::T, Command::Tuner),
    (Modifiers::NONE, Key::S, Command::Ask),
    (Modifiers::NONE, Key::N, Command::Letters),
    (Modifiers::NONE, Key::Escape, Command::Back),
];

/// A letter, a digit or a sign, alone or with Shift.
fn is_single(modifiers: Modifiers, key: Key) -> bool {
    let named = matches!(
        key,
        Key::Space | Key::Enter | Key::Escape | Key::ArrowUp | Key::ArrowDown
    );
    !modifiers.command && !named
}

fn single_keys_id() -> Id {
    Id::unique("letters and digits control the studio")
}

/// Whether letters, digits and signs do something alone. Whoever dictates types them without meaning to.
pub fn single_keys(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp(single_keys_id())).unwrap_or(true)
}

/// The switch for that, to stand above the list.
pub fn single_keys_switch(ui: &mut Ui) {
    let about = "Switch this off if you dictate, or press keys by accident";
    let on = single_keys(ui.ctx());
    if let Some(on) = switch(ui, "Letters and digits control the studio", about, on) {
        ui.ctx().data_mut(|d| d.insert_temp(single_keys_id(), on));
    }
}

/// [`LIST`] without the keys that are switched off.
pub fn list(ctx: &Context) -> Vec<(&'static str, &'static str)> {
    if single_keys(ctx) {
        return LIST.to_vec();
    }
    let works = |name: &&str| name.trim_start_matches("Shift + ").chars().count() > 1;
    let left = LIST.iter().filter_map(|(keys, does)| {
        // Of several, those that are single stand last.
        if keys.contains(" to ") || keys.split(", ").all(|name| !works(&name)) {
            return None;
        }
        let keys = keys.split(" or ").find(works)?;
        Some((keys, *does))
    });
    left.collect()
}

fn claimed_id() -> Id {
    Id::unique("letters are typed into what is open")
}

/// Letters belong to a list in which something is found by typing its name. Call it in every frame while that is open.
pub fn claim_letters(ctx: &Context) {
    let now = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(claimed_id(), now));
}

/// Whether that was so in the last frame.
fn are_claimed(ctx: &Context) -> bool {
    let now = ctx.cumulative_frame_nr();
    let last: Option<u64> = ctx.data(|d| d.get_temp(claimed_id()));
    last.is_some_and(|last| last + 1 >= now)
}

/// Act on shortcuts and take their keys out of the input. Call before drawing anything.
pub fn handle(ctx: &Context, studio: &mut Studio, state: &mut UiState) {
    // Here, because this runs in every frame, whatever has closed the tuner.
    tuner::at_rest(ctx, studio);
    if ctx.text_edit_focused() {
        return;
    }
    // With the Tab key a button can have the focus. Space, Enter and the arrows then belong to it, and the others work
    // as ever: whoever has pasted from there wants to take it back from there.
    let focused = ctx.memory(|m| m.focused().is_some());
    let covered = ctx.memory(|m| m.top_modal_layer().is_some());
    // In Arrange, Up and Down move what is selected, and Enter opens a region that is selected alone.
    let arranging = state.view == View::Arrange;
    let moving = arranging && (!state.selected.regions().is_empty() || state.open_region.is_some());
    let opening = arranging && state.selected.only().is_some() && state.open_region.is_none();
    // Whoever writes the title of a song does not press R to record, wherever the cursor is.
    let writing = state.searching && !covered || are_claimed(ctx);
    let single_keys = single_keys(ctx);
    // Beside the letters that play notes a finger slips. What leads out of it goes on working, and what needs Shift.
    let notes = typed::plays(ctx);
    let playing = state.view == View::Play && !studio.tuner_is_open();
    for (modifiers, key, command) in SHORTCUTS {
        if writing && !modifiers.command {
            continue;
        }
        if (moving && matches!(command, Command::Track(_))) || (opening && key == Key::Enter) {
            continue;
        }
        let slips = notes && !matches!(command, Command::Letters | Command::Capture);
        if is_single(modifiers, key) && (slips || !single_keys) {
            continue;
        }
        if command == Command::Letters && !playing {
            continue;
        }
        let presses = matches!(key, Key::Space | Key::Enter | Key::ArrowUp | Key::ArrowDown);
        if focused && presses {
            continue;
        }
        let moves_view = matches!(
            command,
            Command::Figure(_)
                | Command::Track(_)
                | Command::Tuner
                | Command::Ask
                | Command::Letters
                | Command::Songs
                | Command::Back
        );
        if covered && moves_view {
            continue;
        }
        if command == Command::Back && !goes_back(studio, state) {
            continue;
        }
        if ctx.input_mut(|i| pressed(i, modifiers, key)) {
            run(command, ctx, studio, state);
        }
    }
}

/// Whether there is something for Escape to leave. Otherwise the views may use the key.
fn goes_back(studio: &Studio, state: &UiState) -> bool {
    let asking = state.ask.is_some();
    studio.tuner_is_open() || state.session || asking
}

/// Whether the figures press the footswitches: the board is on the screen.
fn on_the_board(studio: &Studio, state: &UiState) -> bool {
    state.board_in_sight && state.view == View::Play && !studio.tuner_is_open()
}

/// Like `consume_key`, but holding a key down counts once.
pub fn pressed(input: &mut eframe::egui::InputState, modifiers: Modifiers, key: Key) -> bool {
    use eframe::egui::Event;
    let mut fresh = false;
    input.events.retain(|event| match event {
        Event::Key {
            key: k,
            pressed: true,
            repeat,
            modifiers: m,
            ..
        } if *k == key && m.matches_exact(modifiers) => {
            fresh |= !repeat;
            false
        }
        _ => true,
    });
    fresh
}

fn run(command: Command, ctx: &Context, studio: &mut Studio, state: &mut UiState) {
    let project = &studio.view().project;
    let action = match command {
        Command::PlayStop => Action::PlayStop,
        Command::Record => RecordHow::of(studio).action(),
        Command::Capture => Action::Capture,
        Command::Rewind => Action::Rewind,
        Command::Undo => Action::Undo,
        Command::Redo => Action::Redo,
        Command::Cycle => toggle_cycle(project.cycle),
        Command::Click => toggle_click(project.metronome),
        Command::Track(offset) => Action::ArmNeighbour { offset },
        Command::Save => return studio.save(),
        Command::Figure(n) if on_the_board(studio, state) => {
            let Some(track) = armed_track(studio) else {
                return;
            };
            if is_empty_place(&track.patch, n - 1) {
                // There is nothing to switch, and nobody would find out what Undo has to take back.
                return studio.notify(nothing_there(n - 1));
            }
            let command = STOMPS[n - 1];
            Action::RunRemote { command }
        }
        Command::Figure(n) => {
            if let Some(view) = [View::Play, View::Arrange, View::Mix].get(n - 1) {
                show_view(studio, state, *view);
            }
            return;
        }
        Command::Tuner => return toggle_tuner(studio),
        Command::Ask => return open_roadie(state),
        Command::Letters => return typed::toggle(ctx, studio),
        Command::Songs => {
            state.sheet = Some(OpenSheet::Songs);
            return;
        }
        Command::Back => {
            if studio.tuner_is_open() {
                studio.close_tuner();
            } else if state.session {
                state.session = false;
            } else {
                state.leave_page = true;
            }
            return;
        }
    };
    studio.dispatch(action);
}

/// The tuner takes the place of the view, so choosing a view puts it away.
pub fn show_view(studio: &mut Studio, state: &mut UiState, view: View) {
    if studio.tuner_is_open() {
        studio.close_tuner();
    }
    state.view = view;
}

pub fn toggle_tuner(studio: &mut Studio) {
    if studio.tuner_is_open() {
        studio.close_tuner();
    } else {
        studio.open_tuner();
    }
}

/// Keep the musician in their current view. In Sound design, S refocuses the wish.
pub fn open_roadie(state: &mut UiState) {
    let page = if !state.session && state.ask == Some(AskPage::Ask) {
        AskPage::Ask
    } else {
        AskPage::Roadie
    };
    state.show_ask(page);
    state.type_wish = true;
}

/// The same with the words already in its field, about a song that is not in the list. A sound that comes of it
/// is kept under the name of the song. When nobody can answer yet, the panel starts with that and the words wait.
pub fn ask_for(studio: &mut Studio, state: &mut UiState, about: SongWish) {
    show_view(studio, state, View::Play);
    state.show_ask(AskPage::Ask);
    state.type_wish = true;
    state.wish = Some(about);
}

/// Whoever closes the panel does not want an answer to change the sound later on.
pub fn close_ask(studio: &mut Studio, state: &mut UiState) {
    studio.ai_cancel();
    (state.ask, state.type_wish, state.leave_page) = (None, false, false);
}

pub fn toggle_cycle(cycle: Cycle) -> Action {
    let on = !cycle.on;
    Action::SetCycle {
        cycle: Cycle { on, ..cycle },
    }
}

pub fn toggle_click(metronome: Metronome) -> Action {
    let on = !metronome.on;
    Action::SetMetronome {
        metronome: Metronome { on, ..metronome },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{
        state::OpenSheet,
        tests::{full_board, Stage},
    };
    use eframe::egui::{accesskit::Role, Event, Rect};
    use rh_model::Bypass;

    const FIGURES: [Key; 6] = [
        Key::Num1,
        Key::Num2,
        Key::Num3,
        Key::Num4,
        Key::Num5,
        Key::Num6,
    ];

    fn off(s: &mut Stage) -> [bool; 6] {
        let b: Bypass = s.studio().view().project.tracks[0].patch.bypass;
        [b.leveler, b.dirt, b.amp, b.motion, b.echo, b.space]
    }

    #[test]
    fn figures_are_footswitches_while_the_board_is_open() {
        let mut s = Stage::new("keys-board");
        s.ui.state.board = true;
        full_board(&mut s);
        for (i, key) in FIGURES.into_iter().enumerate() {
            s.key(Modifiers::NONE, key);
            let mut only = [false; 6];
            only[i] = true;
            assert_eq!(off(&mut s), only, "{key:?}");
            s.key(Modifiers::NONE, key);
            assert_eq!(off(&mut s), [false; 6], "and on again");
        }
        assert_eq!(s.ui.state.view, View::Play);
        // Somewhere else they choose the views, and the higher ones do nothing.
        s.ui.state.view = View::Mix;
        s.rest(2);
        for key in FIGURES {
            s.key(Modifiers::NONE, key);
            // 1 has just led back to the board.
            s.ui.state.view = View::Mix;
        }
        assert_eq!(off(&mut s), [false; 6]);
        s.key(Modifiers::NONE, Key::Num2);
        assert_eq!(s.ui.state.view, View::Arrange);
        s.ui.state.view = View::Play;
        s.studio().open_tuner();
        s.rest(2);
        s.key(Modifiers::NONE, Key::Num3);
        assert_eq!(off(&mut s), [false; 6], "the tuner covers the board");
        assert_eq!(s.ui.state.view, View::Mix);
    }

    #[test]
    fn a_board_without_room_has_no_footswitches() {
        let mut s = Stage::new("keys-room");
        s.screen = eframe::egui::vec2(1180.0, 720.0);
        s.ui.state.board = true;
        full_board(&mut s);
        s.rest(3);
        s.key(Modifiers::NONE, Key::Num2);
        assert!(off(&mut s)[1]);
        s.ui.state.session = true;
        s.rest(3);
        assert!(s.has("Sustain"), "the sliders are there instead");
        s.key(Modifiers::NONE, Key::Num2);
        assert!(off(&mut s)[1], "nothing changed that cannot be seen");
        assert_eq!(s.ui.state.view, View::Arrange);
    }

    #[test]
    fn figures_that_are_typed_press_nothing() {
        let mut s = Stage::new("keys-typing");
        (s.ui.state.board, s.ui.state.session) = (true, true);
        full_board(&mut s);
        s.rest(3);
        let field = s.find(eframe::egui::accesskit::Role::TextInput, "Your name");
        s.tap_at(field.center());
        s.frame(vec![Event::Text("2 Mics".into())]);
        s.key(Modifiers::NONE, Key::Num2);
        assert_eq!(off(&mut s), [false; 6]);
        s.key(Modifiers::NONE, Key::Enter);
        assert_eq!(s.studio().host_name(), "2 Mics");
        s.key(Modifiers::NONE, Key::Num2);
        assert!(off(&mut s)[1], "now they are free again");
    }

    #[test]
    fn the_figure_of_an_empty_place_does_nothing() {
        let mut s = Stage::new("keys-empty");
        s.ui.state.board = true;
        s.rest(3);
        assert!(s.has("Add dirt"), "the first sound has none");
        s.key(Modifiers::NONE, Key::Num2);
        assert_eq!(off(&mut s), [false; 6]);
        assert!(!s.studio().view().can_undo, "a step that nobody can see");
        assert_eq!(s.ui.state.view, View::Play);
        let said = crate::ui::frame::by_eye::inside(&s.read(), Rect::EVERYTHING);
        assert!(said.contains("No dirt in this sound"), "{said}");
        s.key(Modifiers::NONE, Key::Num1);
        assert!(off(&mut s)[0]);
    }

    #[test]
    fn every_key_stands_in_the_list() {
        for (modifiers, key, _) in SHORTCUTS {
            let mut name = String::new();
            for (on, word) in [
                (modifiers.command, "Ctrl + "),
                (modifiers.shift, "Shift + "),
            ] {
                name += if on { word } else { "" };
            }
            name += match key {
                Key::ArrowUp => "Up",
                Key::ArrowDown => "Down",
                Key::Escape => "Esc",
                Key::Comma => ",",
                key => key.symbol_or_name(),
            };
            let named = |keys: &str| {
                keys.split(", ")
                    .flat_map(|k| k.split(" or "))
                    .any(|k| k == name)
            };
            let figures = ["1, 2, 3", "1 to 6"];
            let there = LIST.iter().any(|(keys, _)| {
                named(keys) || (figures.contains(keys) && name.parse::<u8>().is_ok())
            });
            assert!(there, "{name} is not in the list");
        }
        // And those that only the editor of notes answers to.
        for begins in ["Arrange: ", "Notes: "] {
            assert!(
                LIST.iter()
                    .filter(|(_, does)| does.starts_with(begins))
                    .count()
                    > 4,
                "{begins}"
            );
        }
    }

    #[test]
    fn the_songs_are_a_key_away() {
        for key in [Key::O, Key::N] {
            let mut s = Stage::new("keys-songs");
            s.key(Modifiers::COMMAND, key);
            assert_eq!(s.ui.state.sheet, Some(OpenSheet::Songs), "{key:?}");
            let before = s.studio().view().project.name.clone();
            s.key(Modifiers::COMMAND, key);
            assert_eq!(
                s.studio().view().project.name,
                before,
                "nothing is thrown away by a key"
            );
        }
        let mut s = Stage::new("keys-songs-covered");
        s.ui.state.sheet = Some(OpenSheet::Guitar);
        s.rest(3);
        s.key(Modifiers::COMMAND, Key::O);
        assert_eq!(
            s.ui.state.sheet,
            Some(OpenSheet::Guitar),
            "one thing after the other"
        );
    }

    #[test]
    fn letters_and_digits_can_be_switched_off() {
        let mut s = Stage::new("keys-single");
        let on = |s: &mut Stage| s.studio().view().project.metronome.on;
        let before = on(&mut s);
        s.key(Modifiers::NONE, Key::K);
        assert_ne!(on(&mut s), before, "a letter is enough");
        let asked = s.ctx.clone();
        let named = |ctx: &Context, keys: &str| list(ctx).iter().any(|(k, _)| *k == keys);
        assert_eq!(list(&asked), LIST);

        asked.data_mut(|d| d.insert_temp(single_keys_id(), false));
        for (modifiers, key) in [
            (Modifiers::NONE, Key::K),
            (Modifiers::NONE, Key::Num2),
            (Modifiers::NONE, Key::T),
            (Modifiers::NONE, Key::Comma),
            (Modifiers::SHIFT, Key::R),
        ] {
            s.key(modifiers, key);
        }
        assert_ne!(on(&mut s), before, "K rests");
        assert_eq!(s.ui.state.view, View::Play, "and so do the figures");
        assert!(!s.studio().tuner_is_open());
        // What nobody says by accident goes on working, and the list tells no lies.
        s.key(Modifiers::COMMAND, Key::Z);
        assert_eq!(on(&mut s), before);
        s.key(Modifiers::NONE, Key::Space);
        assert_eq!(s.state(), rh_model::TransportState::Playing);
        for keys in ["Space", "Enter", "Ctrl + Z", "Up, Down", "Delete", "Shift"] {
            assert!(named(&asked, keys), "{keys}");
        }
        for keys in ["K", "Shift + R", "Enter or ,", "1, 2, 3", "1 to 6", "M"] {
            assert!(!named(&asked, keys), "{keys}");
        }
    }

    #[test]
    fn letters_play_the_keys_once_that_is_switched_on() {
        let mut s = Stage::new("keys-typing-notes");
        s.ui.play.show_keys = true;
        s.rest(3);
        let held = |s: &mut Stage, key, pressed| {
            s.frame(vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
            s.rest(3);
        };
        held(&mut s, Key::A, true);
        assert!(s.sounding().is_empty(), "nobody asked for it");
        held(&mut s, Key::A, false);
        s.tap(Role::Button, "Type to play");
        // C and E with two fingers of the left hand, and the E stays when the C goes.
        held(&mut s, Key::A, true);
        held(&mut s, Key::D, true);
        assert_eq!(s.sounding(), [36, 40], "from the lowest C in sight");
        held(&mut s, Key::A, false);
        assert_eq!(s.sounding(), [40]);
        held(&mut s, Key::D, false);
        assert!(s.sounding().is_empty());
        // The letters that are keys now are no shortcuts, and everything else still is.
        held(&mut s, Key::K, true);
        held(&mut s, Key::K, false);
        assert!(!s.studio().view().project.metronome.on);
        s.key(Modifiers::NONE, Key::Space);
        assert_eq!(s.state(), rh_model::TransportState::Playing);
        s.key(Modifiers::NONE, Key::Space);
        // Whoever goes elsewhere leaves no note behind.
        held(&mut s, Key::A, true);
        s.ui.state.view = View::Mix;
        s.rest(3);
        assert!(s.sounding().is_empty());
        held(&mut s, Key::A, false);
        held(&mut s, Key::K, true);
        assert!(
            s.studio().view().project.metronome.on,
            "the letters are free there"
        );
    }
}
