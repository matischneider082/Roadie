//! Noticing that a song asks more than the computer can do.

/// Sound that takes more than this share of its time to make leaves nothing for the next surprise.
const TOO_MUCH: f32 = 0.9;
/// Snapshots of the engine come about 60 times a second. A second full of bad ones is no accident.
const NO_ACCIDENT: u32 = 60;
/// Good ones that make up for a bad one. So it is no accident either when the sound breaks up again and again
/// with better moments in between.
const BAD: u32 = 3;

/// It is said once for each song. More often it would only be in the way of somebody who knows.
pub const TOO_MUCH_FOR_THIS_COMPUTER: &str =
    "This song is almost more than the computer can play: if the sound breaks up, switch off some pedals.";

#[derive(Default)]
pub struct Strain {
    bad: u32,
    said: bool,
}

impl Strain {
    pub fn observe(&mut self, load: f32) {
        self.bad = if load > TOO_MUCH {
            (self.bad + BAD).min(NO_ACCIDENT * BAD)
        } else {
            self.bad.saturating_sub(1)
        };
    }

    /// True when it is time to say so, once.
    pub fn is_news(&mut self) -> bool {
        let news = !self.said && self.bad >= NO_ACCIDENT * BAD;
        self.said |= news;
        news
    }
}
