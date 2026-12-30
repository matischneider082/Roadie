/**
 * One audio file for each track, from both sides: `makeTracks` runs in the worker, `gatherTracks` on the page.
 *
 *     SessionCore --one WAV at a time--> worker --> page, which keeps it as a blob --> one ZIP
 *
 * Where the browser has no room for another blob it says nothing, and the download would break off. So each is
 * read back.
 *
 * Which tracks there are, their names and how loud they may be is all decided by the core
 * (`crates/rh-session/src/track_files.rs`). It may find late that one is too loud. Then what was made is thrown
 * away and everything is made again.
 */
import type { SessionCore } from './session';
import type { Bytes } from './wasm';
import { crc32, LARGEST_ZIP, zip, zipSize, type ZipFile } from './zip';

/** `TrackNow` in the core. */
export interface TrackNow {
  /** From 1. */
  number: number;
  of: number;
  /** "Track 2 of 5: Molasses Bass" */
  words: string;
  /** Why it counts from the beginning again. */
  note: string | null;
  file: string;
}

export type TrackNews =
  | { now: TrackNow }
  | { file: { name: string; crc: number; wav: Bytes } }
  | { startAgain: true }
  | { finished: { folder: string; summary: string } }
  /** Words to show the player. */
  | { refused: string };

const TOO_LARGE =
  'These tracks would come to more than 4 GB, which is too much for one download. Mute some of them, or use the desktop app.';

/** Each step can take many seconds. */
export function* makeTracks(session: SessionCore, sampleRate: number): Generator<TrackNews, void> {
  const begun = session.trackFiles(sampleRate);
  if ('refused' in begun) return yield begun;
  if (zipSize(begun.names, begun.fileBytes) > LARGEST_ZIP) return yield { refused: TOO_LARGE };
  for (let now = session.trackNow(); now; now = session.trackNow()) {
    yield { now };
    const wav = session.makeTrack();
    yield wav.length > 0 ? { file: { name: now.file, crc: crc32(wav), wav } } : { startAgain: true };
  }
  yield { finished: { folder: begun.folder, summary: session.trackSummary() } };
}

const NO_ROOM =
  'This browser has no room for that much audio, so nothing was saved. If this is a private window, use a normal one. Otherwise mute some tracks, or use the desktop app.';

export interface TracksZip {
  name: string;
  zip: Blob;
  /** How many tracks there are, which were left out, and whether they had to be turned down. */
  summary: string;
}

/** Takes the news in order. The archive comes of the last one. */
export function gatherTracks(told: (now: TrackNow) => void): (news: TrackNews) => TracksZip | null | Promise<TracksZip | null> {
  let files: ZipFile[] = [];
  return (news) => {
    if ('refused' in news) throw new Refused(news.refused);
    if ('now' in news) told(news.now);
    else if ('startAgain' in news) files = [];
    else if ('file' in news) {
      const { name, crc, wav } = news.file;
      const data = new Blob([wav]);
      files.push({ name, crc, data });
      return readBack(data).then(() => null);
    } else {
      const made = { name: `${news.finished.folder}.zip`, zip: zip(files), summary: news.finished.summary };
      return readBack(made.zip).then(() => made);
    }
    return null;
  };
}

/** Rejects if the browser did not keep it. Then not one byte can be read, so a few are enough to know. */
async function readBack(data: Blob): Promise<void> {
  try {
    await data.slice(-4).arrayBuffer();
  } catch (error) {
    console.error('A blob was not kept', error);
    throw new Refused(NO_ROOM);
  }
}

/** The song or the browser is the reason, and the message says so to the player. */
export class Refused extends Error {}
