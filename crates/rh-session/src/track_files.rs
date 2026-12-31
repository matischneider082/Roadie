//! The song as one audio file for each track: who gets one, what it is called, and how loud it is.
//!
//! Put side by side in another program, the files are the mix before its limiter, see
//! [`rh_engine::render_track`]. So their levels only make sense together: if one is too loud for a file, all of
//! them are made again, quieter by the same amount. Nobody knows that before the last track has been listened
//! to, and there may be too little memory to keep them until then. That is why this hands out one file after
//! the other and may have to ask for all of them back:
//!
//! ```no_run
//! # use rh_session::{Made, Session};
//! let mut files = Session::new().track_files(48_000).unwrap();
//! let mut wav = vec![];
//! while let Some(now) = files.now() {
//!     let name = now.file;
//!     match files.make(&mut wav, || true) {
//!         Made::File => { /* keep `wav` under this name */ }
//!         Made::TooLoud => { /* throw away every file there is so far, and go on */ }
//!         Made::Stopped => return,
//!     }
//! }
//! let _ = files.summary();
//! ```

use crate::{file_names, wav};
use rh_engine::{render_track, track_frames};
use rh_model::*;
use serde::Serialize;

/// Of a song without a note that sounds.
pub const NOTHING_TO_EXPORT: &str = "There is nothing in this song to export yet.";
const NOTHING_HEARD: &str =
    "No track can be heard, so there is nothing to export. Check Mute, Solo and the faders.";
const MADE_AGAIN: &str =
    "One track is too loud for a file, so all of them are made again, a little quieter.";

/// Longest name of a track and of a song in the name of a file or a folder. 80 emoji would be more bytes than
/// Linux allows.
const NAME_CHARS: usize = 60;
const NAME_BYTES: usize = 180;

/// All files of one export. They are of the song as it was when this was made.
pub struct TrackFiles {
    song: EngineProject,
    sample_rate: u32,
    frames: usize,
    folder: String,
    files: Vec<TrackFile>,
    /// Names of the tracks without one.
    left_out: Vec<String>,
    /// Place in `files` of the one to make next.
    next: usize,
    /// The loudest sample of any track so far, before `gain`.
    loudest: f32,
    /// The same for all files. 1, unless they are being made again.
    gain: f32,
}

struct TrackFile {
    track: TrackId,
    title: String,
    name: String,
}

/// What [`TrackFiles::make`] will make.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TrackNow {
    /// Counts from 1.
    pub number: usize,
    pub of: usize,
    /// "Track 2 of 5: Molasses Bass".
    pub words: String,
    /// Why it counts from the beginning again, if it does.
    pub note: Option<&'static str>,
    /// "02 Molasses Bass.wav".
    pub file: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Made {
    File,
    /// This track or one before it is too loud for a file. None of those made so far can be used.
    TooLoud,
    /// It was told to stop, or there is nothing left to make.
    Stopped,
}

impl TrackFiles {
    /// `Err` says in plain words why there is nothing to make.
    pub(crate) fn new(
        project: &Project,
        song: EngineProject,
        sample_rate: u32,
    ) -> Result<Self, &'static str> {
        if song.tracks.iter().all(|t| t.events.is_empty()) {
            return Err(NOTHING_TO_EXPORT);
        }
        let any_solo = song.tracks.iter().any(|t| t.mix.solo);
        let main = fader_gain(song.master_volume) > 0.0;
        let (mut files, mut left_out) = (vec![], vec![]);
        for (i, (track, sound)) in project.tracks.iter().zip(&song.tracks).enumerate() {
            if main && is_heard(sound, any_solo) {
                files.push(TrackFile {
                    track: track.id,
                    title: track.name.clone(),
                    name: file_name(i + 1, &track.name),
                });
            } else {
                left_out.push(track.name.clone());
            }
        }
        if files.is_empty() {
            return Err(NOTHING_HEARD);
        }
        let stem = file_names::stem(&project.name, NAME_CHARS, NAME_BYTES);
        Ok(Self {
            frames: track_frames(&song, sample_rate as f32),
            song,
            sample_rate,
            folder: format!("{stem} tracks"),
            files,
            left_out,
            next: 0,
            loudest: 0.0,
            gain: 1.0,
        })
    }

    /// What to call the folder or the archive with all of them, without an extension.
    pub fn folder(&self) -> &str {
        &self.folder
    }

    /// The names of all files, in the order in which they are made.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.files.iter().map(|f| f.name.as_str())
    }

    /// Size of every single one.
    pub fn file_bytes(&self) -> u64 {
        wav::file_bytes(self.frames)
    }

    /// The file that is next. `None` when all are made.
    pub fn now(&self) -> Option<TrackNow> {
        let file = self.files.get(self.next)?;
        let (number, of) = (self.next + 1, self.files.len());
        Some(TrackNow {
            number,
            of,
            words: format!("Track {number} of {of}: {}", file.title),
            note: (self.gain < 1.0).then_some(MADE_AGAIN),
            file: file.name.clone(),
        })
    }

    /// Make the next file, which can take many seconds. It replaces what is in `wav`. `keep_going` is asked
    /// many times a second.
    pub fn make(&mut self, wav: &mut Vec<u8>, mut keep_going: impl FnMut() -> bool) -> Made {
        wav.clear();
        let Some(file) = self.files.get(self.next) else {
            return Made::Stopped;
        };
        // Once one is too loud, the others are only listened to, to find out how much quieter all must be.
        let again = self.gain < 1.0;
        let writing = again || self.loudest <= wav::LOUDEST;
        if writing {
            wav::begin(wav, self.frames, self.sample_rate);
        }
        let (gain, loudest) = (self.gain, &mut self.loudest);
        let rate = self.sample_rate as f32;
        let whole = render_track(&self.song, file.track, rate, |l, r| {
            for (l, r) in l.iter().zip(r) {
                *loudest = loudest.max(l.abs()).max(r.abs());
                if writing {
                    wav::push(wav, l * gain);
                    wav::push(wav, r * gain);
                }
            }
            keep_going()
        });
        if !whole {
            wav.clear();
            return Made::Stopped;
        }
        self.next += 1;
        if again || self.loudest <= wav::LOUDEST {
            return Made::File;
        }
        wav.clear();
        if self.next == self.files.len() {
            self.gain = wav::CEILING / self.loudest;
            self.next = 0;
        }
        Made::TooLoud
    }

    /// To tell the player when all are made.
    pub fn summary(&self) -> String {
        let count = self.files.len();
        let mut words = format!(
            "Made {count} audio file{}.",
            if count == 1 { "" } else { "s" }
        );
        if !self.left_out.is_empty() {
            let names = self.left_out.join(", ");
            words += &format!(" Left out, because they are silent in the mix: {names}.");
        }
        if self.gain < 1.0 {
            let db = -20.0 * self.gain.log10();
            words += &format!(
                " All files were turned down by {db:.1} dB, because one was too loud for a file."
            );
        }
        words
    }
}

/// Whether a track adds anything to the mix. Mute wins over Solo. Notes do not play a live guitar.
fn is_heard(track: &EngineTrack, any_solo: bool) -> bool {
    let mix = &track.mix;
    let sounds = |l: &Layer| l.level > 0.0 && !matches!(l.voice, VoiceParams::Live(_));
    !mix.mute
        && (mix.solo || !any_solo)
        && fader_gain(mix.volume) > 0.0
        && !track.events.is_empty()
        && track.patch.layers.iter().any(sounds)
}

/// The place on screen comes first. It keeps the order, and two tracks of one name apart.
fn file_name(place: usize, track: &str) -> String {
    let name = file_names::clean(track, NAME_CHARS, NAME_BYTES);
    let name = if name.is_empty() { "Track" } else { &name };
    format!("{place:02} {name}.wav")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_track_name_makes_a_file_name() {
        for (name, file) in [
            ("Drums", "01 Drums.wav"),
            ("CON", "01 CON.wav"),
            ("Bass / left: \"DI\"?", "01 Bass left DI.wav"),
            ("Tab\tand\nline", "01 Tab and line.wav"),
            ("Pad 1.5...", "01 Pad 1.5.wav"),
            (" . ", "01 Track.wav"),
            ("Gitarre Übung", "01 Gitarre Übung.wav"),
        ] {
            assert_eq!(file_name(1, name), file);
        }
        let long = file_name(16, &"🎸".repeat(80));
        assert!(long.starts_with("16 🎸") && long.ends_with("🎸.wav"));
        assert!(long.len() < 200, "{} bytes", long.len());
    }
}
