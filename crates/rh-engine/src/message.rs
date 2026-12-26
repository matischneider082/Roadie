//! From [`EngineCmd`] to something the audio thread can swallow whole.
//!
//! All checking, sorting and building happens here, on the caller's thread. Numbers that make no
//! sense are pulled into range, or the command is ignored when no reasonable value exists.

use crate::{
    guests::Played,
    mixer::{recordings_for, Instrument, Recordings, Strip, LAYERS},
    sequencer::{Player, Sequence, MAX_TICK},
};
use rh_dsp::TrackSound;
use rh_model::*;
use std::any::Any;

/// A command ready for the audio thread.
pub struct EngineMsg(pub(crate) Msg);

pub(crate) enum Msg {
    Nothing,
    Load(Box<Song>),
    PutTrack(Box<Track>),
    PreviewGroove(Option<Box<Preview>>),
    RemoveTrack(TrackId),
    SetPatch(TrackId, Box<Instrument>),
    SetEvents(TrackId, Box<Sequence>),
    SetMix(TrackId, Mix),
    SetMacro(TrackId, usize, f32),
    SetTempo(f32),
    SetTimeSig(TimeSig),
    SetCycle(Cycle),
    SetMetronome(Metronome),
    SetMaster(f32),
    SetArmed(Option<TrackId>),
    SetInput(InputConfig),
    SetTuner(bool),
    Play,
    Stop,
    Record,
    RecordOnFirstNote,
    PunchOut,
    Seek(Tick),
    Panic,
    TouchOn {
        id: u32,
        key: u8,
        vel: u8,
        string: u8,
    },
    TouchBend {
        id: u32,
        semis: f32,
    },
    TouchOff {
        id: u32,
    },
    Guest(Played),
    GuestLeft(u8),
}

/// The practice drummer has a private clock and never takes a project track slot.
pub(crate) struct Preview {
    pub track: Box<Track>,
    pub clock: crate::transport::Clock,
    pub ticks: Tick,
    pub playing: bool,
}

/// Memory to free away from the audio thread.
#[derive(Default)]
pub struct Garbage(pub Option<Box<dyn Any + Send>>);

impl Garbage {
    pub(crate) fn of<T: Any + Send>(it: Box<T>) -> Self {
        Self(Some(it))
    }
    /// True when there is nothing to free, so a host need not pass it on.
    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }
}

/// Everything about one track that lives on the audio thread.
pub(crate) struct Track {
    pub id: TrackId,
    /// Only `None` in a track on its way out, whose sound has been taken to ring on.
    pub instrument: Option<Box<Instrument>>,
    pub player: Player,
    pub strip: Strip,
}

/// Tracks travel in boxes and stay in them, because unpacking one would free memory.
#[allow(clippy::vec_box)]
pub(crate) type Tracks = Vec<Box<Track>>;

/// A whole project, built and waiting to be swapped in.
pub(crate) struct Song {
    /// Always has room for [`MAX_TRACKS`].
    pub tracks: Tracks,
    pub tempo: f32,
    pub time_sig: TimeSig,
    pub cycle: Cycle,
    pub metronome: Metronome,
    pub master_volume: f32,
    pub armed: Option<TrackId>,
    pub input: InputConfig,
}

/// Check a command and build whatever it needs. Allocates; call off the audio thread, with the
/// sample rate the engine was made with.
pub fn prepare(cmd: EngineCmd, sample_rate: f32) -> EngineMsg {
    let rate = sane_rate(sample_rate);
    EngineMsg(match cmd {
        EngineCmd::Load { project } => Msg::Load(Box::new(song(project, rate))),
        EngineCmd::PutTrack { track: t } => Msg::PutTrack(track(t, rate)),
        EngineCmd::PreviewGroove {
            track: t,
            bpm,
            ticks,
        } if bpm.is_finite() && (1..=MAX_TICK).contains(&ticks) => {
            let mut track = track(t, rate);
            track.strip.retarget(false);
            track.strip.snap();
            Msg::PreviewGroove(Some(Box::new(Preview {
                track,
                clock: crate::transport::Clock::new(rate, sane_tempo(bpm)),
                ticks,
                playing: true,
            })))
        }
        EngineCmd::PreviewGroove { .. } | EngineCmd::StopGroove => Msg::PreviewGroove(None),
        EngineCmd::RemoveTrack { id } => Msg::RemoveTrack(id),
        EngineCmd::SetPatch { id, patch } => Msg::SetPatch(id, instrument(patch, rate)),
        EngineCmd::SetEvents { id, events } => Msg::SetEvents(id, Box::new(Sequence::new(&events))),
        EngineCmd::SetMix { id, mix } => Msg::SetMix(id, sane_mix(mix)),
        EngineCmd::SetMacro { id, index, value } if value.is_finite() => {
            Msg::SetMacro(id, index as usize, value.clamp(0.0, 1.0))
        }
        EngineCmd::SetTempo { bpm } if bpm.is_finite() => Msg::SetTempo(sane_tempo(bpm)),
        EngineCmd::SetTimeSig { sig } => Msg::SetTimeSig(sane_sig(sig)),
        EngineCmd::SetCycle { cycle } => Msg::SetCycle(sane_cycle(cycle)),
        EngineCmd::SetMetronome { metronome } => Msg::SetMetronome(sane_metronome(metronome)),
        EngineCmd::SetMaster { volume } if volume.is_finite() => {
            Msg::SetMaster(volume.clamp(0.0, 1.0))
        }
        EngineCmd::SetArmed { id } => Msg::SetArmed(id),
        EngineCmd::SetInput { config } => Msg::SetInput(sane_input(config)),
        EngineCmd::SetTuner { on } => Msg::SetTuner(on),
        EngineCmd::Guest {
            player,
            track,
            tick,
            later,
            hearing,
            ev,
        } => match sane_event(ev) {
            Some(ev) if is_guest(player) && tick.is_finite() => Msg::Guest(Played {
                player,
                track,
                tick: tick.clamp(0.0, MAX_TICK as f64),
                later,
                hearing,
                ev,
            }),
            _ => Msg::Nothing,
        },
        EngineCmd::GuestLeft { player } if is_guest(player) => Msg::GuestLeft(player),
        EngineCmd::Play => Msg::Play,
        EngineCmd::Stop => Msg::Stop,
        EngineCmd::Record => Msg::Record,
        EngineCmd::RecordOnFirstNote => Msg::RecordOnFirstNote,
        EngineCmd::PunchOut => Msg::PunchOut,
        EngineCmd::Seek { tick } => Msg::Seek(tick.clamp(0, MAX_TICK)),
        EngineCmd::Panic => Msg::Panic,
        EngineCmd::TouchOn {
            id,
            key,
            vel,
            string,
        } => Msg::TouchOn {
            id,
            key: key.min(127),
            vel: vel.clamp(1, 127),
            string: sane_string(string),
        },
        EngineCmd::TouchBend { id, semis } if semis.is_finite() => Msg::TouchBend {
            id,
            semis: semis.clamp(-48.0, 48.0),
        },
        EngineCmd::TouchOff { id } => Msg::TouchOff { id },
        EngineCmd::SetMacro { .. }
        | EngineCmd::SetTempo { .. }
        | EngineCmd::SetMaster { .. }
        | EngineCmd::GuestLeft { .. }
        | EngineCmd::TouchBend { .. } => Msg::Nothing,
    })
}

/// [`prepare`] for a host that has no other thread to do it on, as in a browser. It remembers what
/// every track plays with. When only the pedalboard or the levels of a sound have changed, as while a
/// knob is being turned, it builds those and no voices.
///
/// All commands for one engine have to go through the same one, in order.
pub struct Preparer {
    sample_rate: f32,
    /// What the engine has by now.
    tracks: Vec<(TrackId, Patch, Recordings)>,
}

impl Preparer {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate: sane_rate(sample_rate),
            tracks: vec![],
        }
    }

    pub fn prepare(&mut self, cmd: EngineCmd) -> EngineMsg {
        match &cmd {
            EngineCmd::Load { project } => {
                self.tracks.clear();
                for track in &project.tracks {
                    self.remember(track.id, &track.patch);
                }
            }
            EngineCmd::PutTrack { track } => self.remember(track.id, &track.patch),
            EngineCmd::RemoveTrack { id } => self.tracks.retain(|t| t.0 != *id),
            EngineCmd::SetPatch { id, patch } => {
                let patch = sane_patch(patch.clone());
                let found = recordings_for(&patch);
                let known = self.tracks.iter().find(|t| t.0 == *id);
                let has_voices = known.is_some_and(|(_, old, recordings)| {
                    *recordings == found && TrackSound::can_retune(old, &patch)
                });
                self.remember(*id, &patch);
                if has_voices {
                    let new = Instrument::pedalboard(self.sample_rate, patch, found);
                    return EngineMsg(Msg::SetPatch(*id, Box::new(new)));
                }
            }
            _ => {}
        }
        prepare(cmd, self.sample_rate)
    }

    /// Looked up before the sound is built, as [`Instrument::new`] does.
    fn remember(&mut self, id: TrackId, patch: &Patch) {
        let patch = sane_patch(patch.clone());
        let recordings = recordings_for(&patch);
        self.tracks.retain(|t| t.0 != id);
        // The engine takes no more either. In a live session the commands come from another computer, which could
        // go on naming new tracks for ever.
        if self.tracks.len() < MAX_TRACKS {
            self.tracks.push((id, patch, recordings));
        }
    }
}

/// Up to fifteen people besides the one at this computer.
fn is_guest(player: u8) -> bool {
    (1..=15).contains(&player)
}

/// `None` for numbers that mean nothing.
fn sane_event(ev: PerfEvent) -> Option<PerfEvent> {
    Some(match ev {
        PerfEvent::On {
            note,
            key,
            vel,
            string,
        } => PerfEvent::On {
            note,
            key: key.min(127),
            vel: vel.clamp(1, 127),
            string: sane_string(string),
        },
        PerfEvent::Off { note } => PerfEvent::Off { note },
        PerfEvent::Bend { note, semis } => PerfEvent::Bend {
            note,
            semis: semis.is_finite().then(|| semis.clamp(-48.0, 48.0))?,
        },
        PerfEvent::Expr { note, value } => PerfEvent::Expr {
            note,
            value: value.is_finite().then(|| value.clamp(0.0, 1.0))?,
        },
    })
}

fn sane_string(string: u8) -> u8 {
    if string as usize <= STRINGS {
        string
    } else {
        0
    }
}

fn song(project: EngineProject, rate: f32) -> Song {
    let tempo = sane_tempo(finite_or(project.tempo, 120.0));
    let mut tracks: Tracks = Vec::with_capacity(MAX_TRACKS);
    for t in project.tracks {
        if tracks.len() < MAX_TRACKS && tracks.iter().all(|other| other.id != t.id) {
            tracks.push(track(t, rate));
        }
    }
    Song {
        tracks,
        tempo,
        time_sig: sane_sig(project.time_sig),
        cycle: sane_cycle(project.cycle),
        metronome: sane_metronome(project.metronome),
        master_volume: finite_or(project.master_volume, 0.8).clamp(0.0, 1.0),
        armed: project.armed,
        input: sane_input(project.input),
    }
}

fn track(t: EngineTrack, rate: f32) -> Box<Track> {
    Box::new(Track {
        id: t.id,
        instrument: Some(instrument(t.patch, rate)),
        player: Player::new(Box::new(Sequence::new(&t.events))),
        strip: Strip::new(sane_mix(t.mix)),
    })
}

fn instrument(patch: Patch, rate: f32) -> Box<Instrument> {
    Box::new(Instrument::new(rate, sane_patch(patch)))
}

fn finite_or(x: f32, otherwise: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        otherwise
    }
}

pub(crate) fn sane_rate(rate: f32) -> f32 {
    if (8_000.0..=384_000.0).contains(&rate) {
        rate
    } else {
        48_000.0
    }
}

fn sane_tempo(bpm: f32) -> f32 {
    bpm.clamp(20.0, 400.0)
}

fn sane_sig(sig: TimeSig) -> TimeSig {
    let den = if matches!(sig.den, 1 | 2 | 4 | 8 | 16) {
        sig.den
    } else {
        4
    };
    TimeSig {
        num: sig.num.clamp(1, 32),
        den,
    }
}

fn sane_cycle(cycle: Cycle) -> Cycle {
    Cycle {
        on: cycle.on,
        start: cycle.start.clamp(0, MAX_TICK),
        end: cycle.end.clamp(0, MAX_TICK),
    }
}

fn sane_metronome(m: Metronome) -> Metronome {
    Metronome {
        count_in_bars: m.count_in_bars.min(2),
        volume: finite_or(m.volume, Metronome::default().volume).clamp(0.0, 1.0),
        ..m
    }
}

fn sane_mix(mix: Mix) -> Mix {
    Mix {
        volume: finite_or(mix.volume, Mix::default().volume).clamp(0.0, 1.0),
        pan: finite_or(mix.pan, 0.0).clamp(-1.0, 1.0),
        ..mix
    }
}

fn sane_input(config: InputConfig) -> InputConfig {
    InputConfig {
        bend_range: config
            .bend_range
            .filter(|r| r.is_finite())
            .map(|r| r.clamp(0.0, 96.0)),
        first_channel: config.first_channel.clamp(1, 16),
        tuning: config.tuning.map(|key| key.min(127)),
        ..config
    }
}

fn sane_patch(mut patch: Patch) -> Patch {
    // More are never heard, but would be kept, and so would the room they took.
    patch.layers.truncate(LAYERS);
    patch.layers.shrink_to_fit();
    for (value, neutral) in patch.macros.iter_mut().zip(NEUTRAL_MACROS) {
        *value = finite_or(*value, neutral).clamp(0.0, 1.0);
    }
    for layer in &mut patch.layers {
        layer.level = finite_or(layer.level, 1.0).clamp(0.0, 4.0);
        layer.pan = finite_or(layer.pan, 0.0).clamp(-1.0, 1.0);
    }
    let natural = PlayStyle::default();
    patch.play.glide_ms = finite_or(patch.play.glide_ms, natural.glide_ms).clamp(0.0, 10_000.0);
    patch.play.velocity_curve = finite_or(patch.play.velocity_curve, natural.velocity_curve);
    patch.play.expression = finite_or(patch.play.expression, natural.expression).clamp(0.0, 1.0);
    patch.gain_db = finite_or(patch.gain_db, 0.0).clamp(-60.0, 24.0);
    patch.shape = sane_shape(patch.shape);
    patch.dirt = Dirt {
        amount: finite_or(patch.dirt.amount, 0.5).clamp(0.0, 1.0),
        tone: finite_or(patch.dirt.tone, 0.5).clamp(0.0, 1.0),
        ..patch.dirt
    };
    patch
}

/// Validate a complete pedalboard before it reaches the audio thread.
fn sane_shape(shape: Shape) -> Shape {
    // Use the neutral patch when a host sends a non-finite control.
    let flat = Shape::default();
    let tilt = |x: f32| finite_or(x, 0.0).clamp(-1.0, 1.0);
    let share = |x: f32, otherwise: f32| finite_or(x, otherwise).clamp(0.0, 1.0);
    Shape {
        amp: shape.amp,
        // Preserve circuit choices and bound the only new continuous control at the engine boundary.
        amp_mod: shape.amp_mod,
        comp: shape.comp,
        echo_kind: shape.echo_kind,
        space_kind: shape.space_kind,
        pre_echo: shape.pre_echo,
        gate: share(shape.gate, flat.gate),
        // Forward cabinet and microphone selections unchanged into the engine.
        cab: shape.cab,
        mic: shape.mic,
        low: tilt(shape.low),
        mid: tilt(shape.mid),
        mid_hz: finite_or(shape.mid_hz, flat.mid_hz).clamp(200.0, 5000.0),
        high: tilt(shape.high),
        squash: share(shape.squash, flat.squash),
        room: share(shape.room, flat.room),
        width: share(shape.width, flat.width),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_knob_builds_no_voices() {
        let patches = rh_dsp::factory_patches();
        let (first, other) = (&patches[0], &patches[1]);
        assert!(!TrackSound::can_retune(first, other));
        let mut preparer = Preparer::new(48_000.0);
        let whole = |msg: EngineMsg| match msg.0 {
            Msg::SetPatch(1, instrument) => instrument.whole,
            _ => panic!("not a sound"),
        };
        let set = |patch: &Patch| EngineCmd::SetPatch {
            id: 1,
            patch: patch.clone(),
        };
        // Nothing is known about the track yet.
        assert!(whole(preparer.prepare(set(first))));
        let mut turned = first.clone();
        turned.shape.low = 0.4;
        turned.bypass.echo = true;
        assert!(!whole(preparer.prepare(set(&turned))));
        assert!(whole(preparer.prepare(set(other))));
        assert!(whole(preparer.prepare(set(&turned))));
        preparer.prepare(EngineCmd::RemoveTrack { id: 1 });
        assert!(whole(preparer.prepare(set(&turned))));
    }

    /// A guest in a live session gets these commands from the host's computer.
    #[test]
    fn it_remembers_no_more_tracks_than_the_engine_can_have() {
        let patch = &rh_dsp::factory_patches()[0];
        let mut preparer = Preparer::new(48_000.0);
        for id in 0..3 * MAX_TRACKS as TrackId {
            let patch = patch.clone();
            let track = EngineTrack {
                id,
                patch: patch.clone(),
                mix: Mix::default(),
                events: vec![],
            };
            preparer.prepare(match id % 2 {
                0 => EngineCmd::PutTrack { track },
                _ => EngineCmd::SetPatch { id, patch },
            });
        }
        assert_eq!(preparer.tracks.len(), MAX_TRACKS);

        // Those it knows go on as before.
        let mut turned = patch.clone();
        turned.shape.low = 0.4;
        let mut is_whole = |id| {
            let patch = turned.clone();
            match preparer.prepare(EngineCmd::SetPatch { id, patch }).0 {
                Msg::SetPatch(_, instrument) => instrument.whole,
                _ => panic!("not a sound"),
            }
        };
        assert!(!is_whole(0));
        assert!(is_whole(MAX_TRACKS as TrackId), "built in full, as if new");
        assert_eq!(preparer.tracks.len(), MAX_TRACKS);
    }

    #[test]
    fn a_sound_keeps_two_layers_however_many_arrive() {
        let mut patch = rh_dsp::factory_patches()[0].clone();
        let first = patch.layers[0].clone();
        patch.layers = vec![first.clone(); 5000];
        patch.layers[1].level = 0.25;
        let track = EngineTrack {
            id: 1,
            patch,
            mix: Mix::default(),
            events: vec![],
        };
        let mut preparer = Preparer::new(48_000.0);
        preparer.prepare(EngineCmd::PutTrack { track });
        let kept = &preparer.tracks[0].1.layers;
        assert_eq!((&kept[0], kept[1].level), (&first, 0.25));
        assert_eq!(kept.len(), 2);
        assert!(kept.capacity() < 100, "nor the room for the others");
    }

    #[test]
    fn nonsense_numbers_never_reach_the_engine() {
        let rate = 48_000.0;
        for cmd in [
            EngineCmd::SetTempo { bpm: f32::NAN },
            EngineCmd::SetMaster {
                volume: f32::INFINITY,
            },
            EngineCmd::SetMacro {
                id: 1,
                index: 0,
                value: f32::NAN,
            },
            EngineCmd::TouchBend {
                id: 1,
                semis: f32::NAN,
            },
        ] {
            assert!(matches!(prepare(cmd, rate).0, Msg::Nothing));
        }
        assert!(
            matches!(prepare(EngineCmd::SetTempo { bpm: 0.0 }, rate).0, Msg::SetTempo(b) if b == 20.0)
        );
        assert!(matches!(
            prepare(EngineCmd::Seek { tick: -5 }, rate).0,
            Msg::Seek(0)
        ));
        let sig = TimeSig { num: 0, den: 0 };
        assert!(matches!(
            prepare(EngineCmd::SetTimeSig { sig }, rate).0,
            Msg::SetTimeSig(TimeSig { num: 1, den: 4 })
        ));
        let mix = Mix {
            volume: f32::NAN,
            pan: 9.0,
            ..Mix::default()
        };
        assert!(matches!(
            prepare(EngineCmd::SetMix { id: 1, mix }, rate).0,
            Msg::SetMix(1, Mix { volume, pan, .. }) if volume == 0.8 && pan == 1.0
        ));
        let shape = sane_shape(Shape {
            amp: AmpKind::Rectifier,
            cab: CabKind::Direct,
            mic: MicKind::RoomMic,
            low: f32::NAN,
            mid_hz: 1e9,
            room: -3.0,
            width: f32::INFINITY,
            ..Shape::default()
        });
        let expected = Shape {
            amp: AmpKind::Rectifier,
            cab: CabKind::Direct,
            mic: MicKind::RoomMic,
            mid_hz: 5000.0,
            ..Shape::default()
        };
        assert_eq!(shape, expected);
    }

    // Verify cab/mic changes retune without rebuilding voices, while pickup/palm_mute rebuild voices.
    #[test]
    fn cab_mic_retunes_and_plucked_pickup_rebuilds() {
        let mut base = rh_dsp::factory_patches()
            .iter()
            .find(|p| {
                p.layers
                    .first()
                    .is_some_and(|l| matches!(l.voice, VoiceParams::Plucked(_)))
            })
            .unwrap()
            .clone();
        base.shape.cab = CabKind::Cab4x12Green;
        base.shape.mic = MicKind::Ribbon121;
        let mut preparer = Preparer::new(48_000.0);
        let set = |patch: &Patch| EngineCmd::SetPatch {
            id: 1,
            patch: patch.clone(),
        };
        let whole = |msg: EngineMsg| match msg.0 {
            Msg::SetPatch(1, instrument) => instrument.whole,
            _ => panic!("not a sound"),
        };
        assert!(whole(preparer.prepare(set(&base))));
        let mut new_cab_mic = base.clone();
        new_cab_mic.shape.cab = CabKind::Direct;
        new_cab_mic.shape.mic = MicKind::RoomMic;
        assert!(!whole(preparer.prepare(set(&new_cab_mic))));
        // Hidden mic survives engine preparation even with Direct selected.
        assert_eq!(preparer.tracks[0].1.shape.cab, CabKind::Direct);
        assert_eq!(preparer.tracks[0].1.shape.mic, MicKind::RoomMic);

        let mut new_pickup = new_cab_mic.clone();
        if let VoiceParams::Plucked(ref mut p) = new_pickup.layers[0].voice {
            p.pickup = PickupKind::HumbuckerBridge;
            p.palm_mute = 0.5;
        }
        assert!(whole(preparer.prepare(set(&new_pickup))));
    }
}
