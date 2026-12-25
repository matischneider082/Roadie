//! From downloaded recordings to an instrument.
//!
//! 1. Read every file the recipe's maps recognise, cut the silence before the attack.
//! 2. Measure the pitch. File names say which note was meant, the measurement how far off it was. If
//!    most files are a whole octave away from their names, the names are what is wrong.
//! 3. Give every recording the keys halfway to its neighbours.
//! 4. Cut tails and find loops, shorter and shorter until the pack is small enough.
//! 5. Bring neighbouring keys to the same loudness, keep the layers in order, and match the whole to
//!    the modelled voice that stands in for it.

use crate::{
    audio::Audio,
    db, gain,
    held::{self, Voice},
    looping, mix,
    neighbours::{self, Note},
    pitch, plucked,
    recipe::{Channels, Looping, Named, Recipe},
    shape, sides, spectrum, tone, Result,
};
use rh_dsp::{
    samples::{write_pack, Habits, Part, SampleSet, Zone},
    voices::sampled::stand_in_for,
    TrackSound, MAX_BLOCK,
};
use rh_model::*;
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
    thread,
};

const THREADS: usize = 3;
/// Highest peak a recording is stored at.
const PEAK: f32 = 0.98;
/// Harder layers are at least this much louder.
const LAYER_STEP_DB: f32 = 1.5;
/// Between the softest and the hardest layer, unless the recipe says otherwise. Real pianos go further,
/// but guitar strings do not tell a computer that much.
const USUAL_RANGE_DB: [f32; 2] = [8.0, 22.0];
/// Decibels per second by which a note that rings on in a loop dies away at least.
const SLOWEST_FALL: f32 = 1.5;
/// Velocity at which instruments are compared with each other.
const USUAL_VEL: u8 = 90;

/// A finished pack and what there is to say about how it was made.
pub struct Built {
    pub pack: Vec<u8>,
    pub set: SampleSet,
    pub notes: Vec<String>,
}

/// A recording on its way into the pack.
struct Take {
    named: Named,
    audio: Audio,
    /// Pitch, or the middle of its keys when it has none.
    root: f32,
    keys: [u8; 2],
}

/// Build the instrument of `recipe` from the files in `folder`.
pub fn build(recipe: &Recipe, folder: &Path, say: &dyn Fn(&str)) -> Result<Built> {
    let mut notes = vec![];
    let mut files = crate::fetch::files(folder)?;
    files.retain(|f| !recipe.leave_out.iter().any(|part| f.contains(part)));
    let mut named = vec![];
    for (at, map) in recipe.maps.iter().enumerate() {
        let found = map.name(&files)?;
        if found.is_empty() {
            return Err(format!("no file matches {}", map.files));
        }
        named.extend(found.into_iter().map(|n| Named { map: at, ..n }));
    }
    say(&format!(
        "{}: reading {} recordings",
        recipe.id,
        named.len()
    ));
    let mut takes = parallel(named, |named| read(recipe, folder, named))?;
    say("  measuring pitch");
    tune(recipe, &mut takes, &mut notes);
    let mut takes = hold(recipe, takes)?;
    let played = takes.iter_mut().filter(|t| t.named.part == Part::Note);
    let played = played.map(|t| Note {
        layer: t.named.layer,
        root: t.root,
        audio: &mut t.audio,
    });
    let mut played: Vec<Note> = played.collect();
    let mut sound = recipe.sound.clone();
    if sound.quiet_below {
        played.iter_mut().for_each(plucked::quiet_below);
    }
    if is_plucked(recipe) {
        // Strings do not die away at one pace; they have their own way of being evened out.
        plucked::even_ring(&mut played, sound.even_ring, sound.faded);
        sound.even_ring = 0.0;
    }
    neighbours::even(played, &sound);
    spread(recipe, &mut takes);

    let (zones, streams) = fit(recipe, &takes, &mut notes, say)?;
    let mut set = SampleSet {
        info: info(recipe, &takes, 0),
        habits: Habits {
            release_secs: recipe.release_secs,
            undamped_from: recipe.undamped_from,
            chokes: recipe.chokes.clone(),
            gain_db: 0.0,
        },
        zones,
    };
    mix::balance(&mut set.zones, takes.iter().map(|t| &t.named.mix));
    even_out(recipe, &mut set.zones);
    if is_plucked(recipe) {
        plucked::join_layers(&mut set);
    }
    say("  comparing loudness with the modelled voice");
    set.habits.gain_db = match_loudness(&set) + recipe.sound.gain_db;
    set.info = info(recipe, &takes, streams.iter().map(Vec::len).sum());
    let pack = write_pack(&set, &streams)?;
    Ok(Built { pack, set, notes })
}

/// Do something with every item on a few threads, keeping the order.
fn parallel<T: Send, R: Send>(
    items: Vec<T>,
    work: impl Fn(T) -> Result<R> + Sync,
) -> Result<Vec<R>> {
    let count = items.len();
    let items: Vec<Mutex<Option<T>>> = items.into_iter().map(|i| Mutex::new(Some(i))).collect();
    let results: Vec<Mutex<Option<Result<R>>>> = (0..count).map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    thread::scope(|scope| {
        for _ in 0..THREADS {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(slot) = items.get(i) else { return };
                let item = slot.lock().ok().and_then(|mut s| s.take());
                if let (Some(item), Ok(mut result)) = (item, results[i].lock()) {
                    *result = Some(work(item));
                }
            });
        }
    });
    results
        .into_iter()
        .map(|r| {
            r.into_inner()
                .ok()
                .flatten()
                .unwrap_or(Err("a helper stopped".into()))
        })
        .collect()
}

fn read(recipe: &Recipe, folder: &Path, named: Named) -> Result<Take> {
    let mut audio = named.mix.read(folder, &named.file)?;
    audio.sides = match (recipe.sound.channels, audio.sides.len()) {
        (Channels::Stereo, _) | (_, 1) => audio.sides,
        (Channels::Mono, _) => vec![audio.mono()],
        (Channels::Left, _) => audio.sides.into_iter().take(1).collect(),
        (Channels::Right, _) => audio.sides.into_iter().skip(1).collect(),
    };
    let usual = if audio.rate > 48_000.0 {
        // Half or a quarter where possible.
        if audio.rate % 44_100.0 == 0.0 {
            44_100.0
        } else {
            48_000.0
        }
    } else {
        audio.rate
    };
    let fixes = || {
        recipe
            .fixes
            .iter()
            .filter(|f| named.file.contains(&f.files))
    };
    if fixes().any(|f| f.mend) {
        plucked::mend(&mut audio);
    }
    audio = audio.at_rate(recipe.sound.rate.unwrap_or(usual).min(audio.rate));
    tone::apply(&mut audio, &recipe.sound.tone);
    let mut named = named;
    for fix in recipe
        .fixes
        .iter()
        .filter(|f| named.file.contains(&f.files))
    {
        tone::apply(&mut audio, &fix.tone);
        named.gain_db += fix.gain_db;
        let skip = ((fix.skip_ms * audio.rate / 1000.0) as usize).min(audio.len() / 2);
        audio
            .sides
            .iter_mut()
            .for_each(|side| drop(side.drain(..skip)));
    }
    if shape::peak(&audio) < gain(-70.0) {
        return Err(format!("{}: this recording is silent", named.file));
    }
    let attack_db = named.mix.attack_db.unwrap_or(recipe.sound.attack_db);
    shape::trim_start(&mut audio, attack_db);
    if let Some(amount) = recipe.sound.balance {
        sides::settle(&mut audio, amount);
    }
    if let Some(width) = recipe.sound.width {
        sides::narrow(&mut audio, width);
    }
    Ok(Take {
        root: named.key.map_or(60.0, f32::from) - named.mix.semitones,
        keys: [0, 127],
        named,
        audio,
    })
}

// ------------------------------------------------------------------------------------------- pitch

fn has_pitch(recipe: &Recipe, take: &Take) -> bool {
    take.named.key.is_some()
        && take.named.part == Part::Note
        && recipe.category != Category::Drums
        && !recipe.sound.trust_names
}

fn tune(recipe: &Recipe, takes: &mut [Take], notes: &mut Vec<String>) {
    let octaves = named_octave(recipe, takes);
    if octaves != 0 {
        notes.push(format!(
            "The files' names are {octaves:+} octaves off; corrected."
        ));
        for take in takes.iter_mut() {
            let shifted = |k: u8| (k as i32 + 12 * octaves).clamp(0, 127) as u8;
            take.named.key = take.named.key.map(shifted);
            take.root = take.named.key.map_or(take.root, f32::from);
        }
    }
    let mut worst = (0.0f32, String::new());
    for take in takes.iter_mut().filter(|t| has_pitch(recipe, t)) {
        let mono = take.audio.mono();
        let name = take.root;
        let measure = match recipe.category {
            _ if recipe.looping() == Looping::Hold => pitch::settled,
            Category::Guitar | Category::Bass => plucked::settled,
            _ => pitch::struck,
        };
        match measure(&mono, take.audio.rate, name) {
            Some(pitch) if (pitch - name).abs() < 0.9 => {
                take.root = pitch;
                let off = (pitch - name).abs() * 100.0;
                if off > worst.0 {
                    worst = (off, take.named.file.clone());
                }
            }
            _ => notes.push(format!(
                "{}: no clear pitch, taking its name's word",
                take.named.file
            )),
        }
        // A file under the wrong name shows as a clear pitch elsewhere.
        if let Some(heard) = pitch::guess(&mono, take.audio.rate) {
            let away = heard - name;
            let octave = (away / 12.0).round() * 12.0;
            if (away - octave).abs() > 0.9 {
                notes.push(format!(
                    "{}: sounds like key {heard:.1} rather than {name}",
                    take.named.file
                ));
            }
        }
    }
    if worst.0 > 0.0 {
        notes.push(format!(
            "Furthest from its name: {} by {:.0} cents",
            worst.1, worst.0
        ));
    }
}

/// How many octaves the names are away from what is heard, if most agree.
fn named_octave(recipe: &Recipe, takes: &[Take]) -> i32 {
    let mut votes: BTreeMap<i32, usize> = BTreeMap::new();
    for take in takes.iter().filter(|t| has_pitch(recipe, t)) {
        let Some(heard) = pitch::guess(&take.audio.mono(), take.audio.rate) else {
            continue;
        };
        let octaves = ((heard - take.root) / 12.0).round();
        if (heard - take.root - 12.0 * octaves).abs() < 0.9 {
            *votes.entry(octaves as i32).or_default() += 1;
        }
    }
    let total: usize = votes.values().sum();
    let most = votes.into_iter().max_by_key(|v| v.1);
    most.filter(|(_, n)| n * 3 > total * 2)
        .map_or(0, |(octaves, _)| octaves)
}

// ------------------------------------------------------------------------------------- held notes

/// What only bows and winds need, if the recipe asks for it: see [`held`].
fn hold(recipe: &Recipe, takes: Vec<Take>) -> Result<Vec<Take>> {
    let held = &recipe.sound.held;
    if recipe.looping() != Looping::Hold {
        return Ok(takes);
    }
    let takes = parallel(takes, |mut take| {
        if take.named.part == Part::Note {
            let attack_db = take.named.mix.attack_db.unwrap_or(recipe.sound.attack_db);
            held.prepare(&mut take.audio, take.root, attack_db);
        }
        Ok(take)
    })?;
    let mut takes = if held.sections {
        join(recipe, takes)?
    } else {
        takes
    };
    if held.even_partials > 0.0 {
        let notes = takes.iter_mut().filter(|t| t.named.part == Part::Note);
        let notes = notes.map(|t| spectrum::Note {
            layer: t.named.layer,
            root: t.root,
            audio: &mut t.audio,
        });
        spectrum::even(&mut notes.collect::<Vec<_>>(), held.even_partials.min(1.0));
    }
    Ok(takes)
}

/// One instrument from sections that overlap. Each key gets a recording of its own, made of the
/// nearest one of every section that reaches it.
fn join(recipe: &Recipe, takes: Vec<Take>) -> Result<Vec<Take>> {
    let range = |t: &Take| recipe.maps[t.named.map].keys.unwrap_or([0, 127]);
    let mut keys: Vec<(u8, usize)> = takes
        .iter()
        .filter_map(|t| Some((t.named.key?, t.named.layer)))
        .collect();
    keys.sort_unstable();
    // Recordings a semitone apart would only take up space.
    keys.dedup_by(|b, a| b.1 == a.1 && b.0 <= a.0 + 1);
    parallel(keys, |(key, layer)| {
        let mut nearest: BTreeMap<usize, &Take> = BTreeMap::new();
        for take in takes.iter().filter(|t| t.named.layer == layer) {
            let away = |t: &Take| (t.root - key as f32).abs();
            let best = nearest.entry(take.named.map).or_insert(take);
            if away(take) < away(best) {
                *best = take;
            }
        }
        let mut voices: Vec<(Voice, f32, &Take)> = vec![];
        for (map, take) in &nearest {
            let others: Vec<[u8; 2]> = nearest
                .iter()
                .filter(|(other, _)| *other != map)
                .map(|(_, t)| range(t))
                .collect();
            let share = held::share(key, range(take), &others);
            if share > 0.05 {
                let voice = Voice {
                    audio: &take.audio,
                    root: take.root,
                };
                voices.push((voice, share, take));
            }
        }
        voices.sort_by(|a, b| b.1.total_cmp(&a.1));
        let main = voices.first().ok_or("sections leave a gap".to_string())?.2;
        let named = Named {
            key: Some(key),
            ..main.named.clone()
        };
        let parts: Vec<(Voice, f32)> = voices.into_iter().map(|(v, s, _)| (v, s)).collect();
        Ok(Take {
            named,
            audio: held::together(key as f32, &parts),
            root: key as f32,
            keys: [0, 127],
        })
    })
}

// -------------------------------------------------------------------------------------------- keys

/// Recordings are played for the keys halfway to their neighbours of the same kind and layer.
///
/// A layer may stop before the others do, as hard strokes at the top of a keyboard are often not worth
/// recording. It then ends there too, and the layers that go on share the velocities.
fn spread(recipe: &Recipe, takes: &mut [Take]) {
    let mut recorded: BTreeMap<Part, Vec<u8>> = BTreeMap::new();
    for take in takes.iter() {
        recorded
            .entry(take.named.part)
            .or_default()
            .extend(take.named.key);
    }
    let mut groups: BTreeMap<(Part, usize), Vec<usize>> = BTreeMap::new();
    for (i, take) in takes.iter().enumerate() {
        groups
            .entry((take.named.part, take.named.layer))
            .or_default()
            .push(i);
    }
    for ((part, _), members) in groups {
        let all = &recorded[&part];
        let mut keys: Vec<u8> = members.iter().filter_map(|i| takes[*i].named.key).collect();
        keys.sort_unstable();
        keys.dedup();
        for i in members {
            let Some(key) = takes[i].named.key else {
                continue;
            };
            takes[i].keys = if recipe.category == Category::Drums {
                [key, key]
            } else {
                let place = keys.partition_point(|k| *k < key);
                // Playing a recording a little lower sounds better than higher.
                let low = match place.checked_sub(1).map(|p| keys[p]) {
                    Some(below) => below + (key - below) / 2 - (key - below + 1) % 2 + 1,
                    None => {
                        let reach = beyond(false, all.iter().filter_map(|k| key.checked_sub(*k)));
                        reach.map_or(0, |keys| key.saturating_sub(keys))
                    }
                };
                let high = match keys.get(place + 1) {
                    Some(above) => key + (above - key) / 2 - (above - key + 1) % 2,
                    None => {
                        let reach = beyond(true, all.iter().filter_map(|k| k.checked_sub(key)));
                        reach.map_or(127, |keys| (key + keys).min(127))
                    }
                };
                [low.min(key), high.max(key)]
            };
        }
    }
}

/// How many keys the outermost recording of a layer covers on the far side, given how far away the
/// recordings of all layers on that side are. `None` when nobody goes much further, so that it can have
/// all the keys that are left.
fn beyond(up: bool, away: impl Iterator<Item = u8>) -> Option<u8> {
    /// Keys a recording can be moved by without sounding like something else.
    const STRETCH: u8 = 4;
    let away: Vec<u8> = away.filter(|a| *a > 0).collect();
    let furthest = away.iter().max()?;
    let next = away.iter().min()?;
    let below = next / 2 - (next + 1) % 2;
    (*furthest > STRETCH).then_some(match next {
        // The layers were not recorded on quite the same keys.
        ..=2 => STRETCH,
        // Give way at the same key as the other layers.
        _ if up => below,
        _ => next - below - 1,
    })
}

fn info(recipe: &Recipe, takes: &[Take], bytes: usize) -> InstrumentInfo {
    let notes = || takes.iter().filter(|t| t.named.part == Part::Note);
    let keys = || notes().filter_map(|t| t.named.key);
    let (low, high) = (keys().min().unwrap_or(21), keys().max().unwrap_or(108));
    let [low_key, high_key] = recipe
        .keys
        .unwrap_or(if recipe.category == Category::Drums {
            [low, high]
        } else {
            [low.saturating_sub(3), (high + 4).min(127)]
        });
    InstrumentInfo {
        id: recipe.id.clone(),
        name: recipe.name.clone(),
        category: recipe.category,
        blurb: recipe.blurb.clone(),
        low_key,
        high_key,
        size_mb: (bytes as f32 / 1e5).round() / 10.0,
        credit: recipe.credit(),
    }
}

// ----------------------------------------------------------------------------------- length and size

/// Zones and their FLAC streams, with notes as long as the size limit allows.
fn fit(
    recipe: &Recipe,
    takes: &[Take],
    notes: &mut Vec<String>,
    say: &dyn Fn(&str),
) -> Result<(Vec<Zone>, Vec<Vec<u8>>)> {
    let limit = (recipe.size_mb * 1e6) as usize;
    let mut longest = recipe.sound.longest_secs;
    for round in 0..6 {
        say(&format!(
            "  cutting to at most {longest:.1} s, looping, compressing"
        ));
        let done = parallel(takes.iter().collect(), |take| {
            let (zone, looped) = finish(recipe, take, longest);
            Ok((flac(&zone)?, zone, looped))
        })?;
        let total: usize = done.iter().map(|d| d.0.len()).sum();
        if total <= limit || round == 5 || longest < 0.4 {
            if total > limit {
                notes.push(format!(
                    "Still {} MB; use fewer keys, rounds or layers",
                    total / 1_000_000
                ));
            }
            if longest < recipe.sound.longest_secs {
                notes.push(format!(
                    "Notes were shortened to {longest:.1} s to save space"
                ));
            }
            let failed = done.iter().filter(|d| d.2 == Some(false)).count();
            if failed > 0 {
                notes.push(format!(
                    "{failed} recordings have no good place for a loop and just end"
                ));
            }
            return Ok(done
                .into_iter()
                .map(|(stream, zone, _)| (zone, stream))
                .unzip());
        }
        // Lengths differ, so shortening the longest saves less than proportionally.
        let average = takes
            .iter()
            .map(|t| t.audio.secs().min(longest))
            .sum::<f32>()
            / takes.len() as f32;
        longest = longest.min(average * 1.6) * (limit as f32 / total as f32 * 0.97).max(0.3);
    }
    Err("the pack cannot be made small enough".into())
}

/// Cut, loop and convert. Tells whether a wanted loop was found.
fn finish(recipe: &Recipe, take: &Take, longest: f32) -> (Zone, Option<bool>) {
    let mut audio = take.audio.clone();
    let end = shape::end(&audio);
    // Low strings ring longer, and are missed more when they do not.
    let deep = ((60.0 - take.root) / 30.0).exp2().clamp(0.5, 2.0);
    let most = take.named.mix.longest_secs.unwrap_or(f32::MAX);
    let cut = ((longest * deep).min(most) * audio.rate) as usize;
    let faded = plucked::faded_from(&audio).filter(|_| recipe.sound.faded);
    let note = take.named.part == Part::Note;
    let mut looped = None;
    let mut found = None;
    match recipe.looping() {
        Looping::Hold if note => {
            let held = &recipe.sound.held;
            let wish = looping::Wish {
                shortest: held.loop_secs[0],
                longest: held.loop_secs[1],
                fade: held.fade_secs,
            };
            found = looping::hold(&mut audio, take.root, wish);
            looped = Some(found.is_some());
        }
        Looping::Tail if note && (cut < end || faded.is_some() || shape::cut_off(&audio)) => {
            let from = faded.unwrap_or(end).min(end);
            found = looping::tail(&mut audio, take.root, cut.min(from));
            if let Some(it) = &mut found {
                // A string that does not seem to die away at all would ring until somebody stops it.
                it.fall = it.fall.max(SLOWEST_FALL);
            }
            looped = Some(found.is_some());
        }
        _ => {}
    }
    if found.is_none() {
        shape::trim_end(&mut audio, end.min(cut.max(1)));
    }
    fill_block(&mut audio, found);
    let top = shape::peak(&audio).max(1e-6);
    let mut scale = PEAK / top;
    if recipe.sound.save_bits {
        scale = scale.min(shape::fine_enough(&audio, top));
    }
    let sample = |x: &f32| (x * scale * 32_767.0).round().clamp(-32_768.0, 32_767.0) as i16;
    let mut zone = Zone {
        keys: take.keys,
        vels: take.named.vels,
        root: take.root,
        round: take.named.round,
        part: take.named.part,
        gain: gain(take.named.gain_db) / scale,
        sample_rate: audio.rate,
        channels: audio.sides.len() as u8,
        frames: audio.sides.iter().flatten().map(sample).collect(),
        looped: found.map(|l| [l.start, l.end]),
        fall: found.map_or(0.0, |l| l.fall),
        ..Zone::default()
    };
    zone.measure();
    if note && is_plucked(recipe) {
        zone.loudness = plucked::loudness(&zone);
    } else if note && recipe.looping() == Looping::Hold {
        zone.loudness = held::loudness(&zone);
    }
    (zone, looped)
}

/// FLAC does not allow a last block of fewer than 16 samples. Where that would happen, add what the loop
/// goes on with, or silence.
fn fill_block(audio: &mut Audio, looped: Option<looping::Loop>) {
    const FEWEST: usize = 16;
    let odd = audio.len() % flacenc::config::Encoder::default().block_size;
    if odd == 0 {
        return;
    }
    for side in &mut audio.sides {
        for i in 0..FEWEST.saturating_sub(odd) {
            let next = looped.map_or(0.0, |l| side[l.start as usize + i]);
            side.push(next);
        }
    }
}

fn is_plucked(recipe: &Recipe) -> bool {
    matches!(recipe.category, Category::Guitar | Category::Bass)
}

/// Compress a zone's recording without loss.
pub fn flac(zone: &Zone) -> Result<Vec<u8>> {
    use flacenc::{component::BitRepr, error::Verify};
    let config = flacenc::config::Encoder::default()
        .into_verified()
        .map_err(|(_, e)| format!("{e:?}"))?;
    let sides: Vec<&[i16]> = zone.sides().collect();
    let interleaved: Vec<i32> = (0..zone.len())
        .flat_map(|i| sides.iter().map(move |s| s[i] as i32))
        .collect();
    let source = flacenc::source::MemSource::from_samples(
        &interleaved,
        sides.len(),
        16,
        zone.sample_rate.round() as usize,
    );
    let stream = flacenc::encode_with_fixed_block_size(&config, source, config.block_size)
        .map_err(|e| format!("{e:?}"))?;
    let mut sink = flacenc::bitsink::ByteSink::new();
    stream.write(&mut sink).map_err(|e| format!("{e:?}"))?;
    Ok(sink.as_slice().to_vec())
}

// ----------------------------------------------------------------------------------------- loudness

/// Even out neighbouring keys, keep rounds close and layers in order.
fn even_out(recipe: &Recipe, zones: &mut [Zone]) {
    for part in [Part::Note, Part::Release] {
        even_part(recipe, zones, part);
    }
}

fn even_part(recipe: &Recipe, zones: &mut [Zone], part: Part) {
    // Loudness of every key and layer: by velocity, then key.
    let mut table: BTreeMap<[u8; 2], BTreeMap<[u8; 2], Vec<usize>>> = BTreeMap::new();
    for (i, zone) in zones.iter().enumerate().filter(|(_, z)| z.part == part) {
        table
            .entry(zone.vels)
            .or_default()
            .entry(zone.keys)
            .or_default()
            .push(i);
    }
    let drums = recipe.category == Category::Drums;
    let mut layers: Vec<Vec<(f32, f32, Vec<usize>)>> = vec![];
    for keys in table.into_values() {
        let own: Vec<(f32, f32, Vec<usize>)> = keys
            .into_values()
            .map(|members| {
                let mean = |f: fn(&Zone) -> f32| {
                    members.iter().map(|i| f(&zones[*i])).sum::<f32>() / members.len() as f32
                };
                (mean(|z| z.root), mean(|z| z.loudness), members)
            })
            .collect();
        let smooth: Vec<f32> = match recipe.sound.lean {
            Some(lean) if part == Part::Note => straight(&own, lean / 12.0),
            _ => own
                .iter()
                .map(|(root, ..)| nearby(&own, *root, recipe.sound.even_reach))
                .collect(),
        };
        let amount = if drums {
            0.0
        } else {
            recipe.sound.even.clamp(0.0, 1.0)
        };
        layers.push(
            own.into_iter()
                .zip(smooth)
                .map(|((root, loud, members), smooth)| {
                    (root, loud + (smooth - loud) * amount, members)
                })
                .collect(),
        );
    }
    if part == Part::Note && !drums {
        set_range(&mut layers, recipe.sound.range_db);
    }
    // Where a softer layer has the same key, stay above it. Not for drums: tuned ones share a pitch with
    // others, and the voice sees to their order.
    let ordered = if drums { 0 } else { layers.len() };
    for i in 1..ordered {
        let (below, above) = layers.split_at_mut(i);
        for (root, loud, _) in &mut above[0] {
            let under = below[i - 1]
                .iter()
                .filter(|b| (b.0 - *root).abs() < 0.6)
                .map(|b| b.1);
            *loud = loud.max(under.fold(f32::MIN, f32::max) + LAYER_STEP_DB);
        }
    }
    for (_, wanted, members) in layers.into_iter().flatten() {
        let mean = members.iter().map(|i| zones[*i].loudness).sum::<f32>() / members.len() as f32;
        for i in members {
            let zone = &mut zones[i];
            // Rounds keep a third of what sets them apart: enough to be alive.
            let goal = wanted + (zone.loudness - mean) * if drums { 1.0 } else { 0.35 };
            zone.gain *= gain(goal - zone.loudness);
            zone.loudness = goal;
        }
    }
}

/// The same loudness for all keys, but for a slope per key.
fn straight(keys: &[(f32, f32, Vec<usize>)], slope: f32) -> Vec<f32> {
    let level = keys.iter().map(|k| k.1 - slope * k.0).sum::<f32>() / keys.len() as f32;
    keys.iter().map(|k| level + slope * k.0).collect()
}

/// Loudness around a key: neighbours count for less the further away they are.
fn nearby(keys: &[(f32, f32, Vec<usize>)], root: f32, reach: f32) -> f32 {
    let (mut sum, mut weight) = (0.0, 0.0);
    for (other, loud, _) in keys {
        let w = (-((other - root) / reach.max(0.1)).powi(2)).exp();
        sum += w * loud;
        weight += w;
    }
    sum / weight
}

/// Widen or narrow the distance between the softest and the hardest layer to `range` dB, or to what
/// is comfortable to play when the recipe does not say.
fn set_range(layers: &mut [Vec<(f32, f32, Vec<usize>)>], range: Option<f32>) {
    let mean = |l: &[(f32, f32, Vec<usize>)]| l.iter().map(|k| k.1).sum::<f32>() / l.len() as f32;
    let (Some(first), Some(last)) = (layers.first(), layers.last()) else {
        return;
    };
    let (bottom, top) = (mean(first), mean(last));
    let recorded = top - bottom;
    let range = range.unwrap_or(recorded.clamp(USUAL_RANGE_DB[0], USUAL_RANGE_DB[1]));
    let steps = (layers.len() - 1) as f32;
    if steps == 0.0 {
        return;
    }
    for (i, layer) in layers.iter_mut().enumerate() {
        // In proportion to how they were recorded, unless that was all at one level.
        let place = if recorded > 3.0 {
            (mean(layer) - bottom) / recorded
        } else {
            i as f32 / steps
        };
        let change = top - range * (1.0 - place) - mean(layer);
        layer.iter_mut().for_each(|k| k.1 += change);
    }
}

/// Decibels that make the instrument as loud as the modelled voice that stands in for it, so that
/// nothing jumps when the recordings arrive, and sounds can be mixed whatever they are made of.
fn match_loudness(set: &SampleSet) -> f32 {
    let keys: Vec<u8> = if set.info.category == Category::Drums {
        vec![36, 38, 42, 45, 49]
    } else {
        let (low, high) = (set.info.low_key as f32, set.info.high_key as f32);
        // Around the middle, where most is played.
        [0.25, 0.35, 0.45, 0.55, 0.65]
            .map(|p| (low + (high - low) * p) as u8)
            .into()
    };
    let id = format!("{}-in-the-making", set.info.id);
    let mut copy = set.clone();
    copy.info.id = id.clone();
    copy.habits.gain_db = 0.0;
    rh_dsp::samples::install(copy);
    let params = SampledParams {
        instrument: id.clone(),
        ..SampledParams::default()
    };
    let model = stand_in_for(&set.info, &SampledParams::default());
    let mean = |voice: &VoiceParams| {
        let loud = keys
            .iter()
            .map(|k| note_loudness(voice, *k, set.info.category));
        loud.sum::<f32>() / keys.len() as f32
    };
    let difference = mean(&model) - mean(&VoiceParams::Sampled(params));
    rh_dsp::samples::uninstall(&id);
    (difference * 10.0).round() / 10.0
}

fn note_loudness(voice: &VoiceParams, key: u8, category: Category) -> f32 {
    let mut sound = TrackSound::new(48_000.0, &patch(voice.clone(), category));
    sound.note_on(1, key, USUAL_VEL);
    let (l, r) = render(&mut sound, 1.0);
    rh_lab::loudness(&l, &r, 48_000.0)
}

/// A sound that is nothing but this voice.
pub fn patch(voice: VoiceParams, category: Category) -> Patch {
    Patch {
        id: "check".into(),
        name: "Check".into(),
        category,
        blurb: String::new(),
        layers: vec![Layer {
            voice,
            level: 1.0,
            transpose: 0,
            pan: 0.0,
        }],
        dirt: Default::default(),
        bypass: Default::default(),
        shape: Shape::default(),
        motion: MotionKind::None,
        macros: [0.5, 0.0, 0.0, 0.0, 0.0, 0.5],
        play: PlayStyle {
            velocity_curve: 1.0,
            ..PlayStyle::default()
        },
        gain_db: 0.0,
    }
}

pub fn render(sound: &mut TrackSound, secs: f32) -> (Vec<f32>, Vec<f32>) {
    let (mut l, mut r) = (vec![], vec![]);
    for _ in 0..(secs * 48_000.0) as usize / MAX_BLOCK {
        let [mut a, mut b, mut c, mut d] = [[0.0; MAX_BLOCK]; 4];
        sound.render(&mut a, &mut b, &mut c, &mut d);
        l.extend(a);
        r.extend(b);
    }
    (l, r)
}

/// For messages: a level relative to full scale.
pub fn level_of(zone: &Zone) -> f32 {
    db(zone
        .frames
        .iter()
        .map(|x| x.unsigned_abs())
        .max()
        .unwrap_or(0) as f32
        / 32_768.0
        * zone.gain)
}
