//! As many people as there is room for: the host and seven guests, each with a connection of their own.

use super::*;
use std::collections::HashSet;

struct Member {
    guest: Guest,
    you: PlayerId,
    ticket: Hidden,
    name: String,
    track: TrackId,
}

/// Two of them have the same name, as happens.
const NAMES: [&str; 7] = ["Ana", "Bo", "Ana", "Cleo", "Dev", "Eli", "Fay"];

fn everybody(members: &mut [Member]) -> Vec<&mut Guest> {
    members.iter_mut().map(|m| &mut m.guest).collect()
}

/// They all knock before anybody is let in.
fn full_band(band: &mut Band) -> Vec<Member> {
    let mut guests: Vec<Guest> = vec![];
    for name in NAMES {
        guests.push(band.knock(name));
        let count = guests.len();
        // One after the other, so that the list has the order of the names.
        band.until(
            "the knock",
            &mut guests.iter_mut().collect::<Vec<_>>(),
            |s, _| s.jam().waiting().len() == count,
        );
    }
    let knocks: Vec<u64> = band.studio().jam().waiting().iter().map(|k| k.id).collect();
    for knock in knocks {
        band.studio().let_in(knock);
    }
    let mut members = vec![];
    for mut guest in guests {
        let welcome = band.welcome(&mut guest);
        let you = welcome.you;
        band.until("their track", &mut [&mut guest], |s, _| {
            s.jam().player(you).is_some_and(|p| p.track.is_some())
        });
        let player = band.studio().jam().player(you).unwrap().clone();
        members.push(Member {
            guest,
            you,
            ticket: welcome.ticket,
            name: player.name,
            track: player.track.unwrap(),
        });
    }
    members
}

/// The beginnings of notes somebody heard, as player, track and key.
fn begun(guest: &Guest) -> Vec<(PlayerId, TrackId, u8)> {
    let heard = guest.heard().into_iter();
    heard
        .filter_map(|(player, track, note)| match note.ev {
            PerfEvent::On { key, .. } => Some((player, track, key)),
            _ => None,
        })
        .collect()
}

fn was_silenced(guest: &Guest, who: PlayerId) -> bool {
    guest
        .find(|m| matches!(m, HostMsg::Silence { player } if *player == who).then_some(()))
        .is_some()
}

fn start_recording(band: &mut Band, members: &mut [Member]) {
    let mut metronome = band.studio().view().project.metronome;
    metronome.count_in_bars = 0;
    band.studio().dispatch(Action::SetMetronome { metronome });
    band.studio().dispatch(Action::ToggleRecord);
    band.until("the recording", &mut everybody(members), |s, _| {
        s.status().state == TransportState::Recording && s.status().tick > 0.0
    });
}

#[test]
fn eight_people_each_have_a_name_a_colour_and_a_track_of_their_own() {
    let mut band = Band::new("eight-names");
    let mut members = full_band(&mut band);
    let studio = band.studio();
    assert_eq!(studio.jam().people(), 8);
    let players = studio.jam().players().to_vec();
    let names: HashSet<_> = players.iter().map(|p| &p.name).collect();
    let colours: HashSet<_> = players.iter().map(|p| p.colour).collect();
    let tracks: HashSet<_> = players.iter().map(|p| p.track).collect();
    assert_eq!(
        (names.len(), colours.len(), tracks.len()),
        (7, 7, 7),
        "{players:?}"
    );
    // Everybody is told about everybody, whenever they came.
    band.until("the whole list", &mut everybody(&mut members), |_, g| {
        g.iter().all(|g| {
            let last = g.inbox.iter().rev().find_map(|m| match m {
                HostMsg::Players { players, .. } => Some(players),
                _ => None,
            });
            last.is_some_and(|p| {
                p.len() == 8 && p.iter().filter(|p| p.track.is_some()).count() == 8
            })
        })
    });
}

#[test]
fn what_eight_people_play_at_once_reaches_everybody_once_and_is_recorded() {
    let mut band = Band::new("eight-play");
    let mut members = full_band(&mut band);
    start_recording(&mut band, &mut members);
    let armed = band.studio().view().armed.unwrap();
    const ROUNDS: u32 = 12;
    let key = |player: PlayerId, round: u32| 36 + player * 4 + (round % 4) as u8;
    for round in 0..ROUNDS {
        let tick = band.studio().status().tick;
        for m in &mut members {
            m.guest
                .say(&played(m.track, tick, on(round, key(m.you, round))));
        }
        band.studio().touch_on(round, key(HOST, round), 90, 0);
        band.pass(Duration::from_millis(30), &mut everybody(&mut members));
        let tick = band.studio().status().tick;
        for m in &mut members {
            m.guest
                .say(&played(m.track, tick, PerfEvent::Off { note: round }));
        }
        band.studio().touch_off(round);
        band.pass(Duration::from_millis(20), &mut everybody(&mut members));
    }
    let expected = 7 * ROUNDS as usize;
    band.until("every note", &mut everybody(&mut members), |_, g| {
        g.iter().all(|g| begun(g).len() >= expected)
    });
    band.pass(Duration::from_millis(50), &mut everybody(&mut members));

    let tracks: Vec<(PlayerId, TrackId)> = members.iter().map(|m| (m.you, m.track)).collect();
    for m in &members {
        let heard = begun(&m.guest);
        assert_eq!(heard.len(), expected, "{} heard {heard:?}", m.name);
        for (player, track) in tracks.iter().copied().chain([(HOST, armed)]) {
            let theirs: Vec<u8> = heard
                .iter()
                .filter(|(p, t, _)| (*p, *t) == (player, track))
                .map(|(_, _, key)| *key)
                .collect();
            let played: Vec<u8> = (0..ROUNDS).map(|r| key(player, r)).collect();
            match player == m.you {
                true => assert!(theirs.is_empty(), "nobody gets their own notes back"),
                false => assert_eq!(theirs, played, "{} from {player}", m.name),
            }
        }
    }

    band.studio().dispatch(Action::ToggleRecord);
    band.until("the notes", &mut everybody(&mut members), |s, _| {
        let project = &s.view().project;
        let recorded = |id: TrackId| {
            let track = project.tracks.iter().find(|t| t.id == id).unwrap();
            track.regions.iter().any(|r| !r.notes.is_empty())
        };
        tracks.iter().all(|(_, track)| recorded(*track)) && recorded(armed)
    });
    let project = band.studio().view().project.clone();
    for (player, id) in tracks.into_iter().chain([(HOST, armed)]) {
        let track = project.tracks.iter().find(|t| t.id == id).unwrap();
        let notes = track.regions.iter().flat_map(|r| &r.notes);
        let mut keys: Vec<u8> = notes.map(|n| n.key).collect();
        let mut played: Vec<u8> = (0..ROUNDS).map(|r| key(player, r)).collect();
        keys.sort();
        played.sort();
        assert_eq!(keys, played, "on the track of {player}");
    }
}

#[test]
fn some_of_eight_are_cut_off_and_come_back_while_the_others_play_on() {
    let mut band = Band::new("eight-back");
    let mut members = full_band(&mut band);
    let tracks = band.studio().view().project.tracks.len();
    band.studio().dispatch(Action::PlayStop);

    for again in 0..3u32 {
        // Three of them hold a note, and their connection ends without a word.
        let mut lost: Vec<Member> = members.drain(..3).collect();
        for m in &mut lost {
            m.guest.say(&played(m.track, 0.0, on(again, 60)));
        }
        let gone: Vec<PlayerId> = lost.iter().map(|m| m.you).collect();
        band.until("their notes", &mut everybody(&mut members), |_, g| {
            let from = |g: &Guest, id| begun(g).iter().any(|(player, ..)| *player == id);
            g.iter().all(|g| gone.iter().all(|id| from(g, *id)))
        });
        let lost: Vec<_> = lost
            .into_iter()
            .map(|m| (m.you, m.ticket, m.name, m.track))
            .collect();
        band.until("silence", &mut everybody(&mut members), |s, g| {
            let ended = |g: &Guest| gone.iter().all(|id| was_silenced(g, *id));
            s.jam().people() == 5 && g.iter().all(|g| ended(g))
        });

        // The others hear each other as before.
        members.iter_mut().for_each(|m| m.guest.inbox.clear());
        let (first, rest) = members.split_first_mut().unwrap();
        first.guest.say(&played(first.track, 0.0, on(100, 72)));
        let who = first.you;
        band.until("the ones who stayed", &mut everybody(rest), |_, g| {
            g.iter().all(|g| begun(g).iter().any(|(p, ..)| *p == who))
        });

        // All three come back at the same moment, to what was theirs.
        let mut back = vec![];
        for (you, ticket, name, track) in lost {
            let mut guest = band.connect();
            let mut hello = band.hello(&name);
            (hello.secret, hello.ticket) = (Hidden(String::new()), Some(ticket));
            guest.say(&GuestMsg::Hello(hello));
            back.push((you, name, track, guest));
        }
        for (you, name, track, mut guest) in back {
            let welcome = band.welcome(&mut guest);
            assert_eq!(welcome.you, you);
            let player = band.studio().jam().player(you).unwrap().clone();
            assert_eq!((player.name, player.track), (name.clone(), Some(track)));
            let ticket = welcome.ticket;
            members.push(Member {
                guest,
                you,
                ticket,
                name,
                track,
            });
        }
        assert_eq!(band.studio().jam().people(), 8);
        assert!(
            band.studio().jam().waiting().is_empty(),
            "nobody asks again"
        );
        members.iter_mut().for_each(|m| m.guest.inbox.clear());

        // And are heard by everybody, and hear everybody.
        for m in &mut members {
            m.guest.say(&played(m.track, 0.0, on(200 + again, 65)));
        }
        band.until("everybody", &mut everybody(&mut members), |_, g| {
            g.iter().all(|g| begun(g).len() >= 6)
        });
        for m in &mut members {
            let off = PerfEvent::Off { note: 200 + again };
            m.guest.say(&played(m.track, 0.0, off));
        }
    }
    assert_eq!(band.studio().view().project.tracks.len(), tracks);
}

#[test]
fn a_ninth_is_told_that_it_is_full_until_one_of_eight_leaves() {
    let mut band = Band::new("eight-ninth");
    let mut members = full_band(&mut band);
    let mut late = band.knock("Gus");
    band.until("the answer", &mut [&mut late], |_, g| g[0].closed);
    assert_eq!(late.closed_because(), Some(ClosedWhy::Full));
    assert!(band.studio().jam().waiting().is_empty());

    let mut leaver = members.remove(2);
    let theirs = leaver.track;
    leaver.guest.say(&GuestMsg::Leave);
    band.until("room", &mut everybody(&mut members), |s, _| {
        s.jam().people() == 7
    });
    let (mut late, welcome) = band.join("Gus");
    let track = band.studio().jam().player(welcome.you).unwrap().track;
    assert_ne!(track, Some(theirs), "what others played stays theirs");
    assert_eq!(band.studio().jam().people(), 8);

    // The new one hears the others and is heard by them.
    members.iter_mut().for_each(|m| m.guest.inbox.clear());
    late.say(&played(track.unwrap(), 0.0, on(1, 60)));
    let one = &mut members[0];
    one.guest.say(&played(one.track, 0.0, on(1, 62)));
    let first = one.you;
    band.until("the new one", &mut everybody(&mut members), |_, g| {
        g.iter()
            .all(|g| begun(g).iter().any(|(p, ..)| *p == welcome.you))
    });
    band.until("one of the others", &mut [&mut late], |_, g| {
        begun(g[0]).iter().any(|(p, ..)| *p == first)
    });
}
