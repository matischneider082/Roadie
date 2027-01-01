//! Edits: actions that change the document and can be undone.
//!
//! [`apply`] is a plain function on a [`Project`]. It either makes the whole change or refuses. A refusal
//! may come when half of it is done, and then the caller puts the project back. Undo and the engine are
//! handled by the caller too, which compares before and after.

use crate::{
    chosen::{self, Clip, Losses},
    files::Size,
    grooves,
    history::MergeKey,
    notes, overdub,
    regions::{self, *},
    repair,
    sanitize::sanitize,
    sections, sounds, timing,
};
use rh_model::*;
use std::{collections::HashMap, ops::Range};

#[derive(Default)]
pub struct Done {
    /// For the undo button.
    pub label: &'static str,
    pub merge: Option<MergeKey>,
    /// Hand the guitar to this track.
    pub arm: Option<TrackId>,
    /// Copies the player will want to go on with.
    pub made: Option<Chosen>,
    /// Something the user should be told although it worked.
    pub notice: Option<String>,
    /// What came later in the song is somewhere else now.
    pub moves_time: bool,
}

/// Why nothing happened.
pub enum Refusal {
    /// A stale id or a pointless value.
    Ignored,
    /// Something the user should be told.
    Because(String),
}

pub type Outcome = Result<Done, Refusal>;

pub fn done(label: &'static str) -> Outcome {
    Ok(Done {
        label,
        ..Done::default()
    })
}

pub fn merging(label: &'static str, key: MergeKey) -> Outcome {
    Ok(Done {
        label,
        merge: Some(key),
        ..Done::default()
    })
}

/// Drags that cut into their surroundings. Each step of such a gesture starts again from the
/// project as it was before the drag, so that passing over a region does not eat it. The start of a
/// section eats nothing, but dragged back to where it was it should leave nothing to undo either.
pub fn drag_key(action: &Action) -> Option<MergeKey> {
    match *action {
        Action::MoveRegion { region, .. } => Some(chosen::move_key(&[], region)),
        Action::MoveRegions {
            ref regions, lead, ..
        } => Some(chosen::move_key(regions, lead)),
        Action::ResizeRegion { region, .. } => Some(MergeKey::Resize(region)),
        Action::TrimRegionStart { region, .. } => Some(MergeKey::Trim(region)),
        Action::MoveSection { section, .. } => Some(MergeKey::SectionStart(section)),
        _ => None,
    }
}

/// Does this put time into the song, or take some out?
pub fn moves_time(action: &Action, clip: Option<&Clip>) -> bool {
    match action {
        Action::Cut { what } | Action::Duplicate { what } | Action::Delete { what } => {
            matches!(what, Chosen::Section { .. })
        }
        Action::Paste { .. } => clip.is_some_and(|c| c.section.is_some()),
        _ => false,
    }
}

/// Return the quantize merge key when a non-copy `TidyTrack` targets one region's exact span.
pub fn tidy_region_key(project: &Project, action: &Action) -> Option<MergeKey> {
    let Action::TidyTrack {
        track,
        from,
        to,
        copy: false,
        ..
    } = *action
    else {
        return None;
    };
    let track = project.tracks.iter().find(|t| t.id == track)?;
    let mut hits = track.regions.iter().filter(|r| overlaps(r, from, to));
    let region = hits.next()?;
    (hits.next().is_none() && region.start == from && end(region) == to)
        .then_some(MergeKey::Quantize(region.id))
}

/// `armed` is the track the player is on; drummer patterns prefer it when it is a drum track.
/// `mine` are the player's own sounds, and `clip` is what was copied last.
pub fn apply(
    p: &mut Project,
    action: Action,
    armed: Option<TrackId>,
    mine: &[Patch],
    clip: Option<&Clip>,
) -> Outcome {
    match action {
        Action::RenameProject { name } => {
            p.name = repair::name(&name, "Untitled");
            merging("Rename song", MergeKey::ProjectName)
        }
        Action::SetTempo { bpm } => {
            p.tempo = repair::tempo(bpm, p.tempo);
            merging("Change tempo", MergeKey::Tempo)
        }
        Action::SetTimeSig { sig } => {
            p.time_sig = repair::time_sig(sig);
            merging("Change time signature", MergeKey::TimeSig)
        }
        Action::SetCycle { cycle } => {
            let was_on =
                std::mem::replace(&mut p.cycle, repair::cycle(cycle, p.time_sig.bar_ticks())).on;
            match (was_on, p.cycle.on) {
                (false, true) => done("Turn on cycle"),
                (true, false) => done("Turn off cycle"),
                _ => merging("Change cycle", MergeKey::Cycle),
            }
        }
        Action::SetMetronome { metronome } => {
            let old = p.metronome;
            p.metronome = repair::metronome(metronome, old);
            if p.metronome
                == (Metronome {
                    volume: p.metronome.volume,
                    ..old
                })
            {
                merging("Change click", MergeKey::ClickVolume)
            } else {
                done("Change click")
            }
        }
        Action::SetMaster { volume } => {
            p.master_volume = repair::within(volume, 0.0, 1.0, p.master_volume);
            merging("Change main volume", MergeKey::Master)
        }

        Action::AddTrack { preset } => add_track(p, known(mine, &preset)?),
        Action::DuplicateTrack { track } => duplicate_track(p, track),
        Action::DeleteTrack { track } => delete_track(p, track, armed),
        Action::RenameTrack { track, name } => {
            let track = track_mut(p, track)?;
            track.name = repair::name(&name, &track.patch.name);
            merging("Rename track", MergeKey::TrackName(track.id))
        }
        Action::MoveTrack { track, to_index } => {
            let from = track_index(p, track)?;
            let track = p.tracks.remove(from);
            p.tracks
                .insert((to_index as usize).min(p.tracks.len()), track);
            done("Move track")
        }
        Action::SetPreset { track, preset } => set_sound(
            track_mut(p, track)?,
            known(mine, &preset)?,
            MergeKey::Preset,
        ),
        Action::StepPreset { track, offset } => {
            let track = track_mut(p, track)?;
            let patch = sounds::step(mine, &track.patch, offset).ok_or(Refusal::Ignored)?;
            set_sound(track, patch.clone(), MergeKey::Preset)
        }
        Action::SetSound { track, patch } => {
            set_sound(track_mut(p, track)?, sanitize(patch), MergeKey::Sound)
        }
        Action::SetMacro {
            track,
            index,
            value,
        } => {
            let track = track_mut(p, track)?;
            let slot = track
                .patch
                .macros
                .get_mut(index as usize)
                .ok_or(Refusal::Ignored)?;
            *slot = repair::within(value, 0.0, 1.0, *slot);
            // The same key as for the whole sound: two knobs turned at once are one step.
            merging("Change sound", MergeKey::Sound(track.id))
        }
        Action::SetMix { track, mix } => set_mix(track_mut(p, track)?, mix),

        Action::AddRegion { track, start, len } => add_region(p, track, start, len),
        Action::MoveRegion {
            region,
            to_track,
            start,
        } => with_room(p, |p| chosen::move_to(p, &[], region, to_track, start)),
        Action::ResizeRegion { region, len } => {
            let (regions, i) = region_place(p, region)?;
            let limit = regions.get(i + 1).map_or(MAX_TICK, |r| r.start) - regions[i].start;
            regions[i].len = len.clamp(MIN_REGION.min(limit), limit);
            merging("Resize block", MergeKey::Resize(region))
        }
        Action::TrimRegionStart { region, start } => trim_start(p, region, start),
        Action::SplitRegion { region, at } => split_region(p, region, at),
        Action::DuplicateRegion { region } => {
            let what = Chosen::Regions { ids: vec![region] };
            with_room(p, |p| chosen::duplicate(p, &what))
        }
        Action::DeleteRegion { region } => {
            chosen::delete(p, &Chosen::Regions { ids: vec![region] }, false)
        }
        Action::MuteRegion { region, muted } => chosen::mute(p, &[region], muted),
        Action::QuantizeRegion { region, quantize } => {
            let region = region_mut(p, region)?;
            region.quantize = repair::quantize(quantize, region.quantize);
            merging("Tidy timing", MergeKey::Quantize(region.id))
        }
        Action::TransposeRegion { region, semitones } => transpose(p, region, semitones),
        Action::AddGroove {
            groove,
            start,
            bars,
        } => add_groove(p, &groove, start, bars, armed),

        Action::Cut { what } => with_room(p, |p| chosen::delete(p, &what, true)),
        Action::Paste { at } => {
            let clip = clip.ok_or(Refusal::Ignored)?;
            with_room(p, |p| chosen::paste(p, clip, at))
        }
        Action::Duplicate { what } => with_room(p, |p| chosen::duplicate(p, &what)),
        Action::Delete { what } => with_room(p, |p| chosen::delete(p, &what, false)),
        Action::MuteRegions { regions, muted } => chosen::mute(p, &regions, muted),
        Action::MoveRegions {
            regions,
            lead,
            to_track,
            start,
        } => with_room(p, |p| chosen::move_to(p, &regions, lead, to_track, start)),

        Action::AddSection { at, name } => sections::add(p, at, &name),
        Action::RenameSection { section, name } => sections::rename(p, section, &name),
        Action::MoveSection { section, start } => sections::move_start(p, section, start),
        Action::RemoveSection { section } => sections::remove(p, section),

        Action::AddNote { region, note } => add_note(p, region, note),
        Action::UpdateNotes { region, notes } => update_notes(p, region, notes),
        Action::DeleteNotes { region, notes } => {
            let region = region_mut(p, region)?;
            region.notes.retain(|n| !notes.contains(&n.id));
            done("Delete notes")
        }

        Action::TidyTrack {
            track,
            from,
            to,
            tidy,
            copy,
        } => tidy_track(p, track, from..to, repair::tidy(tidy), copy, armed),
        Action::FixTiming {
            track,
            region,
            strength,
        } => fix_timing(p, track, region, repair::within(strength, 0.0, 1.0, 1.0)),
        Action::EditNotes { track, edits } => {
            let i = track_index(p, track)?;
            // One wrong edit takes back all of them.
            let mut track = p.tracks[i].clone();
            notes::edit(&mut track, &edits)?;
            p.tracks[i] = track;
            done("Edit notes")
        }
        Action::AddPart {
            name,
            patch,
            notes,
            mute,
        } => add_part(p, &name, sanitize(*patch), notes, mute, armed),
        Action::SetTrack { track, name, mix } => set_track(track_mut(p, track)?, &name, mix),
        _ => Err(Refusal::Ignored),
    }
}

/// Doubling a song again and again must not make one that is refused when it is opened. Cutting can make a song
/// larger too, as it writes out loops, and moving puts more regions on a track. A drag begins every step from where it
/// started, so it can always go back there.
fn with_room(p: &mut Project, change: impl FnOnce(&mut Project) -> Outcome) -> Outcome {
    let before = Size::of(p);
    let done = change(p)?;
    if !Size::of(p).is_fine_after(before) {
        return Err(Refusal::Because(chosen::TOO_LARGE.into()));
    }
    Ok(done)
}

/// Said by whatever takes something away.
pub const UNDO: &str = "Undo brings it back.";
/// Said instead while something is recorded, when Undo takes off what was played last.
pub const UNDO_LATER: &str = "Undo can bring it back once the recording has stopped.";

/// A whole track with all its blocks is gone at one tap, and the instrument may be on another one: say both.
fn delete_track(p: &mut Project, track: TrackId, armed: Option<TrackId>) -> Outcome {
    let i = track_index(p, track)?;
    let gone = p.tracks.remove(i).name;
    // The session hands the instrument to the one that takes its place.
    let next = (p.tracks.get(i).or(p.tracks.last())).filter(|_| armed == Some(track));
    let now = next.map_or(String::new(), |t| format!(" You play {} now.", t.name));
    Ok(Done {
        label: "Delete track",
        notice: Some(format!("{gone} is deleted.{now} {UNDO}")),
        ..Done::default()
    })
}

// ---------------------------------------------------------------- finding things

pub fn track_index(p: &Project, id: TrackId) -> Result<usize, Refusal> {
    p.tracks
        .iter()
        .position(|t| t.id == id)
        .ok_or(Refusal::Ignored)
}

fn track_mut(p: &mut Project, id: TrackId) -> Result<&mut Track, Refusal> {
    p.tracks
        .iter_mut()
        .find(|t| t.id == id)
        .ok_or(Refusal::Ignored)
}

/// The regions a region sits among, and its index there.
fn region_place(p: &mut Project, id: RegionId) -> Result<(&mut Vec<Region>, usize), Refusal> {
    p.tracks
        .iter_mut()
        .find_map(|t| {
            let i = t.regions.iter().position(|r| r.id == id)?;
            Some((&mut t.regions, i))
        })
        .ok_or(Refusal::Ignored)
}

fn region_mut(p: &mut Project, id: RegionId) -> Result<&mut Region, Refusal> {
    region_place(p, id).map(|(regions, i)| &mut regions[i])
}

fn known(mine: &[Patch], preset: &str) -> Result<Patch, Refusal> {
    sounds::find(mine, preset)
        .cloned()
        .ok_or_else(|| Refusal::Because("That sound is not here any more.".into()))
}

// ---------------------------------------------------------------- tracks

fn room_for_a_track(p: &Project) -> Result<(), Refusal> {
    if p.tracks.len() < MAX_TRACKS {
        return Ok(());
    }
    let text = format!("A song can hold {MAX_TRACKS} tracks. Delete one to make room.");
    Err(Refusal::Because(text))
}

/// `base`, or `base 2`, `base 3` ... if tracks with that name exist.
fn free_name(p: &Project, base: &str) -> String {
    repair::free_name(base, |name| p.tracks.iter().any(|t| t.name == name))
}

/// Append a track with this sound. The caller has checked for room.
pub fn push_track(p: &mut Project, patch: Patch) -> TrackId {
    let id = Ids(&mut p.next_id).next();
    let name = free_name(p, &patch.name);
    p.tracks.push(Track {
        id,
        name,
        patch,
        mix: Mix::default(),
        regions: vec![],
    });
    id
}

fn add_track(p: &mut Project, patch: Patch) -> Outcome {
    room_for_a_track(p)?;
    let id = push_track(p, patch);
    Ok(Done {
        label: "Add track",
        arm: Some(id),
        ..Done::default()
    })
}

/// Append a track with a name of its own. `Err` says why there is no room.
pub fn add_named_track(p: &mut Project, patch: Patch, name: &str) -> Result<TrackId, String> {
    if let Err(Refusal::Because(why)) = room_for_a_track(p) {
        return Err(why);
    }
    let name = free_name(p, name);
    let id = push_track(p, patch);
    if let Some(track) = p.tracks.last_mut() {
        track.name = name;
    }
    Ok(id)
}

/// Put a copy of a track, changed or not, behind the one it was made from.
fn insert_copy(p: &mut Project, i: usize, mut copy: Track) -> TrackId {
    copy.name = free_name(p, &copy.name);
    let mut ids = Ids(&mut p.next_id);
    copy.id = ids.next();
    copy.regions.iter_mut().for_each(|r| ids.renew(r));
    let id = copy.id;
    p.tracks.insert(i + 1, copy);
    id
}

fn duplicate_track(p: &mut Project, id: TrackId) -> Outcome {
    let i = track_index(p, id)?;
    room_for_a_track(p)?;
    let arm = Some(insert_copy(p, i, p.tracks[i].clone()));
    Ok(Done {
        label: "Duplicate track",
        arm,
        ..Done::default()
    })
}

fn set_sound(track: &mut Track, patch: Patch, key: fn(TrackId) -> MergeKey) -> Outcome {
    // A track the user has not named is called after its sound.
    if track.name == track.patch.name {
        track.name.clone_from(&patch.name);
    }
    track.patch = patch;
    merging("Change sound", key(track.id))
}

fn set_track(track: &mut Track, name: &str, mix: Mix) -> Outcome {
    let name = repair::name(name, &track.name);
    let renamed = name != track.name;
    track.name = name;
    match (set_mix(track, mix), renamed) {
        (Ok(_), true) => done("Change track"),
        (Ok(what), false) => done(what.label),
        (Err(_), true) => done("Rename track"),
        (Err(why), false) => Err(why),
    }
}

fn set_mix(track: &mut Track, mix: Mix) -> Outcome {
    let old = track.mix;
    let new = repair::mix(mix, old);
    track.mix = new;
    match (new.mute != old.mute, new.solo != old.solo) {
        (true, _) => done(if new.mute {
            "Mute track"
        } else {
            "Unmute track"
        }),
        (_, true) => done(if new.solo {
            "Solo track"
        } else {
            "Unsolo track"
        }),
        _ if new.pan != old.pan => merging("Change pan", MergeKey::Pan(track.id)),
        _ if new.volume != old.volume => merging("Change volume", MergeKey::Volume(track.id)),
        // The same position again, in the middle of a drag.
        _ => Err(Refusal::Ignored),
    }
}

// ---------------------------------------------------------------- regions

fn add_region(p: &mut Project, track: TrackId, start: Tick, len: Tick) -> Outcome {
    let start = start.clamp(0, MAX_TICK - MIN_REGION);
    let i = track_index(p, track)?;
    let regions = &p.tracks[i].regions;
    if regions
        .iter()
        .any(|r| overlaps(r, start, start + MIN_REGION))
    {
        return Err(Refusal::Because("There is already a block here.".into()));
    }
    let len = len.clamp(MIN_REGION, next_start(regions, start) - start);
    let id = Ids(&mut p.next_id).next();
    let track = &mut p.tracks[i];
    insert(&mut track.regions, blank(id, &track.name, start, len));
    done("Add block")
}

fn trim_start(p: &mut Project, id: RegionId, start: Tick) -> Outcome {
    let mut next_id = p.next_id;
    let (regions, i) = region_place(p, id)?;
    let floor = i.checked_sub(1).map_or(0, |left| end(&regions[left]));
    let region = &mut regions[i];
    let latest = (end(region) - MIN_REGION).max(region.start);
    move_start(region, start.clamp(floor, latest), &mut Ids(&mut next_id));
    p.next_id = next_id;
    merging("Trim block", MergeKey::Trim(id))
}

fn split_region(p: &mut Project, id: RegionId, at: Tick) -> Outcome {
    let mut next_id = p.next_id;
    let (regions, i) = region_place(p, id)?;
    let region = &mut regions[i];
    if at < region.start + MIN_REGION || at > end(region) - MIN_REGION {
        return Err(Refusal::Because(
            "Put the playhead inside the block to split it.".into(),
        ));
    }
    let right = split(region, at - region.start, &mut Ids(&mut next_id));
    regions.insert(i + 1, right);
    p.next_id = next_id;
    done("Split block")
}

fn transpose(p: &mut Project, id: RegionId, semitones: i8) -> Outcome {
    let on_drums = p
        .tracks
        .iter()
        .any(|t| t.patch.category == Category::Drums && t.regions.iter().any(|r| r.id == id));
    if on_drums {
        return Err(Refusal::Because(
            "Drums stay where they are: each key is a drum.".into(),
        ));
    }
    region_mut(p, id)?.transpose = semitones.clamp(-48, 48);
    merging("Transpose block", MergeKey::Transpose(id))
}

fn add_groove(
    p: &mut Project,
    groove: &str,
    start: Tick,
    bars: u16,
    armed: Option<TrackId>,
) -> Outcome {
    let groove = grooves::find(groove)
        .ok_or_else(|| Refusal::Because("That pattern is not part of this version.".into()))?;
    let is_drums = |t: &&Track| t.patch.category == Category::Drums;
    let playing_drums = p
        .tracks
        .iter()
        .find(|t| Some(t.id) == armed)
        .filter(is_drums);
    let track = match playing_drums.or_else(|| p.tracks.iter().find(is_drums)) {
        Some(t) => t.id,
        None => {
            room_for_a_track(p)?;
            push_track(p, groove.patch())
        }
    };
    let bar = p.time_sig.bar_ticks();
    let start = bar_floor(start.clamp(0, MAX_TICK - bar), bar);
    let bars = (bars.max(1) as Tick).min((MAX_TICK - start) / bar);
    let mut region = blank(0, &groove.name, start, bars * bar);
    region.notes = groove.notes(p.time_sig, bars);
    Ids(&mut p.next_id).renew(&mut region);
    let i = track_index(p, track)?;
    let mut losses = Losses::default();
    chosen::place(p, i, vec![region], &mut losses);
    Ok(Done {
        label: "Add drummer",
        notice: losses.notice(),
        ..Done::default()
    })
}

// ---------------------------------------------------------------- whole parts

/// `track` steps back for a new one, which gets the guitar if it was there.
fn step_back(p: &mut Project, i: usize, armed: Option<TrackId>, new: TrackId) -> Option<TrackId> {
    p.tracks[i].mix.mute = true;
    (armed == Some(p.tracks[i].id)).then_some(new)
}

fn tidy_track(
    p: &mut Project,
    track: TrackId,
    place: Range<Tick>,
    tidy: Tidy,
    copy: bool,
    armed: Option<TrackId>,
) -> Outcome {
    let i = track_index(p, track)?;
    if copy {
        room_for_a_track(p)?;
    }
    let mut tidied = p.tracks[i].clone();
    let place = place.start.clamp(0, MAX_TICK)..place.end.clamp(0, MAX_TICK);
    notes::tidy(&mut tidied, p.tempo, place, &tidy)?;
    let mut arm = None;
    if copy {
        tidied.mix.mute = false;
        let new = insert_copy(p, i, tidied);
        arm = step_back(p, i, armed, new);
    } else {
        p.tracks[i] = tidied;
    }
    Ok(Done {
        label: "Tidy timing",
        arm,
        ..Done::default()
    })
}

fn fix_timing(p: &mut Project, track: TrackId, region: Option<RegionId>, strength: f32) -> Outcome {
    let i = track_index(p, track)?;
    let found = timing::find_timing(&p.tracks[i], region, p.tempo, strength);
    let Some(found) = found else {
        return Err(Refusal::Because(
            match strength > 0.0 {
                true => {
                    "There is no steady rhythm to find here. You can choose one in Tidy timing."
                }
                false => "This already plays the way you played it.",
            }
            .into(),
        ));
    };
    for region in &mut p.tracks[i].regions {
        let change = found.changes.iter().find(|(id, _)| *id == region.id);
        if let Some((_, quantize)) = change {
            region.quantize = *quantize;
        }
    }
    match region {
        // One block is tidied like by hand, so this is a part of trying values out until one is kept.
        Some(id) => merging("Tidy timing", MergeKey::Quantize(id)),
        None => done("Fix timing"),
    }
}

/// Far more than anybody writes at once, and few enough to play.
const MAX_PART: usize = 10_000;

fn add_part(
    p: &mut Project,
    name: &str,
    patch: Patch,
    new: Vec<NewNote>,
    mute: Option<TrackId>,
    armed: Option<TrackId>,
) -> Outcome {
    room_for_a_track(p)?;
    let old = mute.map(|id| track_index(p, id)).transpose()?;
    let bar = p.time_sig.bar_ticks();
    let notes = new.into_iter().take(MAX_PART).map(|n| {
        let mut note = Note {
            id: 0,
            start: n.start.clamp(0, MAX_TICK - bar),
            len: n.len.max(notes::SHORTEST),
            key: n.key,
            vel: n.vel,
            string: n.string,
            bends: vec![],
            expr: vec![],
        };
        repair::note(&mut note, MAX_TICK);
        note
    });
    let mut notes: Vec<Note> = notes.collect();
    regions::sort_notes(&mut notes);
    // One finger to a key: written twice it is one note, and struck again it ends the one before.
    notes.dedup_by(|again, note| {
        let same = (again.start, again.key, again.string) == (note.start, note.key, note.string);
        if same {
            (note.len, note.vel) = (note.len.max(again.len), note.vel.max(again.vel));
        }
        same
    });
    notes::part_same_keys(&mut notes, |_, _| true);
    let (Some(first), Some(to)) = (notes.first(), overdub::end_bar(&notes, bar)) else {
        return Err(Refusal::Ignored);
    };
    let from = bar_floor(first.start, bar);
    let name = repair::name(name, &patch.name);
    let id = add_named_track(p, patch, &name).map_err(Refusal::Because)?;
    let Some(mut track) = p.tracks.pop() else {
        return Err(Refusal::Ignored);
    };
    let mut region = blank(0, &track.name, from, to - from);
    notes.iter_mut().for_each(|n| n.start -= from);
    region.notes = notes;
    Ids(&mut p.next_id).renew(&mut region);
    track.regions.push(region);
    let mut arm = None;
    if let Some(i) = old {
        track.mix = Mix {
            mute: false,
            ..p.tracks[i].mix
        };
        arm = step_back(p, i, armed, id);
        p.tracks.insert(i + 1, track);
    } else {
        p.tracks.push(track);
    }
    Ok(Done {
        label: "Add part",
        arm,
        ..Done::default()
    })
}

// ---------------------------------------------------------------- notes

fn add_note(p: &mut Project, region: RegionId, new: NewNote) -> Outcome {
    let id = p.next_id;
    let region = region_mut(p, region)?;
    if new.start < 0 || new.start >= region.len {
        return Err(Refusal::Ignored);
    }
    let mut note = Note {
        id,
        // Tapping on a later repeat of a loop means the note it repeats.
        start: new.start % region.content_len,
        len: new.len.max(MIN_REGION / 2),
        key: new.key,
        vel: new.vel,
        string: new.string,
        bends: vec![],
        expr: vec![],
    };
    repair::note(&mut note, region.content_len);
    region.notes.push(note);
    regions::sort_notes(&mut region.notes);
    p.next_id += 1;
    done("Add note")
}

fn update_notes(p: &mut Project, region: RegionId, notes: Vec<Note>) -> Outcome {
    let region = region_mut(p, region)?;
    // By id, as a drag may change thousands of notes many times a second.
    let places: HashMap<_, _> = region
        .notes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id, i))
        .collect();
    let mut touched = vec![];
    for mut new in notes {
        if let Some(i) = places.get(&new.id) {
            repair::note(&mut new, region.content_len);
            touched.push(new.id);
            region.notes[*i] = new;
        }
    }
    regions::sort_notes(&mut region.notes);
    touched.sort_unstable();
    merging("Edit notes", MergeKey::Notes(region.id, touched))
}
