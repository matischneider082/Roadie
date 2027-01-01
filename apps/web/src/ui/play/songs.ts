/** "Which song?": the songs that can be played along with, and the one that is pinned above the sound. */
import type { Catalog, GrooveInfo, Patch, Track } from '../../core/model';
import type { Studio } from '../../core/studio';
import { askPage, wishDraft } from '../ai/state';
import { STARTERS } from '../ai/words';
import { askFocus } from '../frame/state';
import { askPanel, createStore } from '../store';
import { chooseSound } from './chooseSound';
import { roleName } from './shelves';
import { plain } from './findSongs';

export interface SongPart {
  /** Session resolves this id to the complete tuned patch on selection. */
  patch: Pick<Patch, 'id'>;
  /** "Bass"; with a number where a song has two of a kind. */
  name: string;
  /** What to do with it, in a few words. */
  hint: string;
}

export interface Song {
  title: string;
  artist: string;
  /** Id of the station that plays it, or null. */
  station: string | null;
  /** Best first, at least one. */
  parts: readonly SongPart[];
  groove: GrooveInfo | null;
}

/** The songs of the catalogue, without parts whose sound does not exist, and without songs that have none left. */
export function playableSongs({ songs, patches, stations, grooves }: Pick<Catalog, 'songs' | 'patches' | 'stations' | 'grooves'>): Song[] {
  // Only check membership here. The session loads the selected part’s tuned patch.
  const sounds = new Set(patches.map(({ id }) => id));
  // Look up each station’s backing groove when a song has no override.
  const drummers = new Map(stations.map(({ id, groove }) => [id, groove]));
  return songs
    .map(({ title, artist, station = null, groove, parts }) => {
      const drummer = groove ?? (station === null ? null : drummers.get(station));
      const there = parts.filter(({ preset }) => sounds.has(preset));
      return {
        title,
        artist,
        station,
        parts: there.map(({ preset, tone, role, hint }, i) => {
          const alike = there.filter((part) => part.role === role);
          const which = there.slice(0, i + 1).filter((part) => part.role === role).length;
          return { patch: { id: tone ?? preset }, name: alike.length > 1 ? `${roleName(role)} ${which}` : roleName(role), hint };
        }),
        groove: grooves.find(({ id }) => id === drummer) ?? null,
      };
    })
    .filter(({ parts }) => parts.length > 0);
}

export interface Pinned {
  song: Song;
  /** The part that was chosen last. */
  part: number;
}

/** The song being played along with. Belongs to the screen, not to the song file. Change it with `playPart` and `letGo`. */
export const pinnedSong = createStore<Pinned | null>(null);

/** The search is open and takes the place of everything above the neck. */
export const isSearching = createStore(false);

export type Sought = 'songs' | 'sounds';
/** It finds both. This is what it shows as long as nothing speaks for the other. */
export const sought = createStore<Sought>('songs');

export function openSearch(what: Sought): void {
  sought.set(what);
  isSearching.set(true);
}

/** The part that is on the track, or null when another sound has been put there since. */
export function currentPart(pinned: Pinned | null, sound: Pick<Patch, 'id'>): number | null {
  if (!pinned) return null;
  const { song, part } = pinned;
  if (song.parts[part]?.patch.id === sound.id) return part;
  const at = song.parts.findIndex(({ patch }) => patch.id === sound.id);
  return at < 0 ? null : at;
}

/** A track that plays drums. The sound of a part would put its pattern on a piano, so it keeps to drums. */
export const isDrummer = ({ category }: Pick<Patch, 'category'>): boolean => category === 'drums';

/** Whether the arrows beside the name go through the parts of the song rather than through all sounds. */
export const hasSteps = (pinned: Pinned | null, sound: Pick<Patch, 'category'>): pinned is Pinned =>
  pinned !== null && pinned.song.parts.length > 1 && !isDrummer(sound);

/** Where the arrows lead: round and round the parts, and back to the last one from any other sound. */
export function partAfter(pinned: Pinned, sound: Pick<Patch, 'id'>, step: 1 | -1): number {
  const at = currentPart(pinned, sound);
  if (at === null) return pinned.part;
  const { length } = pinned.song.parts;
  return (at + step + length) % length;
}

type Stage = Pick<Studio, 'view' | 'dispatch'>;

/** Give the current track the sound of a part and keep the song in sight. Only a drummer keeps their drums. */
export function playPart(studio: Stage, song: Song, part: number): void {
  const track: Track | undefined = studio.view.project.tracks.find(({ id }) => id === studio.view.armed);
  const chosen = song.parts[part];
  if (!track || !chosen) return;
  const isNew = pinnedSong.get()?.song !== song;
  pinnedSong.set({ song, part });
  if (isNew) studio.dispatch({ type: 'setSoundRow', presets: rowOf(song) });
  if (!isDrummer(track.patch)) chooseSound(studio, track, chosen.patch.id);
}

// Audio may still be starting on the first tap. A later choice or Stop cancels that request.
let previewRequest = 0;

export function stopPreview(studio: Studio): void {
  ++previewRequest;
  if (studio.jam) return;
  studio.stopDemo();
  studio.dispatch({ type: 'previewGroove', groove: null });
}

export async function previewSong(studio: Studio, song: Song): Promise<void> {
  if (studio.jam || studio.status.state !== 'stopped' || studio.view.tuner) return;
  const request = ++previewRequest;
  if (studio.audio.state !== 'running') await studio.start();
  if (request !== previewRequest || studio.audio.state !== 'running' || studio.status.state !== 'stopped' || studio.view.tuner) return;
  const track = studio.view.project.tracks.find(({ id }) => id === studio.view.armed);
  if (!track || isDrummer(track.patch)) return stopPreview(studio);
  studio.dispatch({ type: 'previewGroove', groove: song.groove?.id ?? null });
  studio.playDemo();
}

export function letGo(studio: Stage): void {
  pinnedSong.set(null);
  studio.dispatch({ type: 'setSoundRow', presets: [] });
}

/**
 * What "Next sound" on a pedal goes round, for both hands on the guitar. The same as the arrows on the screen,
 * which pass a song with a single part by.
 */
const rowOf = ({ parts }: Song): string[] => (parts.length > 1 ? parts.map(({ patch }) => patch.id) : []);

/** What was asked for because it was not in the list, to name the sound after it. */
export const askedSongs = createStore<readonly string[]>([]);

export const wishFor = (song: string): string => `The sound of ${song}`;

/** Not in the list: over to the language model, with the words already there. */
export function askForSong(typed: string): void {
  const song = typed.trim().replace(/\s+/g, ' ');
  askedSongs.set([...askedSongs.get(), song]);
  wishDraft.set(wishFor(song));
  // The panel shows its first page instead while there is nobody to ask.
  askPage.set('ask');
  askPanel.set(true);
  askFocus.set(true);
  isSearching.set(false);
}

/**
 * The song the last of these wishes was about, if it names one that was asked for here. "Darker" and the
 * other quick wishes are about the same thing as the wish before them.
 */
export function songOf(wishes: readonly string[], asked: readonly string[]): string | null {
  const wish = wishes.findLast((one) => !STARTERS.includes(one));
  if (wish === undefined) return null;
  const words = plain(wish);
  return asked.findLast((song) => words.includes(plain(song))) ?? null;
}

/** As a name: what was typed, with a capital at the start of a word unless capitals were typed. */
export const asName = (song: string): string =>
  /\p{Lu}/u.test(song) ? song : song.replace(/(^|\s)\p{Ll}/gu, (letter) => letter.toUpperCase());

/** Two sounds never have the same name. */
export function freeName(name: string, taken: readonly string[]): string {
  const used = new Set(taken.map((one) => one.toLowerCase()));
  let free = name;
  for (let n = 2; used.has(free.toLowerCase()); n++) free = `${name} ${n}`;
  return free;
}
