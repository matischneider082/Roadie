//! Rights, connections and ways of hearing each other in the words a player uses.

use crate::studio::jam::{LinkQuality, Player, Rights, Timing};

/// Default rights for newcomers who join as players.
pub const RIGHTS: [(Rights, &str, &str); 3] = [
    (Rights::Listen, "Listen", "They hear and see the song"),
    (Rights::Play, "Play", "On a track of their own"),
    (
        Rights::Change,
        "Play and change the song",
        "They can edit and mix every track",
    ),
];

/// Every role the host can assign to someone in the session.
pub const PERSON_RIGHTS: [(Rights, &str, &str); 4] = [
    RIGHTS[0],
    RIGHTS[1],
    RIGHTS[2],
    (
        Rights::Control,
        "Control rig",
        "Pedalboard, sounds and transport, without a track of their own",
    ),
];

/// When people hear each other's notes.
pub const TIMINGS: [(Timing, &str, &str); 3] = [
    (
        Timing::Auto,
        "Automatic",
        "Right away when near, one loop later when far",
    ),
    (
        Timing::RightAway,
        "Right away",
        "As soon as a note arrives. Good within a city",
    ),
    (
        Timing::OneLoopLater,
        "One loop later",
        "In time from anywhere, one round behind, while the cycle runs",
    ),
];

/// A connection in one word.
pub fn quality(quality: LinkQuality) -> &'static str {
    match quality {
        // For the first seconds nobody knows better.
        LinkQuality::New | LinkQuality::Good => "Good",
        LinkQuality::Fair | LinkQuality::Poor => "Slow",
        LinkQuality::Away => "Away",
    }
}

/// What somebody plays and may do, for the line under their name.
pub fn doing(player: &Player) -> String {
    if player.quality == LinkQuality::Away {
        return "Place kept for ten minutes".into();
    }
    if player.muted {
        return "Muted by you".into();
    }
    match player.rights {
        Rights::Listen => "Only listens".into(),
        Rights::Control => "Controlling your rig".into(),
        // In the moment before they have a track.
        _ if player.track.is_none() => "Just came in".into(),
        Rights::Play => player.sound.clone(),
        Rights::Change => format!("{}, may change the song", player.sound),
    }
}

/// Whether anybody hears what they play.
fn is_heard(player: &Player) -> bool {
    player.rights.plays_notes() && !player.muted && player.quality != LinkQuality::Away
}

/// How somebody is heard when it is not right away, for the line under the word about their connection.
pub fn lateness(player: &Player) -> &'static str {
    if player.later && is_heard(player) {
        "One loop later"
    } else {
        ""
    }
}

/// What a slow connection does to the music, and what helps. `None` when there is nothing to explain.
pub fn slowness(player: &Player) -> Option<String> {
    let slow = quality(player.quality) == "Slow";
    if !is_heard(player) || !(slow || player.later) {
        return None;
    }
    let name = &player.name;
    let mut words = match player.delay_ms {
        Some(ms) => format!("Notes from {name} need {ms} ms."),
        None => format!("Notes from {name} take their time."),
    };
    words.push_str(if player.later {
        " They come one loop later, so that they fit."
    } else {
        " You hear them that much late."
    });
    if slow {
        words.push_str(" A cable instead of Wi-Fi often helps.");
    }
    Some(words)
}

pub fn people(n: usize) -> String {
    match n {
        1 => "1 person".into(),
        n => format!("{n} people"),
    }
}
