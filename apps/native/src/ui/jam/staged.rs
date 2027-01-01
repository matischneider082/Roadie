//! Made-up sessions, for pictures and tests. None of them opens anything on the network.

use super::{missing, news::Happened, SessionPanel, Tab};
use crate::studio::{
    jam::{Help, Invitation, Knock, LinkKind, LinkQuality, LinkState, Player, Rights, Trouble},
    Studio,
};
use rh_model::{Action, MAX_TRACKS};
use std::time::{Duration, Instant};

/// Names for [`pretend`], and whether there is a session in them.
pub const STATES: [(&str, bool); 24] = [
    ("new", false),
    ("asking", false),
    ("starting", false),
    ("fetching", false),
    ("waiting", false),
    ("noNetwork", false),
    ("noCloudflare", false),
    ("wifi", true),
    ("anywhere", true),
    ("copied", true),
    ("firewall", true),
    ("changed", true),
    ("second", true),
    ("secondFailed", true),
    ("notInstalled", true),
    ("lost", true),
    ("alone", true),
    ("unreached", true),
    ("knocks", true),
    ("people", true),
    ("eight", true),
    ("menu", true),
    ("settings", true),
    ("ending", true),
];

const SECRET: &str = "5f0c1e7a93b24d68a1c7e2f49b3d6058";
const COLOURS: [[u8; 3]; 7] = [
    [0x9f, 0xdc, 0xd0],
    [0xf0, 0xb3, 0xdc],
    [0xb7, 0xe0, 0xa8],
    [0xa6, 0xcb, 0xf5],
    [0xf6, 0xc3, 0x9a],
    [0xc9, 0xb8, 0xf5],
    [0xf2, 0xb0, 0xad],
];
/// The last one has as many letters as a name can have.
const NAMES: [&str; 7] = [
    "Ana",
    "Ben",
    "Zoë",
    "Uncle Theodore",
    "Mira",
    "Jo",
    "Maximiliana from upstairs",
];

pub(super) fn wifi() -> Invitation {
    Invitation::new("http://192.168.1.20:7625", SECRET)
}

pub(super) fn anywhere() -> Invitation {
    let origin = "https://wanted-carefully-orchestra-lantern.trycloudflare.com";
    Invitation::new(origin, SECRET)
}

fn knock(id: u64, name: &str) -> Knock {
    Knock {
        id,
        name: name.into(),
        since: Instant::now(),
        controller: false,
    }
}

/// Guests with tracks of their own, as many as there is room for.
pub fn guests(studio: &mut Studio, count: usize) -> Vec<Player> {
    let armed = studio.view().armed;
    let sounds: Vec<String> = {
        let patches = &studio.catalog().patches;
        (0..count)
            .map(|i| patches[(i * 7 + 3) % patches.len()].id.clone())
            .collect()
    };
    let mut players = Vec::new();
    for (i, preset) in sounds.into_iter().enumerate() {
        let name = NAMES[i % NAMES.len()];
        if studio.view().project.tracks.len() < MAX_TRACKS {
            studio.dispatch(Action::AddTrack { preset });
        }
        let last = studio.view().project.tracks.last();
        let Some((track, sound)) = last.map(|t| (t.id, t.patch.name.clone())) else {
            break;
        };
        let name = name.to_string();
        studio.dispatch(Action::RenameTrack {
            track,
            name: name.clone(),
        });
        players.push(Player {
            id: i as u8 + 2,
            name,
            colour: COLOURS[i % COLOURS.len()],
            track: Some(track),
            sound,
            rights: Rights::Play,
            muted: false,
            quality: LinkQuality::Good,
            delay_ms: Some(9),
            later: false,
            makes_sound: i % 2 == 0,
        });
    }
    if let Some(track) = armed {
        studio.dispatch(Action::ArmTrack { track });
    }
    players
}

/// People at the door of a session: `one`, somebody with a `long` name, a `controller`, `several` or `nobody`. With
/// `full`, all eight places are taken and one more knocks.
pub fn pretend_knock(studio: &mut Studio, who: &str) {
    let names: &[&str] = match who {
        "long" => &["Maximiliana from upstairs"],
        "controller" => &["Stage iPad"],
        "several" => &["Ana", "Ben", "Zoë"],
        "nobody" => &[],
        "full" => &["Somebody else"],
        _ => &["Ana"],
    };
    let knocks = (1..).zip(names).map(|(id, name)| Knock {
        controller: who == "controller",
        ..knock(id, name)
    });
    let waiting = knocks.collect();
    let players = guests(studio, if who == "full" { 7 } else { 0 });
    studio.pretend_session(wifi(), waiting, players);
}

/// Bring studio and panel into a state from [`STATES`]. `links` are the ones to show from then on.
pub fn pretend(
    studio: &mut Studio,
    panel: &mut SessionPanel,
    links: &mut Option<[LinkState; 2]>,
    state: &str,
) {
    let off = || LinkState::Off;
    let failed = |text: &str, advice: &str| {
        LinkState::Failed(Trouble {
            text: text.into(),
            advice: advice.into(),
            help: Some(Help::TryAgain),
        })
    };
    let before = match state {
        "starting" => Some([
            LinkState::Starting {
                doing: "Opening the link.",
                share: None,
            },
            off(),
        ]),
        "fetching" => Some([
            off(),
            LinkState::Starting {
                doing: "Fetching Cloudflare's program.",
                share: Some(0.42),
            },
        ]),
        "waiting" => Some([
            off(),
            LinkState::Starting {
                doing: crate::host::jam::UNTIL_IT_WORKS,
                share: None,
            },
        ]),
        "noNetwork" => Some([
            failed(
                "This computer is not in a home network at the moment.",
                "Connect it to the Wi-Fi your guests use. The link opens by itself then.",
            ),
            off(),
        ]),
        "noCloudflare" => Some([
            off(),
            failed(
                "Cloudflare's program could not be fetched.",
                "Check the internet connection, then try again.",
            ),
        ]),
        _ => None,
    };
    if before.is_some() {
        *links = before;
        return;
    }
    match state {
        // This only asks.
        "asking" => return studio.start_session(LinkKind::Anywhere),
        "new" => return,
        _ => {}
    }
    let count = match state {
        "people" | "menu" | "ending" | "second" | "settings" | "lost" => 3,
        "eight" => 7,
        _ => 0,
    };
    let mut players = guests(studio, count);
    if let [_, second, third, ..] = players.as_mut_slice() {
        (second.quality, second.later) = (LinkQuality::Poor, true);
        second.delay_ms = Some(140);
        (third.rights, third.quality) = (Rights::Change, LinkQuality::Away);
    }
    if let [_, _, _, listens, muted, ..] = players.as_mut_slice() {
        (listens.rights, listens.track) = (Rights::Listen, None);
        muted.muted = true;
    }
    let waiting = match state {
        "knocks" => vec![
            knock(1, "Ana"),
            knock(2, "Maximiliana from upstairs"),
            knock(3, "Ben"),
        ],
        "eight" => vec![knock(1, "Somebody else")],
        _ => vec![],
    };
    let mut link = wifi();
    if state == "firewall" {
        link.trouble = Some(crate::host::jam::firewall_blocks());
    }
    studio.pretend_session(link, waiting, players);
    let wifi = || LinkState::On(wifi());
    *links = match state {
        "anywhere" => Some([off(), LinkState::On(anywhere())]),
        "changed" => Some([
            off(),
            LinkState::On(Invitation {
                changed: true,
                ..anywhere()
            }),
        ]),
        "secondFailed" => Some([
            wifi(),
            failed(
                "Cloudflare cannot be reached.",
                "Check the internet connection, then try again.",
            ),
        ]),
        "notInstalled" => Some([
            off(),
            failed(
                missing::TEXT,
                "Install cloudflared the way your system installs programs, then try again.",
            ),
        ]),
        // The computer has left the network, and three people with it.
        "lost" => Some([
            failed(
                "This computer is not in a home network at the moment.",
                "Connect it to the Wi-Fi your guests use. The link opens by itself then.",
            ),
            off(),
        ]),
        "eight" => Some([wifi(), LinkState::On(anywhere())]),
        _ => None,
    };
    panel.stay(match state {
        "wifi" | "copied" | "firewall" | "unreached" | "lost" => Tab::Link(LinkKind::SameWifi),
        "anywhere" | "changed" | "second" | "secondFailed" | "notInstalled" => {
            Tab::Link(LinkKind::Anywhere)
        }
        "settings" => Tab::Settings,
        _ => Tab::People,
    });
    panel.ending = state == "ending";
    if state == "people" {
        let deeds = [
            (1, "Ana chose another sound"),
            (4, "Zoë changed the tempo"),
            (9, "Ben recorded something"),
        ];
        let deed = |(minutes, text): (u64, &str)| {
            let at = Instant::now().checked_sub(Duration::from_secs(60 * minutes));
            at.map(|at| Happened {
                text: text.into(),
                at,
            })
        };
        panel.pretended = deeds.into_iter().filter_map(deed).collect();
    }
    if state == "copied" {
        panel.copied = Some(f64::MAX);
    }
    if state == "unreached" {
        panel.opened = [Some(f64::MIN); 2];
    }
    if state == "menu" {
        panel.menu = Some((2, eframe::egui::Rect::ZERO));
    }
}
