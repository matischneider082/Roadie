//! [`EngineStatus`] as a flat block of numbers, so reading it 60 times a second costs no JSON.
//!
//! Every value is an `f64`; that holds a tick and a 32-bit key set exactly and needs no padding.
//! `apps/web/src/core/status.ts` reads the same layout and a test keeps the two in step.
//!
//! | index    | value                                                                      |
//! |----------|----------------------------------------------------------------------------|
//! | 0        | state: 0 stopped, 1 count-in, 2 playing, 3 recording, 4 waiting            |
//! | 1        | tick                                                                       |
//! | 2        | count_in                                                                   |
//! | 3, 4     | master_peak left, right                                                    |
//! | 5..9     | keys, four 32-bit words                                                    |
//! | 9        | mode: 0 single, 1 multi, 2 MPE                                             |
//! | 10       | mode_known: 0 or 1                                                         |
//! | 11       | load                                                                       |
//! | 12       | voices                                                                     |
//! | 13..45   | 16 tracks: id, peak                                                        |
//! | 45..81   | 6 strings: on, key, fret, vel, bend, level                                 |
//! | 81       | bend_range                                                                 |
//! | 82       | high_first: 0 or 1                                                         |
//! | 83       | previewing_groove: 0 or 1                                                  |

use rh_model::*;

const TRACKS_AT: usize = 13;
const STRINGS_AT: usize = TRACKS_AT + MAX_TRACKS * 2;
const INPUT_AT: usize = STRINGS_AT + STRINGS * 6;
/// How many `f64`s a status block holds.
pub const STATUS_LEN: usize = INPUT_AT + 3;

pub type StatusBlock = [f64; STATUS_LEN];

const STATES: [TransportState; 5] = [
    TransportState::Stopped,
    TransportState::CountIn,
    TransportState::Playing,
    TransportState::Recording,
    TransportState::Waiting,
];
const MODES: [GuitarMode; 3] = [GuitarMode::Single, GuitarMode::Multi, GuitarMode::Mpe];

fn index_of<T: PartialEq>(all: &[T], value: &T) -> f64 {
    all.iter().position(|v| v == value).unwrap_or(0) as f64
}

pub fn encode(status: &EngineStatus, block: &mut StatusBlock) {
    block[0] = index_of(&STATES, &status.state);
    block[1] = status.tick;
    block[2] = status.count_in as f64;
    block[3] = status.master_peak[0] as f64;
    block[4] = status.master_peak[1] as f64;
    for (slot, word) in block[5..9].iter_mut().zip(status.keys) {
        *slot = word as f64;
    }
    block[9] = index_of(&MODES, &status.mode);
    block[10] = status.mode_known as u8 as f64;
    block[11] = status.load as f64;
    block[12] = status.voices as f64;
    let (tracks, _) = block[TRACKS_AT..STRINGS_AT].as_chunks_mut();
    for (slot, track) in tracks.iter_mut().zip(&status.tracks) {
        *slot = [track.id as f64, track.peak as f64];
    }
    block[INPUT_AT + 2] = status.previewing_groove as u8 as f64;
    block[INPUT_AT] = status.bend_range as f64;
    block[INPUT_AT + 1] = status.high_first as u8 as f64;
    let (strings, _) = block[STRINGS_AT..INPUT_AT].as_chunks_mut();
    for (slot, s) in strings.iter_mut().zip(&status.strings) {
        *slot = [
            s.on as u8 as f64,
            s.key as f64,
            s.fret as f64,
            s.vel as f64,
            s.bend as f64,
            s.level as f64,
        ];
    }
}

/// Unknown state or mode numbers fall back to the default rather than failing.
pub fn decode(block: &StatusBlock) -> EngineStatus {
    let mut status = EngineStatus {
        state: STATES.get(block[0] as usize).copied().unwrap_or_default(),
        tick: block[1],
        count_in: block[2] as u8,
        master_peak: [block[3] as f32, block[4] as f32],
        mode: MODES.get(block[9] as usize).copied().unwrap_or_default(),
        mode_known: block[10] != 0.0,
        bend_range: block[INPUT_AT] as f32,
        previewing_groove: block[INPUT_AT + 2] != 0.0,
        high_first: block[INPUT_AT + 1] != 0.0,
        load: block[11] as f32,
        voices: block[12] as u16,
        ..EngineStatus::default()
    };
    for (word, slot) in status.keys.iter_mut().zip(&block[5..9]) {
        *word = *slot as u32;
    }
    let (tracks, _) = block[TRACKS_AT..STRINGS_AT].as_chunks();
    for (track, &[id, peak]) in status.tracks.iter_mut().zip(tracks) {
        *track = TrackMeter {
            id: id as u32,
            peak: peak as f32,
        };
    }
    let (strings, _) = block[STRINGS_AT..INPUT_AT].as_chunks();
    for (s, &[on, key, fret, vel, bend, level]) in status.strings.iter_mut().zip(strings) {
        *s = StringLive {
            on: on != 0.0,
            key: key as u8,
            fret: fret as u8,
            vel: vel as u8,
            bend: bend as f32,
            level: level as f32,
        };
    }
    status
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_status_survives_the_round_trip() {
        let mut status = EngineStatus {
            state: TransportState::Waiting,
            tick: 123_456.75,
            count_in: 3,
            master_peak: [0.25, 1.5],
            keys: [u32::MAX, 1, 0x8000_0001, 0],
            mode: GuitarMode::Mpe,
            mode_known: true,
            bend_range: 48.0,
            high_first: true,
            previewing_groove: true,
            load: 0.125,
            voices: 40,
            ..EngineStatus::default()
        };
        for (i, t) in status.tracks.iter_mut().enumerate() {
            *t = TrackMeter {
                id: i as u32 + 100,
                peak: i as f32 / 16.0,
            };
        }
        for (i, s) in status.strings.iter_mut().enumerate() {
            let n = i as u8;
            *s = StringLive {
                on: n.is_multiple_of(2),
                key: 64 - n,
                fret: n,
                vel: 90 + n,
                bend: -0.5 * n as f32,
                level: 0.5,
            };
        }
        let mut block = [0.0; STATUS_LEN];
        encode(&status, &mut block);
        assert_eq!(decode(&block), status);
    }

    #[test]
    fn nonsense_numbers_fall_back_instead_of_panicking() {
        let status = decode(&[f64::NAN; STATUS_LEN]);
        assert_eq!(status.state, TransportState::Stopped);
        assert_eq!(status.mode, GuitarMode::Single);
        assert_eq!(decode(&[1e300; STATUS_LEN]).state, TransportState::Stopped);
    }
}
