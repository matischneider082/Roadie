/** Putting another sound on a track, and what becomes of the one that was there. Draws nothing. */
import type { Patch, Track } from '../../core/model';
import type { Studio } from '../../core/studio';
import { createStore } from '../store';
import { isChanged, usualSound } from './shelves';

type Stage = Pick<Studio, 'view' | 'dispatch'> & Partial<Pick<Studio, 'catalog' | 'ai'>>;

interface Lost {
  track: number;
  sound: Patch;
  /** Id of the one that is there instead. What has the number of the track in another song has another sound. */
  by: string;
}

/** The changed sound that another one took the place of, while putting it back is on offer. */
export const lostChanges = createStore<Lost | null>(null);

export const isLostOn = ({ id, patch }: Pick<Track, 'id' | 'patch'>, lost: Lost | null): lost is Lost => lost?.track === id && lost.by === patch.id;

/** The tones of songs are made when they are chosen. Nothing else has seen them unchanged. */
const tones = new Map<string, Patch>();

/** The sound as its maker left it: the factory, the player, or a language model. Null if no one knows it. */
export function usualOf({ view, catalog, ai }: Stage, sound: Pick<Patch, 'id'>): Patch | null {
  const ideas = ai?.state.designer?.turns.flatMap((turn) => turn.reply.sounds) ?? [];
  return usualSound(sound, [catalog?.patches ?? [], view.mySounds, ideas, [...tones.values()]]);
}

export function chooseSound(studio: Stage, track: Track, preset: string): void {
  const { id, patch } = track;
  const usual = usualOf(studio, patch);
  const before = lostChanges.get();
  // It stays on offer while somebody looks further along the list.
  const lost = usual && isChanged(patch, usual) ? patch : isLostOn(track, before) ? before.sound : null;
  lostChanges.set(lost && { track: id, sound: lost, by: preset });
  studio.dispatch({ type: 'endGesture' });
  studio.dispatch({ type: 'setPreset', track: id, preset });
  const chosen = studio.view.project.tracks.find((one) => one.id === id)?.patch;
  if (chosen?.id === preset && !usualOf(studio, chosen)) tones.set(preset, chosen);
}

/** Puts a sound into My sounds, or saves what was changed about it there. Returns its id if it is new and wants a name. */
export function keepSound(studio: Stage, sound: Patch): string | null {
  const before = new Set(studio.view.mySounds.map(({ id }) => id));
  studio.dispatch({ type: 'saveSound', patch: sound });
  return studio.view.mySounds.find(({ id }) => !before.has(id))?.id ?? null;
}
