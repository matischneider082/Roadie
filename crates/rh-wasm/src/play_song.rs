//! One private module per analysis worker and one scoring instance per running player.
//! Neither instance owns the workstation Session or talks to its recording transport.
use crate::io::{json_input, reply, text, with_input};
use rh_model::{PracticeChart, PracticeCue, PracticeSettings};
use rh_practice::{Fit, Judge, Mic, Reach, Song};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;

thread_local! {
    static SONG: RefCell<Option<Song>> = const { RefCell::new(None) };
    static PCM: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
    static RUN: RefCell<Option<(Judge, Mic)>> = const { RefCell::new(None) };
}

#[no_mangle]
pub extern "C" fn rh_song_open(name_len: usize, len: usize) -> i32 {
    reply(|out| {
        let song = with_input(len, |bytes| {
            let (name, data) = bytes
                .split_at_checked(name_len)
                .ok_or("Missing song file.")?;
            Song::open(std::str::from_utf8(name).map_err(text)?, data)
        })?;
        serde_json::to_writer(out, &*song).map_err(text)?;
        SONG.replace(Some(song));
        Ok(())
    })
}

#[derive(Deserialize)]
struct Corrections {
    bpm: f32,
    offset: f64,
    notes: Vec<PracticeCue>,
}

#[derive(Deserialize)]
struct Request {
    settings: PracticeSettings,
    edits: Option<Corrections>,
}

#[no_mangle]
pub extern "C" fn rh_song_render(len: usize, rate: u32) -> i32 {
    reply(|out| {
        let req: Request = json_input(len)?;
        SONG.with_borrow_mut(|slot| {
            let song = slot.as_mut().ok_or("Open a song first.")?;
            if let Some(edits) = req.edits.filter(|_| song.estimated) {
                song.bpm = edits.bpm;
                song.offset = edits.offset;
                song.parts[0].notes = edits.notes;
            }
            let chart = song.chart(&req.settings)?;
            serde_json::to_writer(out, &chart).map_err(text)?;
            PCM.replace(song.render(&req.settings, rate)?);
            Ok(())
        })
    })
}

#[no_mangle]
pub extern "C" fn rh_song_pcm() -> *const f32 {
    PCM.with_borrow(|v| v.as_ptr())
}
#[no_mangle]
pub extern "C" fn rh_song_frames() -> usize {
    PCM.with_borrow(|v| v.len())
}
#[no_mangle]
pub extern "C" fn rh_song_release_pcm() {
    PCM.take();
}

#[no_mangle]
pub extern "C" fn rh_song_judge(len: usize) -> i32 {
    reply(|_| {
        RUN.replace(Some((Judge::new(json_input(len)?), Mic::default())));
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn rh_song_hit(time: f64, key: u8) {
    RUN.with_borrow_mut(|slot| {
        if let Some((judge, _)) = slot {
            judge.hit(time, key)
        }
    });
}

// A new PitchFinder starts its pluck counter again after a pause. Keep the run's score.
#[no_mangle]
pub extern "C" fn rh_song_reset_mic() {
    RUN.with_borrow_mut(|slot| {
        if let Some((_, mic)) = slot {
            *mic = Mic::default();
        }
    })
}

#[no_mangle]
pub extern "C" fn rh_song_hear(time: f64, pluck: u32, hz: f32, clarity: f32) {
    RUN.with_borrow_mut(|slot| {
        if let Some((judge, mic)) = slot {
            if let Some((at, key)) = mic.hear(time, pluck, hz, clarity) {
                judge.hit(at, key);
            }
        }
    });
}

#[no_mangle]
pub extern "C" fn rh_song_progress(time: f64) -> i32 {
    reply(|out| {
        RUN.with_borrow_mut(|slot| {
            let (judge, _) = slot.as_mut().ok_or("Start a song first.")?;
            serde_json::to_writer(out, &judge.advance(time)).map_err(text)
        })
    })
}

/// What there is to play on, as the page draws it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Drawn {
    Keys {
        count: u8,
        low: Option<u8>,
        only: bool,
    },
    Neck {
        open: [u8; 6],
        frets: u8,
    },
}

#[derive(Deserialize)]
struct FitRequest {
    /// Of the whole part, whichever bars are played.
    notes: Vec<PracticeCue>,
    level: u8,
    reach: Drawn,
}

#[derive(Serialize)]
struct Fitted<'a> {
    chart: &'a PracticeChart,
    low: u8,
    octaves: i8,
    folded: bool,
}

/// Brings the rest of the run within reach. Replies with the chart as it is judged from now on.
#[no_mangle]
pub extern "C" fn rh_song_fit(len: usize) -> i32 {
    reply(|out| {
        let FitRequest {
            notes,
            level,
            reach,
        } = json_input(len)?;
        let reach = match reach {
            Drawn::Keys { count, low, only }
                if (1..=128).contains(&count) && low.unwrap_or(0) < 128 =>
            {
                Reach::Keys { count, low, only }
            }
            Drawn::Neck { open, frets } if frets <= 36 && open.iter().all(|&key| key < 128) => {
                Reach::Neck { open, frets }
            }
            _ => return Err("This instrument cannot be drawn.".into()),
        };
        if level > 3
            || notes
                .iter()
                .flat_map(|note| &note.keys)
                .any(|&key| key > 127)
        {
            return Err("This part cannot be read.".into());
        }
        RUN.with_borrow_mut(|slot| {
            let (judge, _) = slot.as_mut().ok_or("Start a song first.")?;
            let fit = Fit::new(&notes, level, reach);
            judge.fit(&fit);
            let fitted = Fitted {
                chart: &judge.chart,
                low: fit.low,
                octaves: fit.octaves,
                folded: fit.folded,
            };
            serde_json::to_writer(out, &fitted).map_err(text)
        })
    })
}

/// Where the music goes on after a pause, once a bar has been counted in. 0 is the first count-in.
#[no_mangle]
pub extern "C" fn rh_song_resume(beats: u32) -> f64 {
    RUN.with_borrow_mut(|slot| {
        slot.as_mut()
            .map_or(0., |(judge, _)| judge.resume(beats.clamp(1, 16) as u8))
    })
}
