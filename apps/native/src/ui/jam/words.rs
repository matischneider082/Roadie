//! Rights, connections and ways of hearing each other in the words a player uses.

use crate::studio::jam::{LinkQuality, Player, Rights, Timing};

/// What people may do: the name of it, and what it means.
pub const RIGHTS: [(Rights, &str, &str); 3] = [
    (Rights::Listen, "Listen", "They hear and see the song"),
    (Rights::Play, "Play", "On a track of their own"),
    (
        Rights::Change,
        "Play and change the song",
        "They can edit and mix every track",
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
        return "Their place is kept for ten minutes".into();
    }
    if player.muted {
        return "Muted by you".into();
    }
    match player.rights {
        Rights::Listen => "Only listens".into(),
        // In the moment before they have a track.
        _ if player.track.is_none() => "Just came in".into(),
        Rights::Play => player.sound.clone(),
        Rights::Change => format!("{}, may change the song", player.sound),
    }
}

/// How somebody is heard when it is not right away, for the line under the word about their connection.
pub fn lateness(player: &Player) -> &'static str {
    let plays = player.rights != Rights::Listen && !player.muted;
    if player.later && plays && player.quality != LinkQuality::Away {
        "One loop later"
    } else {
        ""
    }
}

pub fn people(n: usize) -> String {
    match n {
        1 => "1 person".into(),
        n => format!("{n} people"),
    }
}
