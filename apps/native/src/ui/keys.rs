//! Keyboard shortcuts, the same as in Logic. They never fire while something is being typed.

use super::{
    board::is_empty_place,
    frame::RecordHow,
    play::armed_track,
    state::{AskPage, SongWish, UiState, View},
};
use crate::studio::Studio;
use eframe::egui::{Context, Key, Modifiers};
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
    /// One of the figures 1 to 6: a view, or a footswitch of the pedalboard.
    Figure(usize),
    Track(i32),
    Tuner,
    Ask,
    /// Leave the tuner or the panel. Whatever is on top takes this key first.
    Back,
}

/// For the list in the songs sheet.
pub const LIST: [(&str, &str); 25] = [
    ("Space", "Play or stop"),
    ("R", "Record"),
    ("Shift + R", "Capture what you just played"),
    ("Enter or ,", "Back to the start"),
    ("C", "Cycle on or off"),
    ("K", "Click on or off"),
    ("T", "Tuner"),
    ("S", "Ask Roadie"),
    ("1, 2, 3", "Play, Arrange, Mix"),
    ("1 to 6", "Footswitches, while the pedalboard is open"),
    ("Up, Down", "Previous or next track"),
    ("Ctrl + Z", "Undo"),
    ("Ctrl + Shift + Z", "Redo"),
    ("Ctrl + S", "Save"),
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

const SHORTCUTS: [(Modifiers, Key, Command); 22] = [
    // The longer combination first, as egui ignores extra Shift and Alt keys.
    (
        Modifiers::COMMAND.plus(Modifiers::SHIFT),
        Key::Z,
        Command::Redo,
    ),
    (Modifiers::COMMAND, Key::Z, Command::Undo),
    (Modifiers::COMMAND, Key::Y, Command::Redo),
    (Modifiers::COMMAND, Key::S, Command::Save),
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
    (Modifiers::NONE, Key::Escape, Command::Back),
];

/// Act on shortcuts and take their keys out of the input. Call before drawing anything.
pub fn handle(ctx: &Context, studio: &mut Studio, state: &mut UiState) {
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
    let writing = state.searching && !covered;
    for (modifiers, key, command) in SHORTCUTS {
        if writing && !modifiers.command {
            continue;
        }
        if (moving && matches!(command, Command::Track(_))) || (opening && key == Key::Enter) {
            continue;
        }
        let presses = matches!(key, Key::Space | Key::Enter | Key::ArrowUp | Key::ArrowDown);
        if focused && presses {
            continue;
        }
        let moves_view = matches!(
            command,
            Command::Figure(_) | Command::Track(_) | Command::Tuner | Command::Ask | Command::Back
        );
        if covered && moves_view {
            continue;
        }
        if command == Command::Back && !goes_back(studio, state) {
            continue;
        }
        if ctx.input_mut(|i| pressed(i, modifiers, key)) {
            run(command, studio, state);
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

fn run(command: Command, studio: &mut Studio, state: &mut UiState) {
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
            let sound = armed_track(studio).map(|t| &t.patch);
            if sound.is_none_or(|sound| is_empty_place(sound, n - 1)) {
                // There is nothing to switch, and nobody would find out what Undo has to take back.
                return;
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
    use crate::ui::tests::{full_board, Stage};
    use eframe::egui::Event;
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
        s.key(Modifiers::NONE, Key::Num1);
        assert!(off(&mut s)[0]);
    }
}
