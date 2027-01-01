//! The names on the board as they are written. All of them have one size, the largest in which each can be read to its
//! end, because the end is often what tells two of them apart.

use super::{kinds, voices, Places};
use crate::{
    theme::{self, size},
    ui::widgets::line_width,
};
use eframe::egui::{pos2, text::LayoutJob, vec2, Align2, Color32, Galley, Painter, Pos2, Rangef};
use rh_model::{AmpKind, CabKind, Catalog, DirtKind, MotionKind, Patch};
use std::sync::Arc;

/// From the middle of the quiet word above a name to where the name begins.
const BELOW: f32 = 9.0;
/// From the end of a name to the middle of the sign of a menu, and to the end of that sign.
pub const SIGN: f32 = 12.0;
const SIGN_END: f32 = 18.0;
/// Of everything that can be touched, beyond the edges of its unit. Two units are at least 26 pixels apart.
pub const AROUND: f32 = 9.0;
/// Between two things that can be touched.
pub const APART: f32 = 8.0;
/// From the left edge of the amplifier to the words behind its footswitch.
pub const BESIDE_SWITCH: f32 = 88.0;

/// A name in as many lines as it takes.
pub struct Name {
    galley: Arc<Galley>,
    size: f32,
    pub wide: f32,
}

impl Name {
    /// In one line if there is room for that, or in up to `lines`. Only what is longer still loses its end.
    pub fn new(painter: &Painter, words: &str, size: f32, room: f32, lines: usize) -> Self {
        Self::fitting(painter, words, size, room, lines)
            .unwrap_or_else(|| Self::lay(painter, words, size, room, lines))
    }

    /// The same, if it is whole.
    pub fn fitting(
        painter: &Painter,
        words: &str,
        size: f32,
        room: f32,
        lines: usize,
    ) -> Option<Self> {
        let mut all = (1..=lines).map(|lines| Self::within(painter, words, size, lines));
        all.find(|name| name.wide <= room)
    }

    /// As narrow as it gets in so many lines.
    fn within(painter: &Painter, words: &str, size: f32, lines: usize) -> Self {
        let font = theme::label(size);
        let wide = narrowest(words, lines, &|words| line_width(painter, words, &font));
        Self::lay(painter, words, size, wide, lines)
    }

    fn lay(painter: &Painter, words: &str, size: f32, wide: f32, lines: usize) -> Self {
        let font = theme::label(size);
        // At the end of a line the space counts as well.
        let space = line_width(painter, " ", &font);
        let mut job = LayoutJob::simple(words.into(), font, theme::IVORY, wide + space + 0.5);
        job.wrap.max_rows = lines;
        job.wrap.overflow_character = Some('…');
        for section in &mut job.sections {
            section.format.line_height = Some(pitch(size));
        }
        Self {
            galley: painter.layout_job(job),
            size,
            wide,
        }
    }

    pub fn high(&self) -> f32 {
        self.galley.rows.len() as f32 * pitch(self.size)
    }

    /// From the middle of the quiet word above it to the middle of its last line.
    pub fn deep(&self) -> f32 {
        BELOW + self.size / 2.0 + self.high() - pitch(self.size)
    }

    /// With the upper left corner here.
    pub fn paint_at(&self, painter: &Painter, corner: Pos2, ink: Color32) {
        let lift = vec2(0.0, theme::lift(Align2::LEFT_CENTER, self.size));
        painter.galley_with_override_text_color(corner + lift, self.galley.clone(), ink);
    }

    /// Below the quiet word, whose left end is at `at` in the middle of its height. Returns the same place at the end
    /// of the last line.
    pub fn paint(&self, painter: &Painter, at: Pos2, ink: Color32) -> Pos2 {
        let first = at.y + BELOW + self.size / 2.0;
        let corner = pos2(at.x, first - pitch(self.size) / 2.0);
        self.paint_at(painter, corner, ink);
        let last = self.galley.rows.last().and_then(|row| row.glyphs.last());
        let wide = last.map_or(0.0, |glyph| glyph.max_x());
        pos2(at.x + wide, at.y + self.deep())
    }
}

/// From one line to the next. The names stand in one block each, closer than a text.
fn pitch(size: f32) -> f32 {
    (size * 1.05).round()
}

/// The least width in which the words stand on so many lines.
fn narrowest(words: &str, lines: usize, wide: &dyn Fn(&str) -> f32) -> f32 {
    let whole = wide(words);
    if lines < 2 {
        return whole;
    }
    let broken = words.match_indices(' ').map(|(i, _)| {
        let rest = narrowest(&words[i + 1..], lines - 1, wide);
        wide(&words[..i]).max(rest)
    });
    broken.fold(whole, f32::min)
}

/// The cabinet and its microphone stand beside each other at the foot of the amplifier, in as few lines as fit there.
pub struct Pair {
    pub cab: Name,
    pub mic: Name,
}

impl Pair {
    fn fitting(painter: &Painter, words: &Words, size: f32, room: f32) -> Option<Self> {
        // Why a microphone is not used takes more words than its name.
        let (mic, small, most) = match words.idle {
            Some(why) => (why, size::SMALL, 3),
            None => (words.mic, size, 2),
        };
        let lines = [(1, 1), (1, 2), (2, 1), (2, 2), (1, 3), (2, 3)];
        let lines = lines.into_iter().filter(|(_, mic)| *mic <= most);
        let mut all = lines.map(|(of_cab, of_mic)| Self {
            cab: Name::within(painter, words.cab, size, of_cab),
            mic: Name::within(painter, mic, small, of_mic),
        });
        all.find(|pair| pair.cab.wide + pair.mic.wide <= room)
    }

    /// In an amplifier between these edges.
    pub fn new(painter: &Painter, words: &Words, size: f32, unit: Rangef) -> Self {
        let room = Self::room(unit.span());
        Self::fitting(painter, words, size, room).unwrap_or_else(|| {
            let half = |words| Name::new(painter, words, size, room / 2.0, 2);
            Self {
                cab: half(words.cab),
                mic: half(words.idle.unwrap_or(words.mic)),
            }
        })
    }

    /// For the names alone. Each has the sign of its menu behind it, and there is air between the two.
    fn room(unit: f32) -> f32 {
        unit + AROUND - BESIDE_SWITCH - 2.0 * SIGN_END - 2.0 * APART
    }

    /// Where the microphone begins in an amplifier between these edges: below the knob `aligned`, if the cabinet leaves
    /// it that place.
    pub fn mic_at(&self, unit: Rangef, aligned: f32) -> f32 {
        let after = unit.min + BESIDE_SWITCH + self.cab.wide + SIGN_END + 2.0 * APART;
        let last = unit.max + AROUND - SIGN_END - self.mic.wide;
        // What is left over lies on both sides of the gap.
        let spare = ((last - after) / 2.0).clamp(0.0, 4.0);
        aligned.max(after + spare).min(last)
    }
}

/// What stands on the board, in words.
pub struct Words {
    pub voice: String,
    /// What sounds with it, if that is another instrument.
    pub with: Option<String>,
    pub comp: &'static str,
    /// Empty places say how they are filled.
    pub dirt: &'static str,
    pub amp: &'static str,
    /// Of an amplifier that has more than one.
    pub circuit: Option<&'static str>,
    pub cab: &'static str,
    pub mic: &'static str,
    /// Why the microphone is not in use, whatever is chosen.
    pub idle: Option<&'static str>,
    pub motion: &'static str,
    pub echo: &'static str,
    pub space: &'static str,
}

impl Words {
    pub fn of(sound: &Patch, catalog: &Catalog) -> Self {
        let shape = &sound.shape;
        let mut voices = sound.layers.iter();
        let mut voice = || voices.next().map(|l| voices::name_of(&l.voice, catalog));
        let (first, second) = (voice().unwrap_or_default(), voice());
        let straight = rh_dsp::fx::cab::resolve_cab(shape.amp, shape.cab) == CabKind::Direct;
        let why = match (shape.cab, shape.amp) {
            (CabKind::Direct, _) => "Not used with Direct",
            (_, AmpKind::None) => "Not used without an amp",
            _ => "Not used with this amp",
        };
        Self {
            // Twice the same instrument is still one to the player.
            with: second.filter(|second| *second != first),
            voice: first,
            comp: kinds::name_of(&kinds::COMPS, &shape.comp),
            dirt: match sound.dirt.kind {
                DirtKind::None => "Add dirt",
                kind => kinds::name_of(&kinds::DIRTS, &kind),
            },
            amp: match shape.amp {
                AmpKind::None => "Add an amp",
                kind => kinds::name_of(&kinds::AMPS, &kind),
            },
            circuit: (!matches!(shape.amp, AmpKind::None | AmpKind::Tape))
                .then(|| kinds::name_of(&kinds::AMP_MODS, &shape.amp_mod)),
            cab: kinds::name_of(&kinds::CABS, &shape.cab),
            mic: kinds::name_of(&kinds::MICS, &shape.mic),
            idle: straight.then_some(why),
            motion: match sound.motion {
                MotionKind::None => "Add motion",
                kind => kinds::name_of(&kinds::MOTIONS, &kind),
            },
            echo: kinds::name_of(&kinds::ECHOES, &shape.echo_kind),
            space: kinds::name_of(&kinds::SPACES, &shape.space_kind),
        }
    }

    /// The largest size in which all of them fit there.
    pub fn size(&self, painter: &Painter, places: &Places) -> f32 {
        let [voice, comp, dirt, amp, motion, echo, space] = places.units.map(|unit| unit.width());
        let step = places.step;
        let fits = |size: &f32| {
            let fits =
                |words, room, lines| Name::fitting(painter, words, *size, room, lines).is_some();
            let in_two = |words, unit: f32| fits(words, room(unit), 2);
            in_two(&self.voice, voice)
                && in_two(self.comp, comp)
                && in_two(self.dirt, dirt)
                && in_two(self.motion, motion)
                && in_two(self.echo, echo)
                && in_two(self.space, space)
                && fits(self.amp, room_of_amp(step), 1)
                && self.circuit.is_none_or(|it| fits(it, room(2.0 * step), 1))
                && Pair::fitting(painter, self, *size, Pair::room(amp)).is_some()
        };
        let largest = if places.look.wide { 21.0 } else { 18.0 };
        let sizes = [21.0, 20.0, 18.0, 17.0, 16.0].into_iter();
        let mut sizes = sizes.filter(|size| *size <= largest);
        sizes.find(fits).unwrap_or(size::SMALL)
    }
}

/// For a name in a unit that is so wide. The sign of its menu reaches as far as what can be touched there.
pub fn room(unit: f32) -> f32 {
    unit + AROUND - SIGN_END - 1.0
}

/// For the name of the amplifier, before that of its circuit.
pub fn room_of_amp(step: f32) -> f32 {
    circuit_at(step) - 2.0 * APART - SIGN_END
}

/// From the left edge of the amplifier to its circuit, which stands above the knob `Middle`.
pub fn circuit_at(step: f32) -> f32 {
    3.0 * step
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every letter is one wide.
    fn letters(words: &str) -> f32 {
        words.chars().count() as f32
    }

    #[test]
    fn lines_are_broken_where_they_are_shortest() {
        let wide = |words, lines| narrowest(words, lines, &letters);
        assert_eq!(wide("Close dynamic", 1), 13.0);
        assert_eq!(wide("Close dynamic", 2), 7.0);
        assert_eq!(wide("Dynamic and ribbon", 2), 10.0, "and ribbon");
        assert_eq!(wide("Not used without an amp", 3), 8.0, "Not used");
        assert_eq!(wide("Fuzz", 3), 4.0);
    }
}
