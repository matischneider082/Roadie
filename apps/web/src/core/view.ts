/**
 * Puts a full `SessionView` back together from what the core says has changed.
 *
 * Everything unchanged keeps its identity: the same track, region or note object as before. So
 * `===` tells a component whether its part of the song needs redrawing.
 * The format is documented in `crates/rh-wasm/src/delta.rs`.
 */
import type { Note, Project, RecordingPreview, Region, SessionView, Track } from './model';

type Same = { same: number };
type TrackDelta = Omit<Track, 'regions'> & { regions: (Region | Same)[] };
type ProjectDelta = Omit<Project, 'tracks'> & { tracks: (TrackDelta | Same)[] };
type RecordingDelta = Omit<RecordingPreview, 'notes'> & { keep: number; notes: Note[] };

export type ViewDelta = Omit<SessionView, 'project' | 'recording' | 'input' | 'mappings' | 'mySounds'> &
  Partial<Pick<SessionView, 'input' | 'mappings' | 'mySounds'>> & {
    project?: ProjectDelta;
    recording: RecordingDelta | null;
  };

/** `before` is null only for the first delta, which holds everything. */
export function applyDelta(before: SessionView | null, delta: ViewDelta): SessionView {
  return {
    ...(before as SessionView),
    ...delta,
    project: delta.project ? mergeProject(before?.project, delta.project) : before!.project,
    recording: delta.recording && mergeRecording(before?.recording, delta.recording),
  };
}

const isSame = (item: object): item is Same => 'same' in item;

function mergeProject(before: Project | undefined, delta: ProjectDelta): Project {
  const tracks = delta.tracks.map((item) => {
    if (isSame(item)) return before!.tracks[item.same]!;
    const old = before?.tracks.find((track) => track.id === item.id);
    const regions = item.regions.map((r) => (isSame(r) ? old!.regions[r.same]! : r));
    return { ...item, regions };
  });
  return { ...delta, tracks };
}

function mergeRecording(before: RecordingPreview | null | undefined, delta: RecordingDelta): RecordingPreview {
  const { keep, notes, ...rest } = delta;
  return { ...rest, notes: keep > 0 ? before!.notes.slice(0, keep).concat(notes) : notes };
}
