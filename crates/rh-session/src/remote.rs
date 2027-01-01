//! Footswitches, knobs and the fret remote.

use crate::Session;
use rh_model::*;
use std::collections::HashMap;

/// The last value of every controller that has moved, to notice a button going down.
#[derive(Default)]
pub struct Knobs(HashMap<Trigger, f32>);

impl Knobs {
    /// Remember a value. True when a button was pressed, rather than held or let go.
    fn pressed(&mut self, trigger: Trigger, value: f32) -> bool {
        let before = self.0.insert(trigger, value).unwrap_or(0.0);
        // Program changes have no release.
        matches!(trigger, Trigger::Program { .. }) || (value > 0.5 && before <= 0.5)
    }
}

/// The macro a command moves.
fn macro_index(command: RemoteCommand) -> Option<u8> {
    use RemoteCommand::*;
    [Macro1, Macro2, Macro3, Macro4, Macro5, Macro6]
        .iter()
        .position(|c| *c == command)
        .map(|i| i as u8)
}

/// Where a sound remembers that a part of the pedalboard is switched off.
type Switch = fn(&mut Bypass) -> &mut bool;

/// The part of the pedalboard a footswitch belongs to.
fn stomp(command: RemoteCommand) -> Option<(&'static str, Switch)> {
    Some(match command {
        RemoteCommand::Stomp1 => ("Leveller", |b| &mut b.leveler),
        RemoteCommand::Stomp2 => ("Dirt", |b| &mut b.dirt),
        RemoteCommand::Stomp3 => ("Amp", |b| &mut b.amp),
        RemoteCommand::Stomp4 => ("Motion", |b| &mut b.motion),
        RemoteCommand::Stomp5 => ("Echo", |b| &mut b.echo),
        RemoteCommand::Stomp6 => ("Space", |b| &mut b.space),
        _ => return None,
    })
}

fn is_continuous(command: RemoteCommand) -> bool {
    macro_index(command).is_some() || command == RemoteCommand::TrackVolume
}

fn describe(command: RemoteCommand) -> &'static str {
    match command {
        RemoteCommand::Record => "Record",
        RemoteCommand::PlayStop => "Play and stop",
        RemoteCommand::Undo => "Undo",
        RemoteCommand::NextSound => "Next sound",
        RemoteCommand::PrevSound => "Previous sound",
        RemoteCommand::Capture => "Capture",
        RemoteCommand::ToggleCycle => "Cycle on or off",
        RemoteCommand::ToggleClick => "Click on or off",
        RemoteCommand::Rewind => "Rewind",
        RemoteCommand::NextTrack => "Next track",
        RemoteCommand::PrevTrack => "Previous track",
        RemoteCommand::TrackVolume => "Track volume",
        RemoteCommand::Tuner => "Tuner on or off",
        RemoteCommand::Stomp1 => "Leveller on or off",
        RemoteCommand::Stomp2 => "Dirt on or off",
        RemoteCommand::Stomp3 => "Amp on or off",
        RemoteCommand::Stomp4 => "Motion on or off",
        RemoteCommand::Stomp5 => "Echo on or off",
        RemoteCommand::Stomp6 => "Space on or off",
        other => macro_index(other).map_or("", |i| MACRO_NAMES[i as usize]),
    }
}

/// The sounds of the pinned song, see [`Action::SetSoundRow`].
#[derive(Default)]
pub(crate) struct SoundRow {
    presets: Vec<String>,
    /// The one that was on last, to come back to from any other sound.
    last: usize,
}

impl SoundRow {
    const LONGEST: usize = 16;

    pub fn new(mut presets: Vec<String>) -> Self {
        presets.retain(|id| crate::sounds::find(&[], id).is_some());
        presets.truncate(Self::LONGEST);
        Self { presets, last: 0 }
    }

    /// The sound that comes `offset` places after `now`, going round. From a sound that is not of the row back
    /// to where the row was left.
    fn step(&mut self, now: &str, offset: i32) -> Option<String> {
        let places = i32::try_from(self.presets.len()).ok().filter(|n| *n > 0)?;
        if let Some(here) = self.presets.iter().position(|id| id == now) {
            self.last = (here as i32 + offset).rem_euclid(places) as usize;
        }
        self.presets.get(self.last).cloned()
    }
}

impl Session {
    pub(crate) fn controller_moved(&mut self, trigger: Trigger, value: f32) -> Vec<EngineCmd> {
        if !value.is_finite() {
            return vec![];
        }
        let pressed = self.knobs.pressed(trigger, value);
        if let Some(command) = self.view.learning.take() {
            return self.learn(trigger, command);
        }
        let Some(mapping) = self.view.mappings.iter().find(|m| m.trigger == trigger) else {
            return vec![];
        };
        let command = mapping.command;
        if is_continuous(command) {
            self.turn(command, value.clamp(0.0, 1.0))
        } else if pressed {
            self.run_remote(command)
        } else {
            vec![]
        }
    }

    /// From now on `trigger` runs `command`, and nothing else: what it did until now is said along with it.
    fn learn(&mut self, trigger: Trigger, command: RemoteCommand) -> Vec<EngineCmd> {
        let ran = self.view.mappings.iter().find(|m| m.trigger == trigger);
        let ran = ran.map(|m| m.command).filter(|ran| *ran != command);
        let held_notes = self.engine_input().sustain_pedal;
        let cmds = self.change_input(|view| {
            view.mappings.retain(|m| m.trigger != trigger);
            view.mappings.push(Mapping { trigger, command });
        });
        let (name, channel) = (trigger.name(), trigger.channel());
        let mut text = format!(
            "Learned: {} on channel {channel} runs {}.",
            crate::lower_first(&name),
            describe(command)
        );
        if let Some(ran) = ran {
            text += &format!(" It no longer runs {}.", describe(ran));
        } else if held_notes && !self.engine_input().sustain_pedal {
            text += " It no longer holds notes.";
        }
        self.view.notice = Some(text);
        cmds
    }

    fn turn(&mut self, command: RemoteCommand, value: f32) -> Vec<EngineCmd> {
        let armed = self.view.armed;
        let Some(track) = self
            .view
            .project
            .tracks
            .iter()
            .find(|t| Some(t.id) == armed)
        else {
            return vec![];
        };
        let (track, mix) = (
            track.id,
            Mix {
                volume: value,
                ..track.mix
            },
        );
        self.dispatch(match macro_index(command) {
            Some(index) => Action::SetMacro {
                track,
                index,
                value,
            },
            None => Action::SetMix { track, mix },
        })
    }

    /// Press a footswitch of the pedalboard: that part of the armed track's sound goes off or on
    /// and keeps its settings. Every press is a step of its own to undo.
    fn press_stomp(&mut self, name: &str, switch: Switch) -> Vec<EngineCmd> {
        self.take_turns();
        self.view.notice = None;
        let armed = self.view.armed;
        let mut tracks = self.view.project.tracks.iter_mut();
        let Some(track) = tracks.find(|t| Some(t.id) == armed) else {
            self.view.notice = Some("Add a track first, then switch its pedals.".into());
            return vec![];
        };
        let off = switch(&mut track.patch.bypass);
        *off = !*off;
        let way = if *off { "off" } else { "on" };
        let label = format!("Turn {way} {}", crate::lower_first(name));
        self.commit(&label, None, None)
    }

    /// Run a command as if its button had been pressed.
    pub(crate) fn run_remote(&mut self, command: RemoteCommand) -> Vec<EngineCmd> {
        if let Some((name, switch)) = stomp(command) {
            return self.press_stomp(name, switch);
        }
        let step_sound = |s: &mut Self, offset| {
            let project = &s.view.project;
            let armed = project.tracks.iter().find(|t| Some(t.id) == s.view.armed);
            let Some((track, patch)) = armed.map(|t| (t.id, &t.patch)) else {
                return vec![];
            };
            // A drummer keeps to drum kits, whatever song is pinned.
            let kit = patch.category == Category::Drums;
            match s.sound_row.step(&patch.id, offset).filter(|_| !kit) {
                Some(preset) => s.dispatch(Action::SetPreset { track, preset }),
                None => s.dispatch(Action::StepPreset { track, offset }),
            }
        };
        match command {
            RemoteCommand::Record => self.dispatch(Action::ToggleRecord),
            RemoteCommand::PlayStop => self.dispatch(Action::PlayStop),
            RemoteCommand::Undo => self.dispatch(Action::Undo),
            RemoteCommand::NextSound => step_sound(self, 1),
            RemoteCommand::PrevSound => step_sound(self, -1),
            RemoteCommand::Capture => self.dispatch(Action::Capture),
            RemoteCommand::ToggleCycle => {
                let cycle = self.view.project.cycle;
                self.dispatch(Action::SetCycle {
                    cycle: Cycle {
                        on: !cycle.on,
                        ..cycle
                    },
                })
            }
            RemoteCommand::ToggleClick => {
                let metronome = self.view.project.metronome;
                let metronome = Metronome {
                    on: !metronome.on,
                    ..metronome
                };
                self.dispatch(Action::SetMetronome { metronome })
            }
            RemoteCommand::Rewind => self.dispatch(Action::Rewind),
            RemoteCommand::NextTrack => self.dispatch(Action::ArmNeighbour { offset: 1 }),
            RemoteCommand::PrevTrack => self.dispatch(Action::ArmNeighbour { offset: -1 }),
            RemoteCommand::Tuner => {
                let open = !self.view.tuner;
                self.dispatch(Action::SetTuner { open })
            }
            _ => {
                let text = format!(
                    "Turn a learned knob or pedal to change {}.",
                    describe(command)
                );
                self.view.notice = Some(text);
                vec![]
            }
        }
    }
}
