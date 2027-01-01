//! What happens in a session while the host looks elsewhere: who came and went, and what guests did to the song. It is
//! said once in the second line, and the page "People" keeps the last of it.

use crate::{
    studio::jam::{Deed, Jam, Knock, LinkQuality, Player},
    ui::frame::Notices,
};
use eframe::egui::{Context, Id, UserAttentionType, ViewportCommand};
use rh_jam::PlayerId;
use std::time::{Duration, Instant};

/// So many of the guests' deeds are kept.
const KEPT: usize = 10;
/// A tempo that is dragged is one deed. It is said again once it has been quiet for so long.
const QUIET: Duration = Duration::from_secs(8);

/// For the panel: what there is to tell about the session so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Past {
    /// What guests did to the song, the latest first.
    pub deeds: Vec<Happened>,
    /// Somebody has come as far as the door, so the link opens for others.
    pub came: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Happened {
    /// "Ana changed the tempo", without the stop.
    pub text: String,
    pub at: Instant,
}

/// The session as it was in the last frame.
#[derive(Default)]
pub struct News {
    live: bool,
    guests: Vec<Guest>,
    waiting: Vec<u64>,
    past: Past,
}

struct Guest {
    id: PlayerId,
    name: String,
    here: bool,
}

/// What is different from the last frame.
#[derive(Debug, Default, PartialEq)]
struct Told {
    /// Who came and went, in sentences.
    people: Vec<String>,
    /// What a guest has just done, in a sentence.
    deed: Option<String>,
    /// Somebody has come to the door.
    knocks: bool,
    /// There is something else in [`Past`].
    past: bool,
}

/// What [`News::compare`] looks at.
struct Now<'a> {
    live: bool,
    guests: &'a [Player],
    waiting: &'a [Knock],
    last: Option<&'a Deed>,
}

impl News {
    /// Look at the session in every frame. While the page that shows all this is open, it is not said as well.
    pub fn follow(&mut self, ctx: &Context, jam: &Jam, listed: bool, notices: &mut Notices) {
        let told = self.compare(&Now {
            live: jam.is_live(),
            guests: jam.players(),
            waiting: jam.waiting(),
            last: jam.last_deed(),
        });
        self.tell(ctx, told, listed, notices);
    }

    fn tell(&self, ctx: &Context, told: Told, listed: bool, notices: &mut Notices) {
        if told.past {
            ctx.data_mut(|d| d.insert_temp(past_id(), self.past.clone()));
        }
        let (time, front) = ctx.input(|i| (i.time, i.viewport().focused));
        if told.knocks && front == Some(false) {
            // The host has sent the link and is still in another program. Without a sound, as one may be playing.
            let gently = UserAttentionType::Informational;
            ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(gently));
        }
        if listed {
            return;
        }
        for text in told.people {
            notices.push(text, time);
        }
        // A band that works on the song would talk over everything else.
        if let Some(text) = told.deed.filter(|_| notices.is_empty()) {
            notices.push(text, time);
        }
    }

    fn compare(&mut self, now: &Now) -> Told {
        let mut told = Told::default();
        if !now.live {
            told.past = std::mem::take(self).live;
            return told;
        }
        let begins = !std::mem::replace(&mut self.live, true);
        for guest in now.guests {
            let here = guest.quality != LinkQuality::Away;
            let name = &guest.name;
            let before = self.guests.iter().find(|g| g.id == guest.id);
            told.people.extend(match (before.map(|g| g.here), here) {
                (None, true) => Some(format!("{name} has joined.")),
                (Some(true), false) => Some(format!(
                    "{name} has lost the connection. Their place is kept."
                )),
                (Some(false), true) => Some(format!("{name} is back.")),
                _ => None,
            });
        }
        let stays = |g: &&Guest| now.guests.iter().any(|guest| guest.id == g.id);
        let gone = self.guests.iter().filter(|g| !stays(g));
        told.people
            .extend(gone.map(|g| format!("{} has left.", g.name)));
        self.guests = now.guests.iter().map(Guest::of).collect();

        let knocks = now.waiting.iter().any(|k| !self.waiting.contains(&k.id));
        self.waiting = now.waiting.iter().map(|k| k.id).collect();
        told.knocks = knocks;
        if !self.past.came && !(self.waiting.is_empty() && self.guests.is_empty()) {
            (self.past.came, told.past) = (true, true);
        }
        let known = self.past.deeds.first().map(|d| d.at);
        if let Some(deed) = now.last.filter(|deed| known != Some(deed.at)) {
            (told.deed, told.past) = (self.remember(deed), true);
        }
        if begins {
            // Whoever is there already has been seen coming.
            told.people.clear();
        }
        told
    }

    /// Put it on top of the others. Returns a sentence unless the same has just been said.
    fn remember(&mut self, deed: &Deed) -> Option<String> {
        let deeds = &mut self.past.deeds;
        let goes_on = |d: &Happened| d.text == deed.text && deed.at - d.at < QUIET;
        let before = deeds.iter().position(goes_on);
        if let Some(i) = before {
            deeds.remove(i);
        }
        let (text, at) = (deed.text.clone(), deed.at);
        deeds.insert(0, Happened { text, at });
        deeds.truncate(KEPT);
        before.is_none().then(|| format!("{}.", deed.text))
    }
}

impl Guest {
    fn of(player: &Player) -> Self {
        Self {
            id: player.id,
            name: player.name.clone(),
            here: player.quality != LinkQuality::Away,
        }
    }
}

fn past_id() -> Id {
    Id::unique("what happened in the session")
}

/// What there is to tell now, if it is not what it was the last time.
pub(super) fn past(ctx: &Context) -> Option<Past> {
    ctx.data_mut(|d| d.remove_temp(past_id()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::jam::Rights;

    fn guest(id: PlayerId, name: &str, quality: LinkQuality) -> Player {
        Player {
            id,
            name: name.into(),
            colour: [0; 3],
            track: None,
            sound: String::new(),
            rights: Rights::Play,
            muted: false,
            quality,
            delay_ms: None,
            later: false,
            makes_sound: false,
        }
    }

    fn with<'a>(guests: &'a [Player], last: Option<&'a Deed>) -> Now<'a> {
        Now {
            live: true,
            guests,
            waiting: &[],
            last,
        }
    }

    #[test]
    fn who_comes_and_goes_is_told_once() {
        let mut news = News::default();
        let mut told = |guests: &[Player]| news.compare(&with(guests, None)).people;
        let here = |id, name| guest(id, name, LinkQuality::New);
        let away = |id, name| guest(id, name, LinkQuality::Away);
        assert_eq!(
            told(&[here(2, "Ana")]),
            [""; 0],
            "the session begins with them"
        );
        let both = [here(2, "Ana"), here(3, "Ben")];
        assert_eq!(told(&both), ["Ben has joined."]);
        assert_eq!(told(&both), [""; 0]);
        let one = [here(2, "Ana"), away(3, "Ben")];
        let lost = "Ben has lost the connection. Their place is kept.";
        assert_eq!(told(&one), [lost]);
        assert_eq!(told(&one), [""; 0]);
        assert_eq!(told(&both), ["Ben is back."]);
        assert_eq!(told(&both[1..]), ["Ana has left."]);
    }

    #[test]
    fn what_a_guest_does_is_told_and_kept() {
        let mut news = News::default();
        let start = Instant::now();
        let mut done = |text: &str, seconds: u64| {
            let at = start + Duration::from_secs(seconds);
            let text = text.to_string();
            let deed = Deed {
                player: 2,
                text,
                at,
            };
            let told = news.compare(&with(&[], Some(&deed))).deed;
            // It stays the last one for many frames.
            assert_eq!(news.compare(&with(&[], Some(&deed))), Told::default());
            (told, news.past.deeds.len())
        };
        let tempo = "Ana changed the tempo";
        assert_eq!(done(tempo, 1), (Some(format!("{tempo}.")), 1));
        // A finger that drags does it thirty times a second.
        assert_eq!(done(tempo, 2), (None, 1));
        let notes = "Ben edited notes";
        assert_eq!(done(notes, 3), (Some(format!("{notes}.")), 2));
        assert_eq!(done(tempo, 4), (None, 2), "still the same movement");
        assert_eq!(done(tempo, 30), (Some(format!("{tempo}.")), 3));
        for i in 0..20 {
            done(&format!("Zoë did {i}"), 40 + i);
        }
        let deeds = &news.past.deeds;
        assert_eq!((deeds.len(), deeds[0].text.as_str()), (KEPT, "Zoë did 19"));
        // With the session it is forgotten.
        let over = Now {
            live: false,
            ..with(&[], None)
        };
        assert!(news.compare(&over).past);
        assert_eq!(news.past, Past::default());
    }

    #[test]
    fn a_deed_waits_for_no_message_and_covers_none() {
        let (ctx, news) = (Context::default(), News::default());
        let told = || Told {
            deed: Some("Ana changed the tempo.".into()),
            ..Told::default()
        };
        let mut notices = Notices::default();
        news.tell(&ctx, told(), true, &mut notices);
        assert!(notices.is_empty(), "the page People shows it");
        news.tell(&ctx, told(), false, &mut notices);
        assert!(!notices.is_empty());
        let mut busy = Notices::default();
        busy.push("The song is saved.".into(), 0.0);
        let before = busy.len();
        news.tell(&ctx, told(), false, &mut busy);
        assert_eq!(busy.len(), before);
    }
}
