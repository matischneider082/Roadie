//! Positions, lengths and pitches in the words a player uses.

use rh_model::{ClipInfo, Tick, TimeSig, PPQ};

fn plural(n: i64, one: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {one}s")
    }
}

/// `Bar 5`, `Bar 5, beat 3`, or `Bar 5, beat 3 + ½` between beats.
pub fn position(tick: Tick, sig: TimeSig) -> String {
    let (bar, beat) = (sig.bar_ticks(), sig.beat_ticks());
    let rest = tick.rem_euclid(bar);
    let name = format!("Bar {}", tick.div_euclid(bar) + 1);
    if rest == 0 {
        return name;
    }
    let more = match (rest % beat) as f64 / beat as f64 {
        part if part < 0.01 => String::new(),
        part => format!(" + {}", share(part)),
    };
    format!("{name}, beat {}{more}", rest / beat + 1)
}

/// A part of a beat: `½`, or `.19` where there is no sign for it.
fn share(part: f64) -> String {
    let signs = [
        (0.25, "¼"),
        (1.0 / 3.0, "⅓"),
        (0.5, "½"),
        (2.0 / 3.0, "⅔"),
        (0.75, "¾"),
    ];
    match signs.iter().find(|(value, _)| (value - part).abs() < 0.01) {
        Some((_, sign)) => sign.to_string(),
        None => format!("{:.2}", part.min(0.99))[1..].into(),
    }
}

/// Where something is that lasts: `Bars 5 to 8`, or `Bar 5` if it is only there.
pub fn bars(start: Tick, len: Tick, sig: TimeSig) -> String {
    let bar = sig.bar_ticks();
    let first = start.div_euclid(bar) + 1;
    let last = (start + len.max(1) - 1).div_euclid(bar) + 1;
    if first == last {
        format!("Bar {first}")
    } else {
        format!("Bars {first} to {last}")
    }
}

/// `8 bars`, `2 bars, 3 beats`, `1.5 beats`, or `1/16` for less than a beat.
pub fn length(len: Tick, sig: TimeSig) -> String {
    let (bar, beat) = (sig.bar_ticks(), sig.beat_ticks());
    if len < beat {
        return fraction(len);
    }
    let bars = (len + 1) / bar;
    let rest = len - bars * bar;
    match bars {
        0 => beats(rest, sig),
        _ if rest < beat / 100 => plural(bars, "bar"),
        _ => format!("{}, {}", plural(bars, "bar"), beats(rest, sig)),
    }
}

/// How long a note is, also beyond a bar: `0.25 beats`, `1 beat`, `5.5 beats`.
pub fn beats(len: Tick, sig: TimeSig) -> String {
    let beats = (len as f64 / sig.beat_ticks() as f64 * 100.0).round() / 100.0;
    format!("{beats} beat{}", if beats == 1.0 { "" } else { "s" })
}

/// `Loudness 79 %`.
pub fn loudness(vel: u8) -> String {
    format!("Loudness {} %", (f32::from(vel) / 1.27).round())
}

/// `5 blocks`, as a player calls regions.
pub fn blocks(count: usize) -> String {
    plural(count as i64, "block")
}

/// What was copied, as the player knows it.
pub fn copied(clip: &ClipInfo) -> String {
    match (clip.section, clip.regions) {
        (true, _) if clip.name.is_empty() => "Section".into(),
        (false, count) if count != 1 || clip.name.is_empty() => blocks(count as usize),
        _ => clip.name.clone(),
    }
}

/// What pasting it does to the song that is there. It goes on from the name.
pub fn landing(clip: &ClipInfo) -> &'static str {
    match (clip.section, clip.regions) {
        (true, _) => "moves the rest later",
        (false, 1) => "replaces what is there",
        _ => "replace what is there",
    }
}

/// A note value such as `1/8`, or the nearest one.
pub fn fraction(len: Tick) -> String {
    let value = [1, 2, 4, 8, 16, 32, 64]
        .into_iter()
        .min_by_key(|v| (PPQ * 4 / v - len).abs())
        .unwrap_or(16);
    format!("1/{value}")
}

/// `+2 semitones`, `1 octave down`, `Not transposed`.
pub fn transposed(semitones: i8) -> String {
    let way = if semitones > 0 { "up" } else { "down" };
    match semitones.unsigned_abs() as i64 {
        0 => "As played".into(),
        n if n % 12 == 0 => format!("{} {way}", plural(n / 12, "octave")),
        n => format!("{} {way}", plural(n, "semitone")),
    }
}

/// `E2`; middle C is `C4`.
pub fn key(key: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!("{}{}", NAMES[key as usize % 12], key as i32 / 12 - 1)
}

pub fn is_black(key: u8) -> bool {
    matches!(key % 12, 1 | 3 | 6 | 8 | 10)
}

/// What a key plays on a drum track. The browser app has the same names in `editor/rows.ts`.
pub fn drum(key: u8) -> Option<&'static str> {
    Some(match key {
        35 => "Kick 2",
        36 => "Kick",
        37 => "Rim",
        38 => "Snare",
        39 => "Clap",
        40 => "Snare 2",
        41 => "Low tom",
        42 => "Hat",
        43 => "Low tom 2",
        44 => "Pedal hat",
        45 => "Mid tom",
        46 => "Open hat",
        47 => "Mid tom 2",
        48 => "High tom",
        49 => "Crash",
        50 => "High tom 2",
        51 => "Ride",
        52 => "China",
        53 => "Bell",
        54 => "Tambourine",
        55 => "Splash",
        56 => "Cowbell",
        57 => "Crash 2",
        59 => "Ride 2",
        60 => "High bongo",
        61 => "Low bongo",
        62 => "Mute conga",
        63 => "High conga",
        64 => "Low conga",
        70 => "Shaker",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_drum_of_the_drummers_has_a_name_that_fits_beside_its_row() {
        use crate::{theme, ui::widgets::line_width};
        let ctx = eframe::egui::Context::default();
        theme::install(&ctx);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let font = theme::label(theme::size::SMALL);
            for (key, name) in (0..128).filter_map(|key| Some((key, drum(key)?))) {
                let wide = line_width(ui.painter(), name, &font);
                assert!(
                    wide <= super::super::editor::NAME,
                    "{key}: {name} is {wide}"
                );
            }
        });
        output.textures_delta.clear();
        for groove in rh_session::catalog().grooves {
            let mut song = rh_session::Session::new();
            let template = rh_model::Template::Empty;
            song.dispatch(rh_model::Action::NewProject { template });
            let (start, bars) = (0, 4);
            let groove = groove.id;
            song.dispatch(rh_model::Action::AddGroove {
                groove: groove.clone(),
                start,
                bars,
            });
            let notes = &song.view().project.tracks[0].regions[0].notes;
            for note in notes {
                assert!(drum(note.key).is_some(), "{groove} plays {}", note.key);
            }
        }
    }

    #[test]
    fn paste_says_beforehand_what_it_will_do() {
        let clip = |name: &str, section, regions| {
            let name = name.into();
            let clip = ClipInfo {
                name,
                section,
                regions,
                len: 1,
            };
            format!("{}, {}", copied(&clip), landing(&clip))
        };
        assert_eq!(clip("Chorus", true, 5), "Chorus, moves the rest later");
        assert_eq!(clip("", true, 0), "Section, moves the rest later");
        assert_eq!(clip("Bass", false, 1), "Bass, replaces what is there");
        assert_eq!(clip("", false, 1), "1 block, replaces what is there");
        assert_eq!(clip("", false, 5), "5 blocks, replace what is there");
    }

    #[test]
    fn a_player_can_read_it() {
        let four = TimeSig::default();
        assert_eq!(position(0, four), "Bar 1");
        assert_eq!(position(PPQ * 18, four), "Bar 5, beat 3");
        assert_eq!(position(PPQ * 18 + PPQ / 2, four), "Bar 5, beat 3 + ½");
        assert_eq!(position(PPQ * 18 + PPQ / 3, four), "Bar 5, beat 3 + ⅓");
        assert_eq!(position(PPQ * 18 + 180, four), "Bar 5, beat 3 + .19");
        assert_eq!(position(PPQ * 18 + 1, four), "Bar 5, beat 3");
        assert_eq!(bars(PPQ * 16, PPQ * 16, four), "Bars 5 to 8");
        assert_eq!(bars(PPQ * 16, PPQ * 4, four), "Bar 5");
        assert_eq!(bars(0, PPQ * 4 + 1, four), "Bars 1 to 2");
        assert_eq!(
            (blocks(1), blocks(5)),
            ("1 block".into(), "5 blocks".into())
        );
        assert_eq!(length(PPQ * 32, four), "8 bars");
        assert_eq!(length(PPQ * 11, four), "2 bars, 3 beats");
        assert_eq!(length(PPQ * 23 / 2, four), "2 bars, 3.5 beats");
        assert_eq!(length(PPQ * 3 / 2, four), "1.5 beats");
        assert_eq!(length(PPQ, four), "1 beat");
        assert_eq!(length(PPQ / 4, four), "1/16");
        assert_eq!(beats(PPQ / 4, four), "0.25 beats");
        assert_eq!(beats(PPQ * 11 / 2, four), "5.5 beats");
        assert_eq!(
            (loudness(1), loudness(127)),
            ("Loudness 1 %".into(), "Loudness 100 %".into())
        );
        assert_eq!(length(1440, TimeSig { num: 6, den: 8 }), "3 beats");
        assert_eq!(transposed(-12), "1 octave down");
        assert_eq!(transposed(2), "2 semitones up");
        assert_eq!(transposed(0), "As played");
        assert_eq!(key(40), "E2");
        assert_eq!(key(60), "C4");
    }
}
