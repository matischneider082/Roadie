//! Which recording to play for a key and a velocity.
//!
//! Recorded instruments come with a handful of loudness layers. Switching between them would be
//! heard as steps, and blending two recordings of the same note makes them cancel in places. So one
//! recording plays at a time, and is bent towards where it should be: the layers' measured loudness
//! and brightness are points on two curves over velocity, and the voice corrects each recording to
//! lie exactly on them. Either side of a boundary then sounds the same, and five layers feel like
//! fifty.

use super::colour;
use crate::samples::{Part, SampleSet, Zone};
use rh_model::Category;
use std::ops::Range;

/// At the softest touch, highs are this much below those of the softest recording.
const SOFT_DULL_DB: f32 = 9.0;
/// Between the softest and hardest touch there are at least this many decibels, even when the
/// recordings were all brought to one level.
const LEAST_RANGE_DB: f32 = 12.0;
/// Rounds of one layer keep natural differences up to this size.
const NATURAL_DB: f32 = 1.2;

/// Recordings of one key at one loudness.
#[derive(Clone, Debug)]
pub struct Layer {
    /// Velocity, 0..=1, up to which it plays.
    edge: f32,
    /// Velocity at which it needs no correction.
    centre: f32,
    loudness: f32,
    brightness: f32,
    /// Into [`Map::zones`].
    rounds: Range<u32>,
}

/// What a recording should sound like at some velocity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    pub loudness: f32,
    pub brightness: f32,
}

type Row = [Range<u32>; 128];

/// Looked up on the audio thread, built off it.
pub struct Map {
    layers: Vec<Layer>,
    zones: Vec<u32>,
    /// For each key, into `layers`.
    notes: Row,
    releases: Row,
    noises: Row,
}

impl Map {
    pub fn new(set: &SampleSet) -> Self {
        let drums = set.info.category == Category::Drums;
        let mut it = Self {
            layers: vec![],
            zones: vec![],
            notes: std::array::from_fn(|_| 0..0),
            releases: std::array::from_fn(|_| 0..0),
            noises: std::array::from_fn(|_| 0..0),
        };
        for part in [Part::Note, Part::Release, Part::Noise] {
            for key in 0..128 {
                let range = it.add_key(&set.zones, part, key as u8, drums);
                it.row_mut(part)[key] = range;
            }
        }
        it
    }

    fn row(&self, part: Part) -> &Row {
        match part {
            Part::Note => &self.notes,
            Part::Release => &self.releases,
            Part::Noise => &self.noises,
        }
    }
    fn row_mut(&mut self, part: Part) -> &mut Row {
        match part {
            Part::Note => &mut self.notes,
            Part::Release => &mut self.releases,
            Part::Noise => &mut self.noises,
        }
    }

    fn add_key(&mut self, zones: &[Zone], part: Part, key: u8, drums: bool) -> Range<u32> {
        let mut here: Vec<(usize, &Zone)> = zones
            .iter()
            .enumerate()
            .filter(|(_, z)| z.part == part && !z.is_empty())
            .collect();
        here = nearest(here, key, drums);
        here.sort_by_key(|(i, z)| (z.vels[0] as u16 + z.vels[1] as u16, z.vels, z.round, *i));

        let first = self.layers.len();
        for group in here.chunk_by(|(_, a), (_, b)| a.vels == b.vels) {
            let from = self.zones.len() as u32;
            self.zones.extend(group.iter().map(|(i, _)| *i as u32));
            let mean = |f: fn(&Zone) -> f32| {
                group.iter().map(|(_, z)| f(z)).sum::<f32>() / group.len() as f32
            };
            let vels = group[0].1.vels.map(|v| v as f32 / 127.0);
            self.layers.push(Layer {
                edge: vels[1],
                centre: (vels[0] + vels[1]) / 2.0,
                loudness: mean(|z| z.loudness),
                brightness: mean(|z| z.brightness),
                rounds: from..self.zones.len() as u32,
            });
        }
        tidy(&mut self.layers[first..]);
        first as u32..self.layers.len() as u32
    }

    /// The layers of a key, softest first. Empty when the instrument has nothing of this kind.
    pub fn layers(&self, part: Part, key: f32) -> &[Layer] {
        let range = &self.row(part)[key.round().clamp(0.0, 127.0) as usize];
        &self.layers[range.start as usize..range.end as usize]
    }

    /// The recordings of a layer that take turns.
    pub fn rounds(&self, layer: &Layer) -> &[u32] {
        &self.zones[layer.rounds.start as usize..layer.rounds.end as usize]
    }
}

/// Drums that can stand in for each other, on General MIDI keys.
const FAMILIES: [&[u8]; 7] = [
    &[35, 36],
    &[38, 40],
    &[42, 44, 46],
    &[41, 43, 45, 47, 48, 50],
    &[49, 52, 55, 57],
    &[51, 53, 59],
    &[70, 69, 82],
];

/// The recordings made for a key. Keys nobody recorded borrow the nearest that somebody did; a drum
/// only takes a relative.
fn nearest(mut zones: Vec<(usize, &Zone)>, key: u8, drums: bool) -> Vec<(usize, &Zone)> {
    let away = |z: &Zone| (z.keys[0].saturating_sub(key)).max(key.saturating_sub(z.keys[1]));
    if drums && zones.iter().all(|(_, z)| away(z) > 0) {
        let family = FAMILIES.iter().find(|f| f.contains(&key));
        zones.retain(|(_, z)| family.is_some_and(|f| f.contains(&z.keys[0])));
    }
    // With neighbours equally far on both sides, one of them has to win.
    let far = |z: &Zone| (away(z), away(z) > 0 && z.keys[0] > key);
    let best = zones.iter().map(|(_, z)| far(z)).min();
    zones.retain(|(_, z)| Some(far(z)) == best);
    zones
}

/// Meet in the middle where layers leave gaps or overlap, and make sure that harder is louder.
fn tidy(layers: &mut [Layer]) {
    for i in 1..layers.len() {
        let (below, above) = (&layers[i - 1], &layers[i]);
        let least = below.loudness + LEAST_RANGE_DB * (above.centre - below.centre);
        let floor = 2.0 * above.centre - above.edge;
        let edge = (below.edge + floor) / 2.0;
        layers[i - 1].edge = edge;
        layers[i].loudness = layers[i].loudness.max(least);
    }
    if let Some(last) = layers.last_mut() {
        last.edge = f32::INFINITY;
    }
}

/// The layer that plays at this velocity.
pub fn pick(layers: &[Layer], vel: f32) -> Option<&Layer> {
    layers.iter().find(|l| vel <= l.edge)
}

/// How much louder a velocity is than another, in dB, where no recording says so: in proportion, as
/// with the modelled voices.
fn touch(vel: f32, than: f32) -> f32 {
    20.0 * ((vel + 0.01) / (than + 0.01)).log10()
}

/// The curves through the layers' loudness and brightness.
pub fn aim(layers: &[Layer], vel: f32) -> Aim {
    let vel = if vel.is_finite() { vel } else { 0.0 };
    let (Some(first), Some(last)) = (layers.first(), layers.last()) else {
        return Aim {
            loudness: 0.0,
            brightness: 0.0,
        };
    };
    if vel < first.centre {
        let below = 1.0 - vel / first.centre.max(1e-3);
        return Aim {
            loudness: first.loudness + touch(vel, first.centre),
            brightness: first.brightness - SOFT_DULL_DB * below,
        };
    }
    if vel >= last.centre {
        let above = vel - last.centre;
        return Aim {
            loudness: last.loudness + touch(vel, last.centre),
            brightness: last.brightness + 8.0 * above,
        };
    }
    let i = layers
        .iter()
        .position(|l| vel < l.centre)
        .unwrap_or(1)
        .max(1);
    let (a, b) = (&layers[i - 1], &layers[i]);
    let part = (vel - a.centre) / (b.centre - a.centre).max(1e-3);
    Aim {
        loudness: a.loudness + (b.loudness - a.loudness) * part,
        brightness: a.brightness + (b.brightness - a.brightness) * part,
    }
}

/// Decibels to add to `zone`, and how much brighter it has to be, to meet the aim.
pub fn correction(zone: &Zone, layer: &Layer, aim: Aim) -> Aim {
    let natural = (zone.loudness - layer.loudness).clamp(-NATURAL_DB, NATURAL_DB);
    let brightness = (aim.brightness - zone.brightness).clamp(-14.0, 9.0);
    Aim {
        loudness: aim.loudness + natural - zone.loudness - colour::lift(zone, brightness),
        brightness,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::samples::Habits;
    use rh_model::InstrumentInfo;

    fn zone(keys: [u8; 2], vels: [u8; 2], loudness: f32, brightness: f32) -> Zone {
        Zone {
            keys,
            vels,
            loudness,
            brightness,
            frames: vec![1; 100].into(),
            ..Zone::default()
        }
    }

    pub fn map(zones: Vec<Zone>) -> Map {
        let info = InstrumentInfo {
            id: "test".into(),
            name: "Test".into(),
            category: Category::Keys,
            blurb: String::new(),
            low_key: 0,
            high_key: 127,
            size_mb: 0.0,
            credit: String::new(),
        };
        Map::new(&SampleSet {
            info,
            habits: Habits::default(),
            zones,
        })
    }

    #[test]
    fn the_curves_never_jump_and_harder_is_louder() {
        // The third layer was recorded softer than the second, as happens.
        let m = map(vec![
            zone([0, 127], [0, 39], -30.0, -20.0),
            zone([0, 127], [40, 79], -22.0, -12.0),
            zone([0, 127], [80, 109], -23.0, -9.0),
            zone([0, 127], [110, 127], -12.0, -4.0),
        ]);
        let layers = m.layers(Part::Note, 60.0);
        assert_eq!(layers.len(), 4);
        let mut last = aim(layers, 0.0);
        for i in 1..=1000 {
            let now = aim(layers, i as f32 / 1000.0);
            assert!(now.loudness > last.loudness && now.loudness - last.loudness < 0.9);
            assert!((now.brightness - last.brightness).abs() < 0.1);
            last = now;
        }
    }

    #[test]
    fn every_key_and_velocity_finds_a_recording() {
        let m = map(vec![
            zone([40, 50], [0, 60], -30.0, 0.0),
            zone([40, 50], [70, 127], -20.0, 0.0),
            zone([60, 64], [0, 127], -20.0, 0.0),
        ]);
        for key in 0..128 {
            for vel in 0..=20 {
                let layers = m.layers(Part::Note, key as f32);
                let layer = pick(layers, vel as f32 / 20.0).expect("a layer");
                assert_eq!(m.rounds(layer).len(), 1);
            }
        }
        // Between two ranges the nearer one wins, and gaps in velocity are shared.
        assert_eq!(m.layers(Part::Note, 53.0).len(), 2);
        assert_eq!(m.layers(Part::Note, 57.0).len(), 1);
        let layers = m.layers(Part::Note, 45.0);
        assert!(
            (layers[0].edge * 127.0 - 65.0).abs() < 0.1,
            "{}",
            layers[0].edge * 127.0
        );
        assert!(m.layers(Part::Release, 60.0).is_empty());
    }

    #[test]
    fn non_finite_velocity_does_not_panic_aim() {
        let single = map(vec![zone([0, 127], [0, 127], -20.0, -5.0)]);
        let multi = map(vec![
            zone([0, 127], [0, 63], -30.0, -10.0),
            zone([0, 127], [64, 127], -18.0, -4.0),
        ]);
        for m in [&single, &multi] {
            let layers = m.layers(Part::Note, 60.0);
            for vel in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let got = aim(layers, vel);
                assert!(got.loudness.is_finite() && got.brightness.is_finite());
            }
        }
    }
}
