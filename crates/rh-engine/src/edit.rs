//! Changing tracks and sounds while they play.
//!
//! Every function here receives memory that was built elsewhere, swaps it in, and gives back what
//! it replaced. A replaced sound is not cut off: notes that are held go on in it until they are let
//! go, and then it rings out in [`Core::tails`].

use crate::{
    core::Core,
    message::{Garbage, Song, Track},
    mixer::{Holds, Instrument, Strip, Tail, TailId},
    sequencer::{CarriedNotes, Sequence},
};
use rh_model::{Mix, Tick, TrackId, MAX_TRACKS};

/// How long a replaced sound rings on, and then fades.
const RING_SECS: (f32, f32) = (1.2, 0.3);
/// The same when its track is gone, or when yet another sound has taken its place.
const CUT_SECS: (f32, f32) = (0.0, 0.03);
/// A new note that began this recently is caught up with instead of skipped. It covers the moment
/// a loop's last pass takes to come back from the document as a region.
const GRACE_SECS: f64 = 0.08;

impl Track {
    pub fn locate(&mut self, from: Tick) {
        if let Some(instrument) = &mut self.instrument {
            self.player.locate(from, &mut instrument.sound);
        }
    }

    pub fn run(&mut self, due: Tick) {
        if let Some(instrument) = &mut self.instrument {
            self.player.run(due, &mut instrument.sound);
        }
    }

    pub fn release(&mut self) {
        if let Some(instrument) = &mut self.instrument {
            self.player.release(&mut instrument.sound);
        }
    }
}

impl Core {
    pub fn track(&mut self, id: TrackId) -> Option<&mut Track> {
        self.tracks
            .iter_mut()
            .find(|t| t.id == id)
            .map(|t| &mut **t)
    }

    /// Replace everything and stop at the start of the song.
    pub fn load(&mut self, mut song: Box<Song>) -> Garbage {
        self.stop();
        self.end_sustained();
        self.live.disown();
        self.guests.clear();
        self.last_take = None;
        self.cut_tails(|_| true);
        std::mem::swap(&mut self.tracks, &mut song.tracks);
        // Whatever finds no room to fade out simply stays in the outgoing song.
        for old in &mut song.tracks {
            if let Some(instrument) = old.instrument.take() {
                old.instrument =
                    self.ring_out(instrument, old.id, old.strip, Holds::default(), CUT_SECS);
            }
        }
        self.set_metronome(song.metronome);
        self.transport.time_sig = song.time_sig;
        self.transport.cycle = song.cycle;
        self.set_tempo(song.tempo);
        self.transport.place(0);
        self.transport.align();
        self.live.armed = song.armed;
        self.mixer.set_master(song.master_volume);
        if self.untouched() {
            self.mixer.snap_master();
        }
        self.retarget();
        self.tracks.iter_mut().for_each(|t| t.strip.snap());
        Garbage::of(song)
    }

    pub fn put_track(&mut self, mut new: Box<Track>) -> Garbage {
        let id = new.id;
        if self.track(id).is_none() {
            return self.add_track(new);
        }
        self.set_mix(id, new.strip.mix);
        let playing = self.playing();
        let guests = &self.guests;
        let heard = |key, start| guests.are_playing(id, key, start);
        if let Some(track) = self.tracks.iter_mut().find(|t| t.id == id) {
            match (&mut track.instrument, &new.instrument) {
                (Some(old), Some(new_sound)) if old.same_voices(new_sound) => {
                    let sequence = &mut new.player.sequence;
                    track
                        .player
                        .replace(sequence, playing, &heard, &mut old.sound);
                }
                // Changing the sound starts the notes under way again, from the new sequence.
                _ => std::mem::swap(&mut track.player.sequence, &mut new.player.sequence),
            }
        }
        if let Some(instrument) = new.instrument.take() {
            new.instrument = self.swap_instrument(id, instrument);
        }
        Garbage::of(new)
    }

    fn add_track(&mut self, mut new: Box<Track>) -> Garbage {
        if self.tracks.len() >= MAX_TRACKS {
            return Garbage::of(new);
        }
        if let Some(instrument) = &mut new.instrument {
            instrument.sound.set_tempo(self.bpm);
        }
        if self.transport.rolling() {
            new.locate(self.transport.from);
        }
        self.tracks.push(new);
        self.retarget();
        if let Some(track) = self.tracks.last_mut() {
            track.strip.snap();
        }
        Garbage::default()
    }

    pub fn remove_track(&mut self, id: TrackId) -> Garbage {
        let Some(index) = self.tracks.iter().position(|t| t.id == id) else {
            return Garbage::default();
        };
        let mut old = self.tracks.remove(index);
        self.guests.forget_track(id);
        self.cut_tails(|tail| tail.track == id);
        if let Some(instrument) = old.instrument.take() {
            old.instrument = self.ring_out(instrument, id, old.strip, Holds::default(), CUT_SECS);
        }
        self.retarget();
        Garbage::of(old)
    }

    pub fn set_patch(&mut self, id: TrackId, new: Box<Instrument>) -> Garbage {
        self.swap_instrument(id, new)
            .map_or_else(Garbage::default, Garbage::of)
    }

    /// Give a track a new sound and return whatever is left over. If the new sound has the same
    /// voices and only its pedalboard, levels or macros differ, the voices stay and ring on.
    ///
    /// Notes held on the guitar, by touch, by the pedal or by a guest go on in the old sound until they
    /// are let go. Sequenced notes under way start again in the new one, because whoever changes a sound
    /// while the song plays wants to hear it. Unless nobody did: when only the recordings of the
    /// same sound have arrived, nothing may be struck again, and those notes go on in the old sound
    /// as well.
    fn swap_instrument(
        &mut self,
        id: TrackId,
        mut new: Box<Instrument>,
    ) -> Option<Box<Instrument>> {
        let bpm = self.bpm;
        let from = self.transport.rolling().then_some(self.transport.from);
        let pedal = self.live.pedal == Some(id);
        let Some(track) = self.tracks.iter_mut().find(|t| t.id == id) else {
            return Some(new);
        };
        new.sound.set_tempo(bpm);
        if let Some(current) = track.instrument.as_mut().filter(|i| i.same_voices(&new)) {
            current.become_like(&mut new);
            return Some(new);
        }
        if !new.whole {
            // Made for a sound this track does not have. Better the old sound than a wrong one.
            return Some(new);
        }
        if pedal {
            new.sound.pedal(true);
        }
        let only_recordings = track
            .instrument
            .as_ref()
            .is_some_and(|old| old.same_patch(&new));
        let mut old = track.instrument.replace(new)?;

        let own = self.live.leave_with(id, self.next_tail);
        let hands = self.guests.leave_with(id, self.next_tail) || own;
        let mut song = CarriedNotes::default();
        match from {
            Some(from) if only_recordings => song = track.player.hand_over(from, &mut old.sound),
            _ => track.player.release(&mut old.sound),
        }
        if pedal && !only_recordings {
            // Let go of what only the pedal still holds, and hold on to what the hands do.
            old.sound.pedal(false);
            old.sound.pedal(hands);
        }
        if let (Some(from), false) = (from, only_recordings) {
            track.locate(from);
        }
        let strip = track.strip;
        self.cut_tails(|tail| tail.track == id && !tail.holds.any());
        let holds = Holds {
            hands,
            foot: pedal && (only_recordings || hands),
            song,
        };
        self.ring_out(old, id, strip, holds, RING_SECS)
    }

    /// Fade out sounds that are only ringing on.
    fn cut_tails(&mut self, which: impl Fn(&Tail) -> bool) {
        let rate = self.sample_rate;
        for tail in self.tails.iter_mut().filter(|tail| which(tail)) {
            tail.hurry(CUT_SECS.1, rate);
        }
    }

    /// Let a sound ring on without a track. Hands it back if there is no room.
    fn ring_out(
        &mut self,
        instrument: Box<Instrument>,
        track: TrackId,
        strip: Strip,
        holds: Holds,
        secs: (f32, f32),
    ) -> Option<Box<Instrument>> {
        let id = self.next_tail;
        self.next_tail = id.wrapping_add(1);
        if self.tails.len() == self.tails.capacity() {
            return Some(instrument);
        }
        let rate = self.sample_rate;
        let tail = Tail::new(id, instrument, track, strip, holds, secs, rate);
        self.tails.push(tail);
        None
    }

    pub fn tail(&mut self, id: TailId) -> Option<&mut Tail> {
        self.tails.iter_mut().find(|tail| tail.id == id)
    }

    pub fn set_events(&mut self, id: TrackId, mut new: Box<Sequence>) -> Garbage {
        let playing = self.playing();
        let guests = &self.guests;
        let heard = |key, start| guests.are_playing(id, key, start);
        if let Some(track) = self.tracks.iter_mut().find(|t| t.id == id) {
            if let Some(instrument) = &mut track.instrument {
                track
                    .player
                    .replace(&mut new, playing, &heard, &mut instrument.sound);
            }
        }
        Garbage::of(new)
    }

    pub fn set_mix(&mut self, id: TrackId, mix: Mix) {
        if let Some(track) = self.track(id) {
            track.strip.mix = mix;
            self.retarget();
        }
    }

    pub fn set_macro(&mut self, id: TrackId, index: usize, value: f32) {
        if let Some(instrument) = self.track(id).and_then(|t| t.instrument.as_mut()) {
            instrument.set_macro(index, value);
        }
    }

    /// The first tick not played yet and how far back a note may still be caught.
    fn playing(&self) -> Option<(Tick, Tick)> {
        let transport = &self.transport;
        transport
            .rolling()
            .then(|| (transport.from, transport.clock.ticks_in(GRACE_SECS)))
    }

    /// Recompute every fader after a change of mix, including those of sounds ringing out.
    fn retarget(&mut self) {
        let any_solo = self.tracks.iter().any(|t| t.strip.mix.solo);
        for track in &mut self.tracks {
            track.strip.retarget(any_solo);
            for tail in self.tails.iter_mut().filter(|t| t.track == track.id) {
                tail.strip.mix = track.strip.mix;
                tail.strip.retarget(any_solo);
            }
        }
    }
}
