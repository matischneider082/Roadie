//! Answers to questions, and to what was not understood. None of them touches the song.
//!
//! A line of requests in quotation marks can be sent as it is, `Guide · …` opens that place, and
//! `Sound design · “…”` takes the words there. The browser app makes buttons of them.

use super::said::{self, Whose, Word};
use super::{check_mix, effects, guide, on_off, pattern, quoted, Desk};

const NOT_UNDERSTOOD: &str = "I did not understand that, and nothing was changed.";
const NOT_FOR_ME: &str = "I cannot do that for you, and nothing was changed.";

impl Desk<'_> {
    /// Whether a request would do something.
    fn can(&self, words: &[&str]) -> bool {
        matches!(self.understand(words), Some(Ok(_))) || words == ["check", "my", "mix"]
    }
}

pub fn question(desk: &Desk, input: &str, words: &[&str]) -> String {
    if let []
    | ["what"]
    | ["who" | "what" | "how", "are", "you", ..]
    | ["what", "can" | "do" | "could", "you" | "i", "do" | "say" | "ask" | "understand", ..] =
        words
    {
        return desk.commands();
    }
    if let Some(answer) = about_the_song(desk, words) {
        return answer;
    }
    let found = guide::search(input);
    let best = found.first();
    let wish = wish(words);
    // Whoever asks how it is done may want to do it alone.
    let more = best.filter(|page| page.is_sure() || !wish.is_empty());
    let more = more
        .map(|page| format!("\n\n{}", page.source()))
        .unwrap_or_default();
    if desk.can(wish) {
        return format!("I can do that for you:\n{}{more}", quoted(&wish.join(" ")));
    }
    // Any other question wants to know something.
    let offers = match words[0] {
        "how" | "can" | "could" | "should" | "is" | "are" | "does" | "do" => offers(desk, words),
        _ => String::new(),
    };
    match best {
        Some(page) if page.is_about_it() || page.is_sure() && offers.is_empty() => page.answer(),
        _ if !offers.is_empty() => format!("Tell me what you want, for example:\n{offers}{more}"),
        Some(_) => {
            let pages: Vec<String> = found.iter().map(guide::Found::source).collect();
            format!(
                "I am not sure. These pages of the guide come closest:\n{}",
                pages.join("\n")
            )
        }
        None => "I found nothing about that in the guide.\n“The guide” “Commands”".into(),
    }
}

pub fn answer(desk: &Desk, input: &str, words: &[&str]) -> String {
    if let Some(mended) = said::mended(desk.song(), words) {
        let mended: Vec<&str> = mended.iter().map(String::as_str).collect();
        if desk.can(&mended) {
            return format!(
                "{NOT_UNDERSTOOD} Did you mean:\n{}",
                quoted(&mended.join(" "))
            );
        }
    }
    if is_a_sound(words) {
        let wish = input.replace(['“', '”', '"', '\n'], "");
        return format!(
            "That is a wish for a new sound, and nothing was changed. Sound design can make it:\nSound design · “{}”",
            wish.trim()
        );
    }
    if let Some(parts) = parts(desk, words) {
        return format!("I do one thing at a time, and nothing was changed yet:\n{parts}");
    }
    let is_order = is_order(words);
    let first = if is_order { NOT_FOR_ME } else { NOT_UNDERSTOOD };
    let offers = offers(desk, words);
    // The guide says how to add a track, and not how to add a bass.
    let is_about_tracks = matches!(
        words,
        [
            "add"
                | "new"
                | "delete"
                | "remove"
                | "rename"
                | "duplicate"
                | "copy"
                | "select"
                | "choose",
            ..
        ]
    );
    let is_bass = |w: &&&str| is_about_tracks && said::is_instrument(w);
    let asked = match words.iter().find(is_bass) {
        _ if is_a_take(words) => "record".into(),
        Some(name) => input.to_lowercase().replace(*name, "track"),
        None => input.to_owned(),
    };
    let found = guide::search(&asked);
    match found.first().filter(|page| page.is_sure()) {
        Some(page) if is_order && (page.is_about_it() || page.names_it()) => {
            format!("{first} The guide says how:\n\n{}", page.answer())
        }
        Some(page) if page.is_about_it() && offers.is_empty() => page.answer(),
        Some(page) if page.is_about_it() => {
            format!("{first} Did you mean:\n{offers}\n\n{}", page.source())
        }
        _ if !offers.is_empty() => format!("{first} Did you mean:\n{offers}"),
        Some(page) => format!(
            "{first} This page of the guide comes closest:\n{}",
            page.source()
        ),
        None => format!(
            "{first} These work, for example:\n“Tempo 100” “Mute track 1” “More reverb” “Commands”"
        ),
    }
}

/// What can be done here, but not by Roadie.
#[rustfmt::skip]
const ORDERS: &[&str] = &[
    "record", "save", "export", "share", "send", "upload", "add", "new", "delete", "remove", "clear", "erase",
    "transpose", "split", "cut", "move", "copy", "duplicate", "paste", "write", "create", "compose", "generate",
    "rename", "name", "open", "import", "load", "download", "install", "print", "connect", "tune", "learn", "teach",
    "show", "find", "search", "choose", "select", "arrange", "invite", "host", "join", "capture", "edit", "draw",
    "reset", "close",
];

fn is_order(words: &[&str]) -> bool {
    is_a_take(words) || words.first().is_some_and(|w| ORDERS.contains(w))
}

/// "Start recording", and "stop recording" too.
fn is_a_take(words: &[&str]) -> bool {
    matches!(
        words,
        [
            "start" | "begin" | "make" | "stop" | "finish" | "end",
            ..,
            "recording" | "take"
        ]
    )
}

/// "Mute the drums" in "How do I mute the drums?".
fn wish<'w, 's>(words: &'w [&'s str]) -> &'w [&'s str] {
    match words {
        ["how", "do" | "can" | "could" | "would" | "should", "i" | "you" | "we", rest @ ..]
        | ["how", "to", rest @ ..]
        | ["can" | "could" | "may" | "should", "i" | "we", rest @ ..]
        | ["is", "it", "possible", "to", rest @ ..] => rest,
        _ => &[],
    }
}

/// What can be read off the song.
fn about_the_song(desk: &Desk, words: &[&str]) -> Option<String> {
    const SMALL: &[&str] = &[
        "what",
        "what's",
        "whats",
        "which",
        "is",
        "are",
        "the",
        "this",
        "song",
        "in",
        "it",
        "my",
        "of",
        "at",
        "we",
        "current",
        "currently",
        "right",
    ];
    let p = desk.song();
    let asked: Vec<&str> = words
        .iter()
        .copied()
        .filter(|w| !SMALL.contains(w))
        .collect();
    Some(match asked.as_slice() {
        ["how", "mix"] | ["mix", "ok" | "good" | "balanced"] | ["does", "mix", "sound", ..] => {
            check_mix(desk.view)
        }
        ["tempo" | "bpm"] | ["tempo", "bpm"] | ["how", "fast"] | ["how", "many", "bpm"] => {
            format!("This song plays at {} bpm.\n“Faster” “Slower”", p.tempo)
        }
        ["key" | "scale" | "chord" | "chords"] | ["key" | "scale", "should", "i", "play"] => {
            "I cannot tell the key or the chords of a song. Under Learn you can try a scale while it plays, and hear which one fits.\n\n\
             Guide · Play and change sounds · Learn a chord or scale"
                .into()
        }
        [thing, "on" | "off"] => match said::word(thing)? {
            Word::Click => {
                let on = p.metronome.on;
                format!("The click is {}.\n“Click {}”", on_off(on), on_off(!on))
            }
            Word::Cycle => {
                let bar = p.time_sig.bar_ticks();
                let (from, to) = (p.cycle.start / bar + 1, p.cycle.end / bar);
                match p.cycle.on {
                    true => format!("Cycle is on, from bar {from} to bar {to}.\n“Cycle off”"),
                    false => "Cycle is off.\n“Cycle on”".into(),
                }
            }
            _ => return None,
        },
        _ => return None,
    })
}

/// "A warm electric piano in a small club": somebody describes what they want to hear.
fn is_a_sound(words: &[&str]) -> bool {
    const STATES: &[&str] = &[
        "is", "are", "isn't", "aren't", "too", "not", "no", "don't", "doesn't", "can't", "there",
        "has", "needs", "should", "enough",
    ];
    /// What is played, and not what it sounds like.
    const NOTES: &[&str] = &[
        "chord", "chords", "note", "scale", "line", "riff", "melody", "tab", "tabs", "pattern",
        "patterns", "beat", "song", "track", "lesson",
    ];
    let has = |all: &[&str]| words.iter().any(|w| all.contains(w));
    let is_made = |w: &str| matches!(w, "make" | "give" | "get" | "have");
    // A sound can have a lot of echo, but it is not louder or on the left.
    let is_deed = |w: &&str| {
        let is_control = matches!(said::word(w), Some(Word::Control(_)) | None);
        ORDERS.contains(w) || !is_control || said::is_command(w) && !is_made(w)
    };
    let Some(first) = words.first() else {
        return false;
    };
    if has(STATES) || *first != "like" && (has(NOTES) || words.iter().any(is_deed)) {
        return false;
    }
    let is_likened = *first == "like"
        || has(&["sound", "sounds", "sounding"]) && (has(&["like"]) || is_made(first));
    let others = words
        .iter()
        .filter(|w| !said::is_small(w) && !said::is_instrument(w))
        .count();
    let least = if matches!(*first, "a" | "an") { 0 } else { 2 };
    is_likened || words.iter().any(|w| said::is_instrument(w)) && others >= least
}

/// "Mute the bass and the drums" is two requests, of which the second does not say its verb again.
fn parts(desk: &Desk, words: &[&str]) -> Option<String> {
    let parts: Vec<&[&str]> = words
        .split(|w| matches!(*w, "and" | "then" | "also" | "but"))
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() < 2 {
        return None;
    }
    let verb = &parts[0][..1];
    let all = parts.iter().map(|part| {
        let whole = [part.to_vec(), [verb, part].concat()];
        let request = whole.iter().find(|words| desk.can(words))?;
        Some(quoted(&request.join(" ")))
    });
    Some(all.collect::<Option<Vec<_>>>()?.join(" "))
}

/// Up to three requests close to what was said, of which every one would do something.
fn offers(desk: &Desk, words: &[&str]) -> String {
    let mut offers: Vec<String> = vec![];
    for request in near(desk, words) {
        let request = request.split_whitespace().collect::<Vec<_>>().join(" ");
        let offer = quoted(&request);
        let request = request.to_lowercase();
        let words: Vec<&str> = request.split(' ').collect();
        if offers.len() < 3 && !offers.contains(&offer) && desk.can(&words) {
            offers.push(offer);
        }
    }
    offers.join(" ")
}

/// What somebody may have meant, the likeliest first. Not all of it has to work.
fn near(desk: &Desk, words: &[&str]) -> Vec<String> {
    let p = desk.song();
    let has = |all: &[&str]| words.iter().any(|w| all.contains(w));
    let too = |all: &[&str]| {
        words
            .windows(2)
            .any(|w| w[0] == "too" && all.contains(&w[1]))
    };
    let names = |thing: Word| words.iter().any(|w| said::word(w) == Some(thing));

    let track = said::surely(p, words);
    let is_muted =
        matches!(&track, Some(named) if matches!(named.whose, Whose::Track(t) if t.mix.mute));
    let whom = track.map(|named| named.words).unwrap_or_default();
    let bare = whom.trim_start_matches("the ").trim_start_matches("my ");
    let on = if whom.is_empty() {
        String::new()
    } else {
        format!(" on {whom}")
    };
    let one = if whom.is_empty() { "track 1" } else { &whom };
    let mute = if is_muted { "unmute" } else { "mute" };

    let is_verb = |w: &&&str| {
        matches!(
            **w,
            "add" | "give" | "put" | "make" | "me" | "it" | "some" | "a" | "an"
        )
    };
    let rest: Vec<&str> = words.iter().skip_while(is_verb).copied().collect();
    let is_effect = rest.first().is_some_and(|w| effects::knows(w))
        && rest.iter().any(|w| effects::describes(w));
    let effect = format!("build an effect: {}", rest.join(" "));

    if has(&["don't", "dont", "never"]) || words.starts_with(&["do", "not"]) {
        return vec![];
    }
    let is_moved = names(Word::Left) || names(Word::Right);
    if is_order(words) && !is_moved {
        // The nearest thing to deleting a track.
        let is_deleted = has(&["delete", "remove", "clear", "erase"]);
        return match is_effect {
            true => vec![effect],
            false if is_deleted && names(Word::Solo) => vec!["unsolo".into()],
            false if is_deleted && names(Word::Mute) => vec!["unmute everything".into()],
            false if is_deleted && !whom.is_empty() => vec![format!("mute {whom}")],
            false => vec![],
        };
    }
    if !whom.is_empty() && has(&["no", "without"]) {
        return vec![format!("mute {whom}")];
    }
    if !whom.is_empty() && has(&["only", "just", "but", "except", "alone"]) {
        return vec![format!("solo {whom}")];
    }

    // A complaint says which way.
    // The delay before a note is heard is none of the effects.
    let is_late = has(&["hear", "hearing", "between"]);
    let is_control = |w: &&&str| !is_late && matches!(said::word(w), Some(Word::Control(_)));
    let what = match words.iter().find(is_control) {
        _ if names(Word::Click) => "click",
        Some(control) => control,
        None => bare,
    };
    let is_level = what == "click" || what == bare;
    let more = match is_level {
        true => format!("{what} louder"),
        false => format!("more {what}{on}"),
    };
    let less = match is_level {
        true => format!("{what} quieter"),
        false => format!("less {what}{on}"),
    };
    // The bass can be a track, and it can be what a sound has too much of.
    let lows = words.iter().map(|w| if *w == "bass" { "lows" } else { *w });
    let lows = lows.collect::<Vec<_>>().join(" ");
    let is_named = !what.is_empty();
    if too(&["loud", "much", "strong"]) || is_named && (has(&["less"]) || names(Word::Quieter)) {
        return vec![less, lows];
    }
    if too(&["quiet", "soft", "low", "little"])
        || is_named && (has(&["more", "enough"]) || names(Word::Louder))
    {
        return vec![more, lows];
    }
    if has(&["hear"]) && !whom.is_empty() {
        return if is_muted {
            vec![format!("unmute {whom}")]
        } else {
            vec![more]
        };
    }
    if too(&["fast", "quick"]) {
        return vec!["slower".into()];
    }
    if too(&["slow"]) {
        return vec!["faster".into()];
    }
    if too(&["dark", "dull", "muffled"]) {
        return vec![format!("{bare} brighter")];
    }
    if too(&["bright", "harsh", "sharp"]) {
        return vec![format!("{bare} warmer")];
    }

    let mut near: Vec<String> = vec![];
    let mut offer = |all: &[&str]| near.extend(all.iter().map(|request| (*request).to_owned()));
    // "Turn the bass down 40" says two things.
    if let Some(at) = words.iter().position(|w| said::number(w).is_some()) {
        for word in ["to", "by"] {
            offer(&[&[&words[..at], &[word], &words[at..]].concat().join(" ")]);
        }
        if let [number] = words {
            offer(&[&format!("tempo {number}"), &format!("volume {number}")]);
        }
    }
    if names(Word::Tempo) || has(&["fast", "slow"]) || names(Word::Faster) || names(Word::Slower) {
        if has(&["double", "twice"]) {
            offer(&[&format!("tempo {}", p.tempo * 2.0)]);
        } else if has(&["half", "halve"]) {
            offer(&[&format!("tempo {}", p.tempo / 2.0)]);
        }
        offer(&["tempo 100", "faster", "slower"]);
    }
    if names(Word::Click) {
        offer(&[if p.metronome.on {
            "click off"
        } else {
            "click on"
        }]);
    }
    if names(Word::Cycle) || has(&["repeat", "bars"]) {
        let other = if p.cycle.on { "cycle off" } else { "cycle on" };
        // Who says stop has heard it already.
        match names(Word::Stop) || names(Word::Off) {
            true => offer(&[other]),
            false => offer(&["loop bars 1 to 4", other]),
        }
    }
    if names(Word::Mute) || names(Word::Unmute) || names(Word::Stop) && !whom.is_empty() {
        offer(&[&format!("{mute} {one}")]);
    }
    if names(Word::Solo) || names(Word::Unsolo) {
        offer(&["unsolo", &format!("solo {one}")]);
    }
    if names(Word::Volume) || names(Word::Louder) || names(Word::Quieter) || has(&["loud", "quiet"])
    {
        let at = |level| match bare {
            "" => format!("volume {level}"),
            track => format!("{track} at {level} %"),
        };
        if has(&["max", "maximum", "full"]) {
            offer(&[&at(100)]);
        }
        let (louder, quieter) = (format!("{bare} louder"), format!("{bare} quieter"));
        match names(Word::Quieter) || has(&["half", "halve"]) {
            true => offer(&[&quieter, &louder]),
            false => offer(&[&louder, &quieter]),
        }
        offer(&[&at(60)]);
    }
    if names(Word::Pan) || is_moved {
        offer(&[
            &format!("pan {bare} left 30"),
            &format!("pan {bare} right 30"),
        ]);
    }
    if !is_level {
        offer(&[&more, &less, &format!("{what} 40{on}")]);
    }
    if has(&["mix", "balance", "balanced"]) {
        offer(&["check my mix"]);
    }
    if has(&[
        "timing", "rhythm", "tight", "tighter", "sloppy", "quantize", "quantise",
    ]) {
        offer(&["fix my timing", "timing as i played it"]);
        // Whoever has recorded nothing on the track they play means another.
        for track in p.tracks.iter().filter(|t| !t.regions.is_empty()) {
            offer(&[&format!("fix my timing on {}", desk.name(track))]);
        }
    }
    for word in words
        .iter()
        .filter(|w| !w.is_empty() && pattern(w).is_some())
    {
        offer(&[&format!("play {word} backing")]);
    }
    if has(&["backing", "drummer", "beat"]) {
        offer(&["play backing", "play blues backing", "add a drummer"]);
    }
    if names(Word::Play) || names(Word::Stop) {
        offer(&[if desk.playing { "stop" } else { "play" }]);
    }
    if has(&["undo", "redo"]) {
        offer(&["undo", "redo"]);
    }
    if is_effect {
        offer(&[&effect]);
    }
    let is_said = |w: &&str| {
        whom.split(' ').any(|name| name == *w) || said::is_small(w) || said::is_command(w)
    };
    if !bare.is_empty() && words.iter().all(is_said) {
        offer(&[
            &format!("{bare} louder"),
            &format!("{mute} {whom}"),
            &format!("solo {whom}"),
        ]);
    }
    near
}
