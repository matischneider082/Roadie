//! What the panel shows, and what the host can do there.

use super::invite::UNNAMED;
use crate::studio::{
    jam::{Deed as LastDeed, Knock, LinkKind, LinkState, Player, Rights, Timing},
    Studio,
};
use rh_jam::PlayerId;

pub struct Seen<'a> {
    pub live: bool,
    links: [&'a LinkState; 2],
    pub waiting: &'a [Knock],
    pub players: &'a [Player],
    pub everyone_may_start: bool,
    pub newcomers_may: Rights,
    pub timing: Timing,
    pub last: Option<&'a LastDeed>,
    /// What guests see the host as, and whether that is a name.
    pub host: &'a str,
    pub is_named: bool,
    /// The sound the host plays, or empty.
    pub sound: &'a str,
}

impl Seen<'_> {
    pub fn link(&self, kind: LinkKind) -> &LinkState {
        self.links[kind as usize]
    }

    /// Nobody else can come in.
    pub fn is_full(&self) -> bool {
        self.players.len() + 1 >= rh_jam::MAX_PLAYERS
    }
}

/// Look at the session. Pictures show `links` instead of the real ones.
pub fn look(studio: &Studio, links: Option<&[LinkState; 2]>, show: impl FnOnce(&Seen)) {
    let jam = studio.jam();
    let view = studio.view();
    let mut tracks = view.project.tracks.iter();
    let armed = tracks.find(|t| Some(t.id) == view.armed);
    show(&Seen {
        live: jam.is_live(),
        links: match links {
            Some([wifi, anywhere]) => [wifi, anywhere],
            None => [LinkKind::SameWifi, LinkKind::Anywhere].map(|kind| jam.link(kind)),
        },
        waiting: jam.waiting(),
        players: jam.players(),
        everyone_may_start: jam.everyone_may_start(),
        newcomers_may: jam.newcomers_may(),
        timing: jam.timing(),
        last: jam.last_deed(),
        host: studio.host_name(),
        is_named: studio.host_name() != UNNAMED,
        sound: armed.map_or("", |t| t.patch.name.as_str()),
    });
}

/// Something the host did on the panel.
#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    Close,
    Open(LinkKind),
    /// Yes to using Cloudflare.
    Agree,
    Stop(LinkKind),
    /// The button of a trouble.
    Help(LinkKind),
    Name(String),
    LetIn(u64),
    TurnAway(u64),
    May(PlayerId, Rights),
    Mute(PlayerId, bool),
    Remove(PlayerId),
    EveryoneStarts(bool),
    Timing(Timing),
    NewcomersMay(Rights),
    End,
}
