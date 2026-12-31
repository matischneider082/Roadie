//! What a request does to the song. [`said`] reads it, and [`unsure`] answers what was not understood.
//!
//! Every word has to be understood before the song is touched, because a wrong guess is worse than a question.

mod said;
#[cfg(test)]
mod tests;
mod unsure;

use super::{effects, guide, timing, Step};
use crate::listen;
use rh_model::{
    fader_gain, Action, Category, Cycle, GrooveInfo, Mix, Patch, Project, SessionView, Tick, Track,
    MACRO_NAMES, MAX_TRACKS,
};
use rh_session::Session;
use said::{Much, Named, Request, Said, Unit, Way, Whose, Word};

type Plan = Result<Vec<Step>, String>;

/// Requests in quotation marks can be sent as they are, and the browser app makes buttons of them.
const COMMANDS: &str = "\
Say it in your own words. These work, for example:

The song
“Play” “Tempo 100” “Faster” “Click on” “Loop bars 1 to 4” “Play blues backing at 96 bpm” “Undo”

A track
“Louder” “Volume −6 dB” “Mute track 1” “Solo track 1” “Pan left 20” “Check my mix”

Its sound
“More reverb” “Less echo” “Warmer” “Build an effect: warm tape echo with a little spring reverb”

What you played
“Fix my timing” “Timing as I played it”

Everything else
“How do I loop?” “The guide”";

pub(super) fn plan(session: &Session, input: &str) -> Plan {
    let desk = Desk {
        view: session.view(),
        playing: session.is_playing(),
    };
    let request = Request::new(input);
    let words: Vec<&str> = request.words.iter().map(String::as_str).collect();
    if let Some(page) = guide::page(input) {
        return Err(page);
    }
    if !request.is_question {
        if let Some(plan) = desk.understand(&words) {
            return plan;
        }
    }
    Err(match request.asks || request.is_question {
        true => unsure::question(&desk, input, &words),
        false => unsure::answer(&desk, input, &words),
    })
}

/// The song as a request finds it.
struct Desk<'a> {
    view: &'a SessionView,
    playing: bool,
}

impl<'a> Desk<'a> {
    fn song(&self) -> &'a Project {
        &self.view.project
    }

    /// What a request does, or why it cannot be done. `None` when some of it was not understood.
    fn understand(&self, words: &[&str]) -> Option<Plan> {
        let p = self.song();
        if let Some(plan) = self.phrase(words) {
            return Some(plan);
        }
        if let Some((from, to)) = said::bars(words) {
            return Some(one(cycle_bars(p, from, to)));
        }
        if let Some(said) = said::read(p, words) {
            if let Some(plan) = self.release(&said) {
                return Some(plan);
            }
            if let Some(step) = self.change(&said, words) {
                return Some(one(step));
            }
        }
        if let Some(plan) = self.backing(words) {
            return Some(plan);
        }
        let (rest, track) = said::without_track(p, words);
        if let Some(strength) = timing::wanted(&rest) {
            let track = self.track(&track, words);
            return Some(one(
                track.and_then(|track| timing::fix(track, p.tempo, strength))
            ));
        }
        effects::wanted(&rest.join(" ")).map(|wanted| one(self.effect(wanted, &track, words)))
    }

    fn commands(&self) -> String {
        match self.has_drum_part() {
            // There is only one drummer.
            true => COMMANDS.replace("Play blues backing at 96 bpm", "Play backing"),
            false => COMMANDS.into(),
        }
    }

    fn drums(&self) -> impl Iterator<Item = &'a Track> + Clone {
        let tracks = self.song().tracks.iter();
        tracks.filter(|t| t.patch.category == Category::Drums)
    }

    fn has_drum_part(&self) -> bool {
        self.drums().any(|t| !t.regions.is_empty())
    }

    /// What only means something as a whole.
    fn phrase(&self, words: &[&str]) -> Option<Plan> {
        let rewind = || Step::new("rewind", Action::Rewind, "Back to the start.");
        let from_the_start = || match self.playing {
            true => Ok(vec![rewind()]),
            false => Ok(vec![rewind(), play()]),
        };
        Some(match words {
            [] | ["help" | "commands" | "hello" | "hi" | "hey" | "roadie"] | ["help", "me"] => {
                Err(self.commands())
            }
            ["thanks"] | ["thank", "you"] => Err("You’re welcome.".into()),
            ["check", "mix"] | ["check", "my" | "the", "mix"] | ["mix", "check"] => {
                Err(check_mix(self.view))
            }
            ["undo", rest @ ..] if said::is_the_last(rest) => one(self.undo()),
            ["take", "that" | "it" | "this", "back"] => one(self.undo()),
            ["redo", rest @ ..] if said::is_the_last(rest) => one(match self.view.can_redo {
                true => Ok(Step::new("redo", Action::Redo, "Done again.")),
                false => Err("There’s nothing to redo.".into()),
            }),
            ["rewind"] => Ok(vec![rewind()]),
            ["restart"] | ["restart", "it"] | ["restart", "the", "song"] | ["start", "over"] => {
                from_the_start()
            }
            ["go" | "jump" | "skip", "to", "bar", n] | ["bar", n] => {
                self.seek(said::number(n)?, false)
            }
            [play @ .., "from" | "at", "bar", n] if is_play(play) => {
                self.seek(said::number(n)?, true)
            }
            [go @ .., "start" | "beginning" | "top"] => {
                match go.strip_suffix(&["the"]).unwrap_or(go) {
                    ["to"]
                    | ["back" | "go" | "jump" | "rewind", "to"]
                    | ["go" | "jump", "back", "to"] => Ok(vec![rewind()]),
                    [play @ .., "from" | "at"] if is_play(play) => from_the_start(),
                    _ => return None,
                }
            }
            _ => return None,
        })
    }

    fn seek(&self, bar: f32, starts: bool) -> Plan {
        if !BARS.contains(&bar) || bar.fract() != 0.0 {
            return Err("Bars count from 1, like this:\n“Go to bar 5”".into());
        }
        let tick = (bar as Tick - 1) * self.song().time_sig.bar_ticks();
        let mut steps = vec![Step::new(
            "seek",
            Action::Seek { tick },
            format!("At bar {bar}."),
        )];
        if starts && !self.playing {
            steps.push(play());
        }
        Ok(steps)
    }

    /// "Unmute everything", and "unsolo", which without a name can only mean every track.
    fn release(&self, said: &Said) -> Option<Plan> {
        let is_on: fn(&&Track) -> bool = match (said.deed?, &said.track.whose) {
            (Word::Unsolo, Whose::Song | Whose::Nobody) => |t| t.mix.solo,
            (Word::Unmute, Whose::Song) => |t| t.mix.mute,
            _ => return None,
        };
        if said.thing.is_some() || !said.is_plain() {
            return None;
        }
        let deed = said.deed?;
        let steps = self
            .song()
            .tracks
            .iter()
            .filter(is_on)
            .map(|t| switched(t, deed));
        Some(match steps.collect::<Result<Vec<_>, _>>() {
            Ok(none) if none.is_empty() => Err(match deed {
                Word::Unsolo => "No track is soloed.".into(),
                _ => "No track is muted.".into(),
            }),
            steps => steps,
        })
    }

    fn undo(&self) -> Result<Step, String> {
        if !self.view.can_undo {
            return Err("There’s nothing to undo.".into());
        }
        let what = lower(&self.view.undo_label);
        Ok(Step::new("undo", Action::Undo, format!("Undone: {what}.")))
    }

    /// One change that was read word by word. `None` when the words do not make sense together.
    fn change(&self, said: &Said, words: &[&str]) -> Option<Result<Step, String>> {
        use Word::*;
        let p = self.song();
        let is_song = !said.track.is_one_track();
        let is_plain = said.is_plain();
        let is_named = said.track.whose != Whose::Nobody;
        // "Turn it up" can only be how loud it is.
        let is_turned = is_named || matches!(said.carrier, "turn" | "bring");
        let has_unit = |unit| said.number.is_some_and(|n| n.unit == unit);
        Some(match (said.thing, said.deed) {
            (Some(Tempo), None | Some(Up | Down | More | Less | Faster | Slower))
            | (None, Some(Faster | Slower))
                if is_song =>
            {
                tempo(p.tempo, said.way()?)?
            }
            (None, None) if is_song && has_unit(Unit::Bpm) => tempo(p.tempo, said.way()?)?,

            (Some(Click), Some(On | Play)) if is_song && is_plain => click(p, true),
            (Some(Click), Some(Off | Stop | Mute)) if is_song && is_plain => click(p, false),
            (Some(Click), _) if is_song => level(p.metronome.volume, said.way()?)?.map(|volume| {
                let mut metronome = p.metronome;
                metronome.volume = volume;
                let action = Action::SetMetronome { metronome };
                Step::new("set_click", action, told("The click", volume, said))
            }),
            (Some(Cycle), Some(on @ (On | Off))) if is_song && is_plain => {
                let mut cycle = p.cycle;
                let was_on = std::mem::replace(&mut cycle.on, on == On);
                let now = on_off(cycle.on);
                match was_on == cycle.on {
                    true => Err(format!("Cycle is {now} already.")),
                    false => {
                        let action = Action::SetCycle { cycle };
                        Ok(Step::new("set_cycle", action, format!("Cycle {now}.")))
                    }
                }
            }

            (Some(Main), _) if is_song => self.main(said)?,
            (Some(Volume), _) | (None, Some(Louder | Quieter)) => self.volume(said, words)?,
            (None, Some(Up | Down)) if is_turned => self.volume(said, words)?,
            (None, None) if is_named && said.is_level() => self.volume(said, words)?,

            (Some(Pan), _) => self.pan(said, words)?,
            (None, Some(Left | Right | Centre)) if said.track.is_one_track() => {
                self.pan(said, words)?
            }
            (Some(Control(index)), Some(on @ (On | Off))) if is_plain => {
                self.switch_unit(index, on == On, said, words)?
            }
            (Some(Control(index)), _) => self.control(index, 0.1, said.way()?, said, words)?,
            (None, Some(deed @ (Warmer | Brighter))) if said.number.is_none() => {
                let side = if deed == Warmer { -1.0 } else { 1.0 };
                self.control(0, 0.12, Way::Step(side, said.much), said, words)?
            }

            (None, Some(deed @ (Mute | Unmute | Solo | Unsolo)))
                if is_plain && (is_named || said.carrier.is_empty()) =>
            {
                self.switch(deed, said, words)
            }
            (None, Some(On)) if is_plain && said.track.is_one_track() => {
                self.switch(Unmute, said, words)
            }
            (None, Some(Off)) if is_plain && said.track.is_one_track() => {
                self.switch(Mute, said, words)
            }

            (None, Some(Play)) if is_plain && is_song => match self.playing {
                true => Err("Already playing.".into()),
                false => Ok(play()),
            },
            (None, Some(Stop)) if is_plain && (is_song || said.track.words.contains("backing")) => {
                match self.playing {
                    true => Ok(Step::new(
                        "stop_playback",
                        Action::PlayStop,
                        "Stopped playback.",
                    )),
                    false => Err("Already stopped.".into()),
                }
            }
            _ => return None,
        })
    }

    fn main(&self, said: &Said) -> Option<Result<Step, String>> {
        let volume = level(self.song().master_volume, said.way()?)?;
        Some(volume.map(|volume| {
            let action = Action::SetMaster { volume };
            Step::new("set_master", action, told("Main", volume, said))
        }))
    }

    fn volume(&self, said: &Said, words: &[&str]) -> Option<Result<Step, String>> {
        // Main is how loud all of it is.
        if said.track.whose == Whose::Song {
            return self.main(said);
        }
        let way = said.way()?;
        // Whether the words make sense at all does not depend on the track.
        let _ = level(0.5, way)?;
        Some(self.track(&said.track, words).and_then(|track| {
            let volume = level(track.mix.volume, way).expect("the same words")?;
            let mix = Mix {
                volume,
                ..track.mix
            };
            Ok(mixed(track, mix, told(&track.name, volume, said)))
        }))
    }

    fn pan(&self, said: &Said, words: &[&str]) -> Option<Result<Step, String>> {
        let (side, word) = match said.deed? {
            Word::Left => (-1.0, "left"),
            Word::Right => (1.0, "right"),
            Word::Centre if said.is_plain() => (0.0, ""),
            _ => return None,
        };
        let far = match said.number {
            _ if side == 0.0 => Ok(0.0),
            None => {
                let whom = match said.track.words.as_str() {
                    "" => String::new(),
                    words => format!("{words} "),
                };
                Err(format!(
                    "How far? This is a little, and all the way:\n“Pan {whom}{word} 30” “Pan {whom}{word} 100”"
                ))
            }
            Some(n) if matches!(n.unit, Unit::Bare | Unit::Percent) => percent(n.value),
            Some(_) => return None,
        };
        Some(self.track(&said.track, words).and_then(|track| {
            let name = &track.name;
            let mix = Mix {
                pan: side * far?,
                ..track.mix
            };
            let result = match mix.pan {
                0.0 => format!("Centred {name}."),
                pan => format!("Panned {name} {word} {:.0}%.", pan.abs() * 100.0),
            };
            Ok(mixed(track, mix, result))
        }))
    }

    fn switch(&self, deed: Word, said: &Said, words: &[&str]) -> Result<Step, String> {
        switched(self.track(&said.track, words)?, deed)
    }

    /// One of the six sliders. A `step` is what "more" is.
    fn control(
        &self,
        index: u8,
        step: f32,
        way: Way,
        said: &Said,
        words: &[&str],
    ) -> Option<Result<Step, String>> {
        if matches!(way, Way::To(_, unit) | Way::By(_, unit) if !matches!(unit, Unit::Bare | Unit::Percent))
        {
            return None;
        }
        Some(self.track(&said.track, words).and_then(|track| {
            let now = heard(&track.patch, index);
            let value = match way {
                Way::To(value, _) => percent(value)?,
                Way::By(by, _) => now + by / 100.0,
                Way::Step(sign, much) => now + sign * step * times(much),
            };
            Ok(set_control(track, index, value.clamp(0.0, 1.0)))
        }))
    }

    /// "Turn the reverb off", and on again.
    fn switch_unit(
        &self,
        index: u8,
        on: bool,
        said: &Said,
        words: &[&str],
    ) -> Option<Result<Step, String>> {
        let effect = match (index, on) {
            // A tone is never off, and what Drive, Motion and Sustain are when they are on is nowhere to be read.
            (0, _) => return None,
            (_, false) => None,
            (said::SPACE, true) => Some("add reverb"),
            (said::ECHO, true) => Some("add echo"),
            _ => return None,
        };
        Some(self.track(&said.track, words).and_then(|track| {
            let now = heard(&track.patch, index);
            match effect {
                None => Ok(set_control(track, index, 0.0)),
                Some(_) if now > 0.0 => Err(format!(
                    "{} is on already, at {:.0}% on {}.",
                    MACRO_NAMES[index as usize],
                    now * 100.0,
                    track.name
                )),
                Some(effect) => {
                    let wanted = effects::wanted(effect).expect("it is in the list");
                    build(track, wanted)
                }
            }
        }))
    }

    fn effect(
        &self,
        wanted: effects::Wanted,
        track: &Named,
        words: &[&str],
    ) -> Result<Step, String> {
        build(self.track(track, words)?, wanted)
    }

    /// The track that is meant, or a question that names those there are.
    fn track(&self, named: &Named<'a>, words: &[&str]) -> Result<&'a Track, String> {
        let p = self.song();
        let instead = |name: &str| quoted(&instead(words, &named.words, name));
        match &named.whose {
            Whose::Track(track) => Ok(track),
            Whose::Nobody | Whose::This => {
                let armed = self.view.armed;
                let track = p.tracks.iter().find(|t| Some(t.id) == armed);
                track.ok_or_else(|| {
                    "Choose a track first, or give its number, like “Mute track 2”.".into()
                })
            }
            Whose::Several(tracks) => {
                let all: Vec<String> = tracks.iter().map(|t| instead(&self.name(t))).collect();
                Err(format!("Which one do you mean?\n{}", all.join(" ")))
            }
            Whose::Song => Err(format!(
                "That works on one track at a time, for example:\n{}",
                instead("track 1")
            )),
            Whose::Missing => {
                let names: Vec<&str> = p.tracks.iter().map(|t| t.name.as_str()).collect();
                let there = match names.as_slice() {
                    [] => "This song has none yet.".to_owned(),
                    [one] => format!("This song has {one}."),
                    [all @ .., last] => format!("This song has {} and {last}.", all.join(", ")),
                };
                let said: Vec<&str> = named.words.split(' ').collect();
                let said = said.strip_prefix(&["the"]).unwrap_or(&said);
                let help = match said::kind(said) {
                    Some(Category::Drums) => "\n“Add a drummer”",
                    _ => "",
                };
                Err(format!("There is no such track. {there}{help}"))
            }
        }
    }

    /// What to call a track so that it cannot be mistaken for another.
    fn name(&self, track: &Track) -> String {
        let tracks = &self.song().tracks;
        let same = |t: &&Track| t.name.eq_ignore_ascii_case(&track.name);
        match tracks.iter().filter(same).count() {
            1 => track.name.clone(),
            _ => {
                let index = tracks.iter().position(|t| t.id == track.id);
                format!("track {}", index.unwrap_or(0) + 1)
            }
        }
    }

    /// "Play blues backing at 96 bpm", "add a drummer". `None` when it is about something else.
    fn backing(&self, words: &[&str]) -> Option<Plan> {
        let (starts, rest) = match words {
            ["play" | "start", rest @ ..] => (true, rest),
            ["add" | "give", rest @ ..] => (false, rest),
            _ => return None,
        };
        let (rest, bpm) = match rest {
            [rest @ .., "at", n, "bpm"] | [rest @ .., "at", n] => (rest, Some(said::number(n)?)),
            _ => (rest, None),
        };
        let style: Vec<&str> = match rest {
            [style @ .., "backing", "track"]
            | [style @ .., "backing" | "drums" | "drummer" | "beat"] => style,
            _ => return None,
        }
        .iter()
        .copied()
        .filter(|w| !matches!(*w, "a" | "the" | "some" | "me" | "my"))
        .collect();
        // "Add echo to the drums" is about something else.
        let is_style = |w: &&str| !said::is_small(w) && !said::is_command(w) && !effects::knows(w);
        let style_id = style.join("-");
        let is_known = style.is_empty() || pattern(&style_id).is_some();
        let is_one = is_known || style.len() < 3 && style.iter().all(is_style);
        is_one.then(|| self.play_backing(&style_id, starts, bpm))
    }

    fn play_backing(&self, style: &str, starts: bool, bpm: Option<f32>) -> Plan {
        let p = self.song();
        if bpm.is_some_and(|bpm| !(40.0..=240.0).contains(&bpm)) {
            return Err("Choose a tempo from 40 to 240 bpm.".into());
        }
        let has_part = self.has_drum_part();
        if has_part && (!starts || !style.is_empty()) {
            return Err(
                "There’s a drum part already. You can edit it in Arrange, or hear it:\n“Play backing”"
                    .into(),
            );
        }
        let Some(groove) = pattern(style) else {
            return Err(format!(
                "I do not know a {} backing. These work, for example:\n“Play blues backing” “Play soul backing” “Play jazz backing” “Play country backing” “Play bossa backing”",
                style.replace('-', " ")
            ));
        };
        let mut steps = vec![];
        if !has_part {
            if self.drums().next().is_none() && p.tracks.len() >= MAX_TRACKS {
                return Err("There’s no free track for a drummer.".into());
            }
            let start = if p.cycle.on { p.cycle.start } else { 0 };
            steps.push(Step::new(
                "add_drummer",
                Action::AddGroove {
                    groove: groove.id.clone(),
                    start,
                    bars: 8,
                },
                format!("Added eight bars of {}.", groove.name),
            ));
        }
        if let Some(bpm) = bpm.filter(|bpm| *bpm != p.tempo) {
            steps.push(set_tempo(bpm));
        }
        if starts {
            let first = self.drums().flat_map(|t| &t.regions).map(|r| r.start).min();
            let tick = match p.cycle.on {
                true => p.cycle.start,
                false => first.unwrap_or(0),
            };
            steps.push(Step::new(
                "cue_backing",
                Action::Seek { tick },
                "Cued the backing.",
            ));
            if !self.playing {
                steps.push(play());
            }
        }
        Ok(steps)
    }
}

/// The drummer's pattern for a style, by a word for it or by its own name.
fn pattern(style: &str) -> Option<GrooveInfo> {
    rh_session::groove_info(match style {
        "" | "pop" | "rock" => "straight-pop",
        "blues" | "shuffle" => "blues-shuffle",
        "soul" => "slow-soul",
        "jazz" | "ballad" => "brushes-ballad",
        "dance" | "house" | "disco" => "four-on-the-floor",
        "country" => "train-beat",
        "reggae" => "one-drop",
        "metal" => "double-kick",
        id => id,
    })
}

fn one(step: Result<Step, String>) -> Plan {
    step.map(|step| vec![step])
}

/// Mute and solo, on and off.
fn switched(track: &Track, deed: Word) -> Result<Step, String> {
    let name = &track.name;
    let mut mix = track.mix;
    let (now, on, done, already) = match deed {
        Word::Mute => (&mut mix.mute, true, "Muted", "is muted already"),
        Word::Unmute => (&mut mix.mute, false, "Unmuted", "is not muted"),
        Word::Solo => (&mut mix.solo, true, "Soloed", "is soloed already"),
        _ => (&mut mix.solo, false, "Ended solo on", "is not soloed"),
    };
    match std::mem::replace(now, on) == on {
        true => Err(format!("{name} {already}.")),
        false => Ok(mixed(track, mix, format!("{done} {name}."))),
    }
}

/// "Play", "play it" and "start the song".
fn is_play(words: &[&str]) -> bool {
    matches!(words, ["play" | "start", rest @ ..] if rest.iter().all(|w| matches!(*w, "it" | "the" | "song")))
}

fn play() -> Step {
    Step::new("start_playback", Action::PlayStop, "Started playback.")
}

fn mixed(track: &Track, mix: Mix, result: String) -> Step {
    let track = track.id;
    Step::new("change_track", Action::SetMix { track, mix }, result)
}

fn click(p: &Project, on: bool) -> Result<Step, String> {
    let mut metronome = p.metronome;
    match std::mem::replace(&mut metronome.on, on) == on {
        true => Err(format!("The click is {} already.", on_off(on))),
        false => {
            let action = Action::SetMetronome { metronome };
            Ok(Step::new(
                "set_click",
                action,
                format!("Click {}.", on_off(on)),
            ))
        }
    }
}

fn on_off(on: bool) -> &'static str {
    if on {
        "on"
    } else {
        "off"
    }
}

/// Bars that can be said.
const BARS: std::ops::RangeInclusive<f32> = 1.0..=999.0;

fn cycle_bars(p: &Project, from: f32, to: f32) -> Result<Step, String> {
    if from > to
        || [from, to]
            .iter()
            .any(|n| !BARS.contains(n) || n.fract() != 0.0)
    {
        return Err("Bars count from 1, like this:\n“Loop bars 1 to 4”".into());
    }
    let bar = p.time_sig.bar_ticks();
    let cycle = Cycle {
        on: true,
        start: (from as Tick - 1) * bar,
        end: to as Tick * bar,
    };
    let result = match from == to {
        true => format!("Cycle on, over bar {from}."),
        false => format!("Cycle on, from bar {from} to bar {to}."),
    };
    Ok(Step::new("set_cycle", Action::SetCycle { cycle }, result))
}

fn set_tempo(bpm: f32) -> Step {
    let result = format!("Tempo set to {bpm} bpm.");
    Step::new("set_tempo", Action::SetTempo { bpm }, result)
}

/// The slowest and the fastest a song can be.
const TEMPO: (f32, f32) = (30.0, 300.0);

fn tempo(now: f32, way: Way) -> Option<Result<Step, String>> {
    let (slowest, fastest) = TEMPO;
    let bpm = match way {
        Way::To(bpm, Unit::Bare | Unit::Bpm) => bpm,
        Way::By(by, Unit::Bare | Unit::Bpm) => now + by,
        Way::By(by, Unit::Percent) => now * (1.0 + by / 100.0),
        Way::Step(sign, much) => {
            let step = match much {
                Much::Little => 2.0,
                Much::Usual => 5.0,
                Much::Lot => 15.0,
            };
            (now + sign * step).clamp(slowest, fastest)
        }
        _ => return None,
    };
    let bpm = (bpm * 10.0).round() / 10.0;
    Some(match (slowest..=fastest).contains(&bpm) {
        true => Ok(set_tempo(bpm)),
        false => Err(format!("Choose a tempo from {slowest} to {fastest} bpm.")),
    })
}

fn times(much: Much) -> f32 {
    match much {
        Much::Little => 0.5,
        Much::Usual => 1.0,
        Much::Lot => 2.0,
    }
}

fn percent(value: f32) -> Result<f32, String> {
    match (0.0..=100.0).contains(&value) {
        true => Ok(value / 100.0),
        false => Err("Choose a value from 0 to 100.".into()),
    }
}

/// Where a fader ends up. `None` when it cannot be about one.
fn level(now: f32, way: Way) -> Option<Result<f32, String>> {
    let to = match way {
        Way::To(db, Unit::Db) | Way::By(db, Unit::Db) => {
            let from = if matches!(way, Way::By(..)) {
                in_db(now)
            } else {
                0.0
            };
            if from + db > LOUDEST {
                return Some(Err("The faders go up to +6 dB.".into()));
            }
            fader(from + db)
        }
        Way::To(value, Unit::Bare | Unit::Percent) => match percent(value) {
            Ok(value) => value,
            Err(range) => {
                let range = range.trim_end_matches('.');
                return Some(Err(format!(
                    "{range}, or say it in decibels, like “Volume −6 dB”."
                )));
            }
        },
        Way::By(by, Unit::Bare | Unit::Percent) => now + by / 100.0,
        Way::Step(sign, much) => now + sign * 0.1 * times(much),
        _ => return None,
    };
    Some(Ok(to.clamp(0.0, 1.0)))
}

/// Decibels at the top of a fader.
const LOUDEST: f32 = 6.0;

fn in_db(volume: f32) -> f32 {
    20.0 * fader_gain(volume).log10()
}

/// The other way round than [`fader_gain`].
fn fader(db: f32) -> f32 {
    match db >= 0.0 {
        true => 0.8 + 0.2 * db / LOUDEST,
        false => 0.8 * 10f32.powf(db / 60.0),
    }
}

/// As it is written beside the faders in Mix.
fn decibels(volume: f32) -> String {
    let db = (in_db(volume) * 10.0).round() / 10.0;
    match db {
        db if db < -60.0 => "silent".into(),
        db if db > 0.0 => format!("+{db} dB"),
        db if db < 0.0 => format!("−{} dB", -db),
        _ => "0 dB".into(),
    }
}

/// Where a fader is now, in decibels, and in what it was said in.
fn told(name: &str, volume: f32, said: &Said) -> String {
    let now = match decibels(volume).as_str() {
        "silent" => return format!("{name} is silent."),
        now => now.to_owned(),
    };
    match said.number.map(|n| n.unit) {
        Some(Unit::Bare | Unit::Percent) => {
            format!("{name} at {:.0}%, which is {now}.", volume * 100.0)
        }
        _ => format!("{name} at {now}."),
    }
}

/// Where one of the six sliders is, or 0 when what it belongs to is switched off on the pedalboard.
fn heard(patch: &Patch, index: u8) -> f32 {
    let mut patch = patch.clone();
    match unit(&mut patch, index) {
        Some(true) => 0.0,
        _ => patch.macros[index as usize],
    }
}

/// Whether the unit that a slider belongs to is switched off. `None` when it belongs to all of the sound.
fn unit(patch: &mut Patch, index: u8) -> Option<&mut bool> {
    match MACRO_NAMES[index as usize] {
        "Drive" => Some(&mut patch.bypass.amp),
        "Motion" => Some(&mut patch.bypass.motion),
        "Space" => Some(&mut patch.bypass.space),
        "Echo" => Some(&mut patch.bypass.echo),
        _ => None,
    }
}

fn set_control(track: &Track, index: u8, value: f32) -> Step {
    let name = &track.name;
    let result = format!(
        "{name} · {} at {:.0}%.",
        MACRO_NAMES[index as usize],
        value * 100.0
    );
    let mut patch = track.patch.clone();
    let track = track.id;
    let action = match unit(&mut patch, index) {
        // Whoever asks for more of it wants to hear it.
        Some(is_off) if *is_off && value > 0.0 => {
            *is_off = false;
            patch.macros[index as usize] = value;
            Action::SetSound { track, patch }
        }
        _ => Action::SetMacro {
            track,
            index,
            value,
        },
    };
    Step::new("set_macro", action, result)
}

fn build(track: &Track, wanted: effects::Wanted) -> Result<Step, String> {
    let Some(mut built) = wanted.onto(&track.patch) else {
        return Err("I don’t know that effect. I know kinds of dirt, motion, echo and space, and words like “warm”, “lo-fi”, “dreamy” or “telephone”. For example:\n“Build an effect: warm tape echo with a little spring reverb”".into());
    };
    listen::level_like(&mut built.patch, &track.patch);
    let mut result = match built.units.as_slice() {
        [] => format!("{}:", track.name),
        units => format!("Built on {}: {}.", track.name, units.join(" → ")),
    };
    if !built.gone.is_empty() {
        result += &format!(" No more {}.", built.gone.join(", ").to_lowercase());
    }
    if !built.missed.is_empty() {
        result += &format!(
            " I left out what I don’t know: {}.",
            built.missed.join(", ")
        );
    }
    result += " The rest of the sound is as it was. Every part is on the Pedalboard, and Undo brings back what was there.";
    let (track, patch) = (track.id, built.patch);
    Ok(Step::new(
        "build_effect",
        Action::SetSound { track, patch },
        result,
    ))
}

fn check_mix(view: &SessionView) -> String {
    let p = &view.project;
    let solo = p.tracks.iter().any(|t| t.mix.solo);
    let mut lines = vec![format!(
        "Main at {} · {} bpm",
        decibels(p.master_volume),
        p.tempo
    )];
    for (i, t) in p.tracks.iter().enumerate() {
        let why = if t.mix.mute {
            " · muted"
        } else if solo && !t.mix.solo {
            " · another track is soloed"
        } else if t.mix.volume == 0.0 {
            " · fader down"
        } else if t.mix.solo {
            " · solo"
        } else {
            ""
        };
        let level = decibels(t.mix.volume);
        lines.push(format!("{}. {} · {level}{why}", i + 1, t.name));
    }
    let soloed = p.tracks.iter().position(|t| t.mix.solo);
    lines.push(match soloed {
        _ if p.master_volume == 0.0 => "Main is silent.\n“Main 60”".into(),
        Some(i) => format!("Only soloed tracks can be heard.\n“Unsolo track {}”", i + 1),
        None => "For the track you play:\n“Quieter” “Louder” “Pan left 20”".into(),
    });
    lines.join("\n")
}

/// "Change tempo" inside a sentence.
fn lower(label: &str) -> String {
    let mut letters = label.chars();
    match (letters.next(), letters.next()) {
        // "MIDI file" keeps its letters.
        (Some(first), second) if !second.is_some_and(char::is_uppercase) => {
            first.to_lowercase().chain(second).chain(letters).collect()
        }
        _ => label.to_owned(),
    }
}

/// A request with another name for the track.
fn instead(words: &[&str], named: &str, name: &str) -> String {
    let named: Vec<&str> = named.split(' ').collect();
    let at = words.windows(named.len()).position(|w| w == named);
    match at {
        Some(at) => [&words[..at], &[name], &words[at + named.len()..]]
            .concat()
            .join(" "),
        None => words.join(" "),
    }
}

/// A request as somebody would write it, to be sent as it is.
fn quoted(request: &str) -> String {
    let request = request
        .replace(" %", "%")
        .replace(" db", " dB")
        .replace(" -", " −");
    let mut letters = request.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    format!("“{}”", first.chain(letters).collect::<String>())
}
