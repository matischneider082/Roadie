//! Choosing sounds, and telling whether two are the same.

use crate::sanitize::sanitize;
use rh_dsp::{factory_patches, find_patch};
use rh_model::*;

/// The first of `ids` that exists, else the first sound of the category, else the default sound.
pub fn pick(category: Category, ids: &[&str]) -> Patch {
    ids.iter()
        .find_map(|id| find_patch(id))
        .or_else(|| factory_patches().iter().find(|p| p.category == category))
        .unwrap_or(&factory_patches()[0])
        .clone()
}

/// The drum sound a groove for `kit` is played on.
pub fn drums(kit: Kit) -> Patch {
    // By id first: it stays when a kit is replaced by a recorded one, which has no `Kit`.
    let id = match kit {
        Kit::Brushes => "slow-soul-kit",
        Kit::Studio => "studio-kit",
        Kit::Vinyl => "vinyl-kit",
        Kit::Machine => "machine-kit",
    };
    let known = find_patch(id).filter(|p| p.category == Category::Drums);
    known.cloned().unwrap_or_else(|| similar_drums(kit))
}

fn similar_drums(kit: Kit) -> Patch {
    let drums = || {
        factory_patches()
            .iter()
            .filter(|p| p.category == Category::Drums)
    };
    drums()
        .find(|p| {
            p.layers
                .iter()
                .any(|l| matches!(&l.voice, VoiceParams::Drums(d) if d.kit == kit))
        })
        .or_else(|| drums().next())
        .cloned()
        .unwrap_or_else(|| plain_drums(kit))
}

fn plain_drums(kit: Kit) -> Patch {
    Patch {
        id: "drums".into(),
        name: "Drums".into(),
        category: Category::Drums,
        blurb: "A plain drum kit".into(),
        layers: vec![Layer {
            voice: VoiceParams::Drums(DrumParams {
                kit,
                ..DrumParams::default()
            }),
            level: 1.0,
            transpose: 0,
            pan: 0.0,
        }],
        dirt: Default::default(),
        bypass: Default::default(),
        shape: Shape::default(),
        motion: MotionKind::None,
        macros: NEUTRAL_MACROS,
        play: PlayStyle::default(),
        gain_db: 0.0,
    }
}

/// A factory sound or one of the player's own.
pub fn find<'a>(mine: &'a [Patch], id: &str) -> Option<&'a Patch> {
    find_patch(id)
        .or_else(|| crate::songs::tone(id))
        .or_else(|| mine.iter().find(|p| p.id == id))
}

/// `offset` steps further through the factory sounds and then the player's own, going round at the
/// ends. Drums stay drums.
pub fn step<'a>(mine: &'a [Patch], from: &Patch, offset: i32) -> Option<&'a Patch> {
    let is_drums = from.category == Category::Drums;
    let same_kind = |p: &&Patch| (p.category == Category::Drums) == is_drums;
    let all = factory_patches().iter().chain(mine);
    let list: Vec<_> = all.filter(same_kind).collect();
    let count = list.len() as i64;
    let at = match list.iter().position(|p| p.id == from.id) {
        Some(i) => i as i64 + offset as i64,
        None if offset > 0 => offset as i64 - 1,
        None => offset as i64,
    };
    (count > 0).then(|| list[at.rem_euclid(count) as usize])
}

/// Would nobody hear a difference, whatever the sounds are called?
pub fn same_sound(a: &Patch, b: &Patch) -> bool {
    a.macros == b.macros && same_voice(a, b)
}

/// Do they differ in nothing but their labels and the positions of the knobs?
pub fn same_voice(a: &Patch, b: &Patch) -> bool {
    // Taken apart in full so that a new field cannot be forgotten here.
    let Patch {
        id: _,
        name: _,
        category: _,
        blurb: _,
        layers,
        dirt,
        bypass,
        shape,
        motion,
        macros: _,
        play,
        gain_db,
    } = a;
    *layers == b.layers
        && *dirt == b.dirt
        && *bypass == b.bypass
        && *shape == b.shape
        && *motion == b.motion
        && *play == b.play
        && *gain_db == b.gain_db
}

/// Make a sound from a saved song safe to play. A damaged one becomes the factory sound it was
/// based on, if there is one.
pub fn repair(patch: &mut Patch) {
    // Numbers too large for an f32 were read as infinity, which JSON can only write as null.
    let finite = serde_json::to_value(&*patch).is_ok_and(|v| !has_null(&v));
    let factory = find(&[], &patch.id).filter(|_| !finite || patch.layers.is_empty());
    *patch = sanitize(factory.unwrap_or(patch).clone());
}

fn has_null(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Null => true,
        serde_json::Value::Array(items) => items.iter().any(has_null),
        serde_json::Value::Object(fields) => fields.values().any(has_null),
        _ => false,
    }
}
