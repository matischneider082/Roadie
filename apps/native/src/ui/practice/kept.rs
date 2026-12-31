//! What is remembered for as long as Roadie is open: the way to play on this computer, and for each song what was
//! chosen for it.

use super::{bars, input::Way};
use crate::files::Corrections;
use eframe::egui::{Context, Id};
use rh_practice::{Settings, Song};

#[derive(Clone, Default)]
pub(super) struct Kept {
    pub way: Way,
    pub keys: bool,
    pub delay: i32,
    pub microphone: Option<String>,
    songs: Vec<(String, OfSong)>,
}

#[derive(Clone)]
pub(super) struct OfSong {
    pub settings: Settings,
    pub repeat: bool,
    pub dropped: Option<Corrections>,
}

impl Kept {
    const MOST: usize = 32;

    fn place() -> Id {
        Id::unique("play a song: what was chosen")
    }

    pub fn load(ctx: &Context) -> Self {
        ctx.data(|d| d.get_temp(Self::place())).unwrap_or_default()
    }

    pub fn save(self, ctx: &Context) {
        ctx.data_mut(|d| d.insert_temp(Self::place(), self));
    }

    /// What was chosen for this song, as far as it still fits it.
    pub fn song(&self, song: &Song) -> Option<OfSong> {
        let (_, kept) = self.songs.iter().find(|(id, _)| *id == song.id)?;
        let mut kept = kept.clone();
        let (s, bars) = (&mut kept.settings, song.bars());
        s.part = s.part.min(song.parts.len().saturating_sub(1));
        let [first, last] = bars::ends(s, bars);
        bars::choose(s, first, last, bars);
        Some(kept)
    }

    pub fn keep(&mut self, id: &str, of: OfSong) {
        self.songs.retain(|(known, _)| known != id);
        self.songs.insert(0, (id.to_owned(), of));
        self.songs.truncate(Self::MOST);
    }
}
