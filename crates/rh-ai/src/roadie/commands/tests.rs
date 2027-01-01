//! Sentences as players type them. What counts is what became of the song, and that nothing became of it when
//! Roadie was not sure.

use crate::roadie::{run, Event};
use rh_model::*;
use rh_session::Session;

/// Velvet Room, which is played, then Molasses Bass, Silver Screen Strings and Soft Shoe Brushes.
fn slow_soul() -> Session {
    let mut session = Session::new();
    session.dispatch(Action::NewProject {
        template: Template::SlowSoul,
    });
    session
}

fn ask(session: &mut Session, request: &str) -> String {
    let events = run(session, 1, request, true);
    let lines: Vec<&str> = events.iter().filter_map(Event::line).collect();
    lines.join("\n")
}

/// What is different, in a few words, or nothing.
fn changes(before: &Session, after: &Session) -> String {
    let (old, new) = (&before.view().project, &after.view().project);
    let mut said = vec![];
    if old.tempo != new.tempo {
        said.push(format!("tempo {}", new.tempo));
    }
    if old.metronome.on != new.metronome.on {
        said.push(format!(
            "click {}",
            if new.metronome.on { "on" } else { "off" }
        ));
    }
    if old.cycle != new.cycle {
        let bar = new.time_sig.bar_ticks();
        let (from, to) = (new.cycle.start / bar + 1, new.cycle.end / bar);
        said.push(match new.cycle.on {
            true => format!("cycle {from}-{to}"),
            false => "cycle off".into(),
        });
    }
    if old.master_volume != new.master_volume {
        said.push(format!("main {:.2}", new.master_volume));
    }
    if old.tracks.len() != new.tracks.len() {
        said.push(format!("{} tracks", new.tracks.len()));
    }
    for (a, b) in old.tracks.iter().zip(&new.tracks) {
        let name = b
            .name
            .split(' ')
            .next_back()
            .unwrap_or_default()
            .to_lowercase();
        if a.mix.volume != b.mix.volume {
            said.push(format!("{name} at {:.2}", b.mix.volume));
        }
        if a.mix.pan != b.mix.pan {
            said.push(format!("{name} pan {:.2}", b.mix.pan));
        }
        if a.mix.mute != b.mix.mute {
            said.push(format!(
                "{name} {}",
                if b.mix.mute { "muted" } else { "unmuted" }
            ));
        }
        if a.mix.solo != b.mix.solo {
            said.push(format!(
                "{name} {}",
                if b.mix.solo {
                    "solo"
                } else {
                    "with the others"
                }
            ));
        }
        let macros = a.patch.macros.iter().zip(&b.patch.macros);
        let moved: Vec<String> = macros
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, (_, b))| format!("{name} {} {b:.2}", MACRO_NAMES[i].to_lowercase()))
            .collect();
        let mut rest = a.patch.clone();
        rest.macros = b.patch.macros;
        match rest == b.patch {
            true => said.extend(moved),
            false => said.push(format!("{name} effect")),
        }
        if a.regions != b.regions {
            said.push(format!("{name} notes"));
        }
    }
    if before.is_playing() != after.is_playing() {
        said.push(if after.is_playing() { "plays" } else { "stops" }.into());
    }
    said.join(", ")
}

/// Every request in a song of its own. All that went wrong is told at once.
fn check(all: &[(&str, &str, &str)]) {
    let mut wrong = vec![];
    for (first, request, expected) in all {
        let mut before = slow_soul();
        if !first.is_empty() {
            ask(&mut before, first);
        }
        let mut after = slow_soul();
        if !first.is_empty() {
            ask(&mut after, first);
        }
        let told = ask(&mut after, request);
        let change = changes(&before, &after);
        if change != *expected {
            wrong.push(format!(
                "“{request}” became “{change}”, not “{expected}”: {told}"
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {}:\n{}",
        wrong.len(),
        all.len(),
        wrong.join("\n")
    );
}

#[test]
fn what_players_ask_for_is_done() {
    check(&[
        // The template plays at 86.
        ("", "Tempo 90", "tempo 90"),
        ("", "Set the tempo to 90", "tempo 90"),
        ("", "set tempo to 90 bpm", "tempo 90"),
        ("", "Tempo to 100 bpm", "tempo 100"),
        ("", "Change the tempo to 100", "tempo 100"),
        ("", "Can you set the tempo to 100?", "tempo 100"),
        ("", "Please make it 100 bpm.", "tempo 100"),
        ("", "make the tempo 100", "tempo 100"),
        ("", "100bpm", "tempo 100"),
        ("", "Tempo 35", "tempo 35"),
        ("", "Tempo 250", "tempo 250"),
        ("", "Tempo 88.5", "tempo 88.5"),
        ("", "tempo 88,5", "tempo 88.5"),
        ("Tempo 90", "make it slower", "tempo 85"),
        ("Tempo 90", "Make it a bit slower", "tempo 88"),
        ("Tempo 90", "faster", "tempo 95"),
        ("Tempo 90", "speed it up", "tempo 95"),
        ("Tempo 90", "slow it down please", "tempo 85"),
        ("Tempo 90", "10 bpm faster", "tempo 100"),
        ("Tempo 90", "slow down to 60", "tempo 60"),
        ("", "Click on", "click on"),
        ("", "Turn the click on", "click on"),
        ("", "turn on the metronome", "click on"),
        ("Click on", "Turn off the click", "click off"),
        ("Click on", "switch the metronome off please", "click off"),
        ("Click on", "stop the click", "click off"),
        ("", "Loop bars 1 to 4", "cycle 1-4"),
        ("", "loop bars 5-8", "cycle 5-8"),
        ("", "Loop from bar 3 to bar 6", "cycle 3-6"),
        ("", "loop bar 2", "cycle 2-2"),
        ("", "loop the first four bars", "cycle 1-4"),
        ("", "turn the loop off", "cycle off"),
        ("Cycle off", "turn cycle on", "cycle 1-8"),
        ("", "play", "plays"),
        ("", "play the song", "plays"),
        ("", "Could you start the song?", "plays"),
        ("Play", "stop", "stops"),
        ("Play", "stop the music", "stops"),
        ("Play", "please stop playing", "stops"),
        ("Tempo 90", "undo that", "tempo 86"),
        ("Tempo 90", "undo the last change", "tempo 86"),
        ("", "Mute the drums", "brushes muted"),
        ("", "mute the bass", "bass muted"),
        ("", "mute the strings", "strings muted"),
        ("", "Mute Molasses Bass", "bass muted"),
        ("", "mute the bass track", "bass muted"),
        ("", "mute track 2", "bass muted"),
        ("", "mute this track", "room muted"),
        ("", "turn the drums off", "brushes muted"),
        ("Mute drums", "unmute the drums", "brushes unmuted"),
        ("Mute drums", "turn the drums back on", "brushes unmuted"),
        ("", "Solo the bass", "bass solo"),
        ("Solo the bass", "unsolo the bass", "bass with the others"),
        ("", "Volume 65", "room at 0.65"),
        ("", "louder", "room at 0.90"),
        ("", "turn it down", "room at 0.70"),
        ("", "turn it up a little", "room at 0.85"),
        ("", "Turn the bass down", "bass at 0.50"),
        ("", "turn down the bass", "bass at 0.50"),
        ("", "bass louder", "bass at 0.70"),
        ("", "make the drums quieter", "brushes at 0.66"),
        ("", "make the drums a bit quieter", "brushes at 0.71"),
        ("", "raise the volume of the bass", "bass at 0.70"),
        ("", "set the bass volume to 50%", "bass at 0.50"),
        ("", "set the volume of the bass to 50", "bass at 0.50"),
        // As it is written in Mix, where 0 dB is four fifths of the way up.
        ("", "volume 0 dB", ""),
        ("", "volume -6 dB", "room at 0.64"),
        ("", "bass at -6 dB", "bass at 0.64"),
        ("", "turn the bass up 3 dB", "bass at 0.67"),
        ("", "Main 60", "main 0.60"),
        ("", "set the main volume to 60", "main 0.60"),
        ("", "turn the main volume down", "main 0.70"),
        ("", "Pan left 20", "room pan -0.20"),
        ("", "pan the bass left 20", "bass pan -0.20"),
        ("", "pan the strings 30 to the right", "strings pan 0.30"),
        ("Pan left 20", "pan centre", "room pan 0.00"),
        ("Echo 40", "less echo", "room echo 0.30"),
        ("Echo 40", "a bit less echo", "room echo 0.35"),
        ("", "reverb 40", "room space 0.40"),
        ("", "Set the reverb to 40", "room space 0.40"),
        ("", "set the reverb on the bass to 40", "bass space 0.40"),
        ("Reverb 40", "add more reverb", "room space 0.50"),
        ("Reverb 40", "turn up the reverb", "room space 0.50"),
        ("Reverb 40", "turn the reverb down", "room space 0.30"),
        ("Drive 40", "Less drive", "room drive 0.30"),
        ("Tone 50", "make it a little warmer", "room tone 0.44"),
        (
            "Tone 50 on the bass",
            "make the bass brighter",
            "bass tone 0.62",
        ),
        (
            "",
            "Can you add a digital delay to the bass?",
            "bass effect",
        ),
        ("", "can you fix my timing on the bass?", "bass notes"),
        ("", "quantize the bass", "bass notes"),
        ("", "make the bass fatter", "bass effect"),
        ("", "wider", "room effect"),
        ("", "a bit warmer and wider", "room effect"),
        ("", "can u make the bass louder", "bass at 0.70"),
        ("", "click track on", "click on"),
        ("", "tempo=120", "tempo 120"),
        ("Play", "restart", ""),
        ("", "start over", "plays"),
        ("Solo the bass", "unsolo", "bass with the others"),
        ("Solo the bass", "turn solo off", "bass with the others"),
        ("Mute the bass", "unmute everything", "bass unmuted"),
        ("", "turn on solo on the bass", "bass solo"),
        ("", "more treble", "room effect"),
        ("", "less bass on the piano", ""),
        ("", "less lows on the bass", "bass effect"),
        ("", "add echo to the drums", "brushes echo 0.40"),
        // Never less of what somebody asks to add.
        ("Reverb 60", "add some reverb", "room space 0.65"),
    ]);
}

#[test]
fn what_is_no_clear_request_changes_nothing() {
    check(&[
        // Questions.
        ("", "What key is this in?", ""),
        ("", "How do I mute drums?", ""),
        ("", "should I mute the drums?", ""),
        ("", "is the click on?", ""),
        ("", "can I change the tempo to 90", ""),
        ("", "what does solo the bass mean", ""),
        ("", "how about a bit louder", ""),
        // Complaints and wishes, which name something but not what to do.
        ("", "the click is too loud", ""),
        ("", "the drums are too quiet", ""),
        ("", "more bass", ""),
        ("", "the bass", ""),
        ("", "tempo", ""),
        ("", "somewhere around 100", ""),
        ("", "A warm electric piano in a small club", ""),
        ("", "Make it sound like a cellar bar", ""),
        ("", "a warm bass", ""),
        ("", "Write me a song", ""),
        // Half of it would be a wrong guess.
        ("", "don’t mute the drums", ""),
        ("", "do not play", ""),
        ("", "never stop", ""),
        ("Play", "stop the drums", ""),
        ("Play", "stop the loop", ""),
        ("", "mute the bass and solo the drums", ""),
        ("", "mute the click on the drums", ""),
        ("", "set the tempo of the bass to 50", ""),
        ("", "turn the bass down 40", ""),
        ("", "mute everything", ""),
        ("", "delete the bass", ""),
        ("", "undo the mute", ""),
        ("", "loop bars 0 to 4", ""),
        ("", "loop bars 1 to 4 on the bass", ""),
        ("", "tempo 900", ""),
        ("", "tempo 80 90", ""),
        ("", "volume 120", ""),
        ("", "volume 20 dB", ""),
        ("", "mute the guitar", ""),
        ("", "mute track 9", ""),
        ("", "record", ""),
        ("", "record cracks", ""),
        ("", "walk the dog", ""),
        ("", "more cowbell", ""),
        ("", "turn the lights off", ""),
        ("", "Transpose up 2", ""),
        ("", "", ""),
        ("", "?!", ""),
    ]);
}

/// What stands in quotation marks on a line of its own, to be sent as it is.
fn offers(answer: &str) -> Vec<&str> {
    let is_offer = |line: &&str| line.starts_with('“') && line.ends_with('”');
    let requests = answer
        .lines()
        .filter(is_offer)
        .flat_map(|line| line.split('“'));
    let requests = requests.filter_map(|part| part.trim_end().strip_suffix('”'));
    requests.collect()
}

/// The places in the guide that an answer leads to.
fn sources(answer: &str) -> Vec<&str> {
    let lines = answer.lines();
    lines.filter(|line| line.starts_with("Guide · ")).collect()
}

/// Requests that change nothing, what the answers have to say, and what they must not. Whatever an answer offers has
/// to work.
fn check_answers(all: &[(&str, &str, &[&str], &[&str])]) {
    let mut wrong = vec![];
    for (first, request, expected, never) in all {
        let begin = || {
            let mut session = slow_soul();
            if !first.is_empty() {
                ask(&mut session, first);
            }
            session
        };
        let mut session = begin();
        let answer = ask(&mut session, request);
        let mut say = |what: String| {
            wrong.push(format!(
                "“{request}” {what}\n    {}",
                answer.replace('\n', "\n    ")
            ))
        };
        let change = changes(&begin(), &session);
        if !change.is_empty() {
            say(format!("became “{change}”"));
        }
        for part in expected.iter().filter(|part| !answer.contains(*part)) {
            say(format!("does not say “{part}”"));
        }
        for part in never.iter().filter(|part| answer.contains(*part)) {
            say(format!("says “{part}”"));
        }
        for offer in offers(&answer) {
            let told = ask(&mut begin(), offer);
            if ["not understand", "I cannot", "already"]
                .iter()
                .any(|no| told.contains(no))
            {
                say(format!("offers “{offer}”, which does not work: {told}"));
            }
        }
        for source in sources(&answer) {
            if !ask(&mut begin(), source).contains("\n\n") {
                say(format!("names {source}, which does not open"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

const NOTHING: &str = "nothing was changed";

#[test]
#[rustfmt::skip]
fn what_was_not_understood_is_said_with_requests_that_work() {
    check_answers(&[
        // Mistyped, or with a word too many.
        ("", "mute teh bass", &[NOTHING, "Did you mean", "“Mute the bass”"], &["Guide"]),
        ("", "tempoo 100", &["“Tempo 100”"], &[]),
        ("", "turn the base down", &["“Turn the bass down”"], &[]),
        ("", "turn the volume up pls", &["“Turn the volume up”"], &[]),
        ("", "mute the bass for the intro", &["“Mute the bass”"], &[]),
        // To be read in two ways.
        ("", "turn the bass down 40", &["“Turn the bass down to 40” “Turn the bass down by 40”"], &[]),
        ("", "mute the bass and solo the drums", &["one thing at a time", "“Mute the bass” “Solo the drums”"], &[]),
        ("", "mute the bass and the drums", &["“Mute the bass” “Mute the drums”"], &[]),
        ("", "mute drums, solo bass", &["“Mute drums” “Solo bass”"], &[]),
        ("", "mute the bass & the drums", &["“Mute the bass” “Mute the drums”"], &[]),
        // What is wrong instead of what to do.
        ("", "the click is too loud", &[NOTHING, "“Click quieter”"], &[]),
        ("", "the drums are too quiet", &["“Drums louder”"], &[]),
        ("", "it is too slow", &["“Faster”"], &["“Slower”"]),
        ("", "it’s too fast", &["“Slower”"], &["“Faster”"]),
        ("", "the bass is not loud enough", &["“Bass louder”"], &[]),
        ("", "more bass", &["“Bass louder” “More lows”"], &["“Bass quieter”"]),
        ("", "less drums", &["“Drums quieter”"], &["“Drums louder”"]),
        ("", "I can’t hear the bass", &["“Bass louder”"], &["“Mute"]),
        ("Mute the bass", "I can’t hear the bass", &["“Unmute the bass”"], &[]),
        ("", "the bass needs to be louder", &["“Bass louder”"], &["Sound design", "“Bass quieter”"]),
        ("", "not enough bass", &["“Bass louder”"], &["“Bass quieter”"]),
        ("", "too much reverb", &["“Less reverb”"], &["“More reverb”"]),
        ("", "too much echo on the drums", &["“Less echo on the drums”"], &["“More echo"]),
        ("", "play only the bass", &["“Solo the bass”"], &["“Play”"]),
        ("", "mute all but the bass", &["“Solo the bass”"], &["“Mute the bass”"]),
        ("", "double the tempo", &["“Tempo 172”"], &[]),
        ("", "120", &["“Tempo 120”"], &[]),
        ("", "fix my mix", &["“Check my mix”"], &[]),
        ("", "max volume on the bass", &["“Bass at 100%”"], &["“Volume 100”"]),
        ("", "softer attack", &[NOTHING, "“Quieter” “Louder”"], &[]),
        ("", "half the volume of the drums", &["“Drums quieter” “Drums louder”"], &[]),
        ("", "no drums", &["“Mute drums”"], &[]),
        ("", "don’t mute the drums", &[NOTHING], &["“Mute the drums”"]),
        ("", "next track", &[NOTHING], &["\n\n"]),
        ("", "more bass on the piano", &["“More lows on the piano”"], &[]),
        ("", "make it tighter", &["“Fix my timing on Molasses Bass”"], &["brighter"]),
        ("", "tempo", &["“Tempo 100” “Faster” “Slower”"], &[]),
        ("", "loop", &["“Loop bars 1 to 4” “Cycle off”", "Guide · Record, loop and capture · Loop"], &[]),
        ("Play", "stop the drums", &["“Mute the drums”"], &[]),
        ("Play", "stop the loop", &["“Cycle off”"], &[]),
        ("", "stop the drums", &["“Mute the drums”"], &["“Stop”"]),
        // Part of an effect.
        ("", "Add tremolo and laser beams", &["“Build an effect: tremolo and laser beams”"], &[]),
        ("", "Play polka backing", &["There’s a drum part already.", "“Play backing”"], &["Guide"]),
        // Nothing at all of it.
        ("", "walk the dog", &["I did not understand that, and nothing was changed.", "“Tempo 100”"], &["Guide"]),
        ("", "more cowbell", &["I did not understand that, and nothing was changed.", "“Tempo 100”"], &["Guide"]),
        ("", "turn the lights off", &["I did not understand that, and nothing was changed."], &[]),
        ("", "record cracks", &["nothing was changed."], &[]),
        ("", "loop the chorus", &["“Loop bars 1 to 4”"], &["Build an effect"]),
    ]);
}

#[test]
#[rustfmt::skip]
fn what_only_a_player_can_do_leads_to_where_it_is_done() {
    let cannot = "I cannot do that for you, and nothing was changed.";
    check_answers(&[
        ("", "Transpose up 2", &[cannot, "Guide · Arrange and mix · Move things around"], &[]),
        ("", "record", &[cannot, "Guide · Record, loop and capture"], &[]),
        ("", "start recording", &["Guide · Record, loop and capture"], &[]),
        ("", "Write me a song", &[cannot, "Guide · Create a song from words"], &["“Play”"]),
        ("", "save the song", &[cannot, "Guide · Arrange and mix · Save and share"], &[]),
        ("", "export it as a wav file", &[cannot, "Guide · Arrange and mix · Save and share"], &[]),
        ("", "add a track", &[cannot, "Guide · Arrange and mix · Add tracks and a drummer"], &[]),
        ("", "add a bass", &[cannot, "Guide · Arrange and mix · Add tracks and a drummer"], &["“"]),
        ("", "stop recording", &[cannot, "Press it again when you finish"], &["“Play”"]),
        ("", "open the tuner", &[cannot, "Tap Tuner (or press T)"], &[]),
        ("", "tune my guitar", &[cannot, "Tap Tuner (or press T)"], &[]),
        ("", "export mp3", &[cannot, "Guide · Arrange and mix · Save and share"], &[]),
        ("Solo the bass", "clear solo", &[cannot, "“Unsolo”"], &[]),
        ("", "change the key to G", &["Guide · Arrange and mix · Move things around"], &["API"]),
        ("", "delete the bass", &[cannot, "“Mute the bass”"], &["louder", "Guide"]),
        ("", "play a song", &["Guide · Play a song"], &[]),
        // A new sound is made on the page beside this one.
        (
            "",
            "A warm electric piano in a small club",
            &[NOTHING, "\nSound design · “A warm electric piano in a small club”"],
            &["Guide", "“Tempo 100”"],
        ),
        ("", "Make it sound like a cellar bar", &["\nSound design · “Make it sound like a cellar bar”"], &[]),
        ("", "Deep, round bass that slides between notes", &["\nSound design · “Deep, round"], &[]),
        ("", "Strings that swell slowly behind me", &["\nSound design · “Strings that"], &[]),
        ("", "a warm bass", &["\nSound design · “a warm bass”"], &[]),
        ("", "I want a piano", &["\nSound design · “I want a piano”"], &[]),
        ("", "make it sound bigger", &["\nSound design · “make it sound bigger”"], &[]),
        ("", "like an old record", &["\nSound design · “like an old record”"], &[]),
        ("", "I want a “dirty” organ", &["\nSound design · “I want a dirty organ”"], &[]),
    ]);
}

#[test]
#[rustfmt::skip]
fn a_question_is_answered_from_the_song_or_the_guide() {
    check_answers(&[
        ("", "What's the tempo?", &["86 bpm"], &["Guide"]),
        ("Tempo 90", "How fast is this song?", &["90 bpm"], &["Guide"]),
        ("", "is the click on?", &["The click is off.\n“Click on”"], &["Guide"]),
        ("Click on", "is the metronome on", &["The click is on.\n“Click off”"], &["Guide"]),
        ("", "Is the loop on?", &["Cycle is on, from bar 1 to bar 8.\n“Cycle off”"], &["Guide"]),
        (
            "",
            "What key is this in?",
            &["I cannot tell the key or the chords", "Guide · Play and change sounds · Learn a chord or scale"],
            &["API", "“"],
        ),
        ("", "what chords are in this song?", &["I cannot tell the key or the chords"], &["“"]),
        // What Roadie can do needs no explanation.
        ("", "How do I mute the drums?", &["I can do that for you:\n“Mute the drums”"], &[]),
        ("", "how do I turn the click on?", &["I can do that for you:\n“Turn the click on”"], &[]),
        ("", "can I change the tempo to 90", &["I can do that for you:\n“Change the tempo to 90”"], &[]),
        ("", "How do I change the tempo?", &["“Tempo 100” “Faster” “Slower”"], &[]),
        ("", "how can I make the bass louder", &["“Make the bass louder”"], &[]),
        ("", "What can you do?", &["“Loop bars 1 to 4”"], &[]),
        ("", "what can I say", &["“Loop bars 1 to 4”"], &[]),
        // As a question or in two words.
        ("", "How do I loop?", &["Switch Cycle on", "Guide · Record, loop and capture · Loop"], &["I am not sure"]),
        ("", "keyboard shortcuts", &["R: Record", "Guide · Play and change sounds · Shortcuts"], &[NOTHING]),
        ("", "there are dropouts", &["Guide · When notes feel late · Clicks and gaps"], &[NOTHING]),
        ("", "no sound", &["1. Check the Main volume", "\n2. ", "Guide · Troubleshooting · No sound"], &[NOTHING]),
        ("", "can I use a normal guitar?", &["Guide · Play your real guitar"], &["Windows"]),
        ("", "there is a delay between playing and hearing", &["Guide · When notes feel late"], &["“"]),
        ("", "what does cycle mean?", &["Guide · Record, loop and capture · Loop"], &["Tell me"]),
        ("", "how is my mix?", &["Main at 0 dB", "2. Molasses Bass · −7.5 dB"], &["Guide"]),
        ("", "Which strings should I buy for my violin?", &["I am not sure", "Guide · "], &[]),
        ("", "Who won the match?", &["“The guide” “Commands”"], &["Guide · "]),
        ("", "hello", &["“Loop bars 1 to 4”"], &[NOTHING]),
        ("", "help me!", &["“Loop bars 1 to 4”"], &[NOTHING]),
        ("", "thanks", &["welcome"], &[NOTHING]),
    ]);
}

#[test]
fn everything_in_the_list_of_commands_works() {
    let list = ask(&mut slow_soul(), "Commands");
    let all = offers(&list);
    assert!(all.len() > 15, "{list}");
    for request in all {
        let told = ask(&mut slow_soul(), request);
        assert!(!told.contains("not understand"), "{request}: {told}");
    }
}

#[test]
fn the_song_can_begin_at_any_bar() {
    let mut session = slow_soul();
    let mut sent = |request: &str| -> Vec<Action> {
        let events = run(&mut session, 1, request, true);
        let deeds = events.iter().filter_map(|event| match event {
            Event::ToolCallArgs { delta, .. } => serde_json::from_str(delta).ok(),
            _ => None,
        });
        deeds.collect()
    };
    let fifth = Action::Seek {
        tick: 4 * TimeSig::default().bar_ticks(),
    };
    assert_eq!(sent("go to bar 5"), std::slice::from_ref(&fifth));
    assert_eq!(sent("back to start"), [Action::Rewind]);
    assert_eq!(sent("play from bar 5"), [fifth, Action::PlayStop]);
    assert_eq!(sent("play it from the beginning"), [Action::Rewind]);
    assert_eq!(sent("restart"), [Action::Rewind]);
    assert_eq!(sent("go to bar 0"), []);
}

#[test]
fn a_backing_that_is_not_there_brings_those_that_are() {
    let mut empty = Session::new();
    let told = ask(&mut empty, "Play polka backing");
    assert!(told.starts_with("I do not know a polka backing."), "{told}");
    assert_eq!(empty.view().project.tracks.len(), 1);
    let offers = offers(&told);
    assert!(offers.len() > 3, "{told}");
    for offer in offers {
        let mut session = Session::new();
        let told = ask(&mut session, offer);
        assert!(session.is_playing(), "{offer}: {told}");
    }
}

#[test]
fn a_question_back_names_what_there_is() {
    let two = |request: &str| {
        let mut session = slow_soul();
        let track = session.view().project.tracks[1].id;
        session.dispatch(Action::DuplicateTrack { track });
        ask(&mut session, request)
    };
    let which = two("turn the bass down 3 dB");
    assert!(which.starts_with("Which one do you mean?\n"), "{which}");
    let offers = offers(&which);
    assert_eq!(offers.len(), 2, "{which}");
    assert!(two(offers[0]).contains("dB"), "{which}");
    check_answers(&[
        (
            "",
            "mute the guitar",
            &[
                "There is no such track.",
                "Velvet Room, Molasses Bass, Silver",
            ],
            &[],
        ),
        (
            "",
            "mute everything",
            &["one track at a time", "“Mute track 1”"],
            &[],
        ),
        (
            "",
            "pan left",
            &["How far?", "“Pan left 30” “Pan left 100”"],
            &[],
        ),
        ("", "loop bars 0 to 4", &["“Loop bars 1 to 4”"], &[]),
        ("", "tempo 900", &["30 to 300"], &[]),
        ("", "volume 120", &["0 to 100"], &[]),
        ("", "volume 20 dB", &["+6 dB"], &[]),
    ]);
}

#[test]
fn a_change_is_told_as_the_screen_shows_it() {
    for (first, request, expected) in [
        ("", "volume 65", "Velvet Room at 65%, which is −5.4 dB."),
        ("", "volume -6 dB", "Velvet Room at −6 dB."),
        ("", "louder", "Velvet Room at +3 dB."),
        ("", "volume 0", "Velvet Room is silent."),
        ("Tempo 90", "undo", "Undone: change tempo."),
        ("", "undo", "There’s nothing to undo."),
        ("", "tempo 88,5", "Tempo set to 88.5 bpm."),
        ("", "loop bar 2", "Cycle on, over bar 2."),
        ("Click on", "turn the click on", "The click is on already."),
        ("", "cycle on", "Cycle is on already."),
        (
            "Mute the bass",
            "mute the bass",
            "Molasses Bass is muted already.",
        ),
        ("", "unmute the bass", "Molasses Bass is not muted."),
        ("", "unsolo", "No track is soloed."),
        ("", "loop bars 5-8", "Cycle on, from bar 5 to bar 8."),
    ] {
        let mut session = slow_soul();
        if !first.is_empty() {
            ask(&mut session, first);
        }
        assert_eq!(ask(&mut session, request), expected, "{request}");
    }
}
