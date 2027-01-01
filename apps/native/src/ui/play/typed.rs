//! Notes from the letters of the computer's keyboard, once somebody has switched that on. The two rows of letters are the
//! piano keys, by their place on the keyboard and not by what is printed on them, as in the browser.

use crate::studio::Studio;
use eframe::egui::{Context, Event, Id, Key, Modifiers};

pub const HINT: &str =
    "A S D F G H J K are the white keys, W E T Y U the black ones. Z and X change octave.";
/// The first of the ids of these notes. Fingers count up from 1 and never get this far, and the voices of the neck begin
/// above it.
pub const FIRST_ID: u32 = rh_session::PREVIEW_TOUCH / 2 - 0x1000;
pub const LOUDNESS: u8 = 92;

/// From the C under the A upwards.
const KEYS: [Key; 17] = [
    Key::A,
    Key::W,
    Key::S,
    Key::E,
    Key::D,
    Key::F,
    Key::T,
    Key::G,
    Key::Y,
    Key::H,
    Key::U,
    Key::J,
    Key::K,
    Key::O,
    Key::L,
    Key::P,
    Key::Semicolon,
];

/// What a letter does on the piano.
pub enum Stroke {
    /// So many half steps above the C under the A.
    Down(u8),
    Up(u8),
    Octave(i32),
}

#[derive(Clone, Copy, Default)]
struct Letters {
    on: bool,
    /// The frame in which they played the keys last.
    played: Option<u64>,
    /// The keys are to come into sight.
    wish: bool,
}

fn id() -> Id {
    Id::unique("letters that play notes")
}

fn letters(ctx: &Context) -> Letters {
    ctx.data(|d| d.get_temp(id())).unwrap_or_default()
}

fn change(ctx: &Context, change: impl FnOnce(&mut Letters)) {
    let mut letters = letters(ctx);
    change(&mut letters);
    ctx.data_mut(|d| d.insert_temp(id(), letters));
}

/// Whether letters play the keys whenever those are in sight.
pub fn is_on(ctx: &Context) -> bool {
    letters(ctx).on
}

/// Whether they do so now, as of the last frame. Then they are no shortcuts.
pub fn plays(ctx: &Context) -> bool {
    let frame = ctx.cumulative_frame_nr();
    let played = letters(ctx).played;
    is_on(ctx) && played.is_some_and(|last| last + 1 >= frame)
}

pub fn switch(ctx: &Context, studio: &mut Studio, on: bool) {
    change(ctx, |letters| letters.on = on);
    if on {
        studio.notify(HINT);
    }
}

/// On or off by a key. Whoever switches them on wants to see the keys.
pub fn toggle(ctx: &Context, studio: &mut Studio) {
    let on = !plays(ctx);
    switch(ctx, studio, on);
    change(ctx, |letters| letters.wish = on);
}

/// Whether the keys are to come into sight, once.
pub fn take_wish(ctx: &Context) -> bool {
    let wish = letters(ctx).wish;
    if wish {
        change(ctx, |letters| letters.wish = false);
    }
    wish
}

/// What the letters do in this frame. To be asked in every frame in which the keys are in sight.
pub fn strokes(ctx: &Context) -> Vec<Stroke> {
    let frame = ctx.cumulative_frame_nr();
    change(ctx, |letters| letters.played = Some(frame));
    // What is written in a field is no music, and behind a sheet nobody sees the keys.
    let free = !ctx.text_edit_focused() && ctx.memory(|m| m.top_modal_layer().is_none());
    ctx.input(|i| {
        let strokes = i.events.iter().filter_map(|event| match event {
            Event::Key {
                key,
                physical_key,
                pressed,
                repeat,
                modifiers,
            } => {
                let key = physical_key.unwrap_or(*key);
                let step = KEYS.iter().position(|k| *k == key).map(|i| i as u8);
                if !pressed {
                    return step.map(Stroke::Up);
                }
                if *repeat || !free || *modifiers != Modifiers::NONE {
                    return None;
                }
                match key {
                    Key::Z => Some(Stroke::Octave(-1)),
                    Key::X => Some(Stroke::Octave(1)),
                    _ => step.map(Stroke::Down),
                }
            }
            _ => None,
        });
        strokes.collect()
    })
}
