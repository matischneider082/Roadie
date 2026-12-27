/**
 * What a song is written from. Matches crates/rh-session/src/brief.rs and compose.rs, where all of the music is: the
 * page only fills in a brief and opens what comes back.
 */
export type Part = 'drums' | 'bass' | 'chords' | 'pad' | 'lead';
export type Length = 'loop' | 'short' | 'full';

export interface Brief {
  name: string;
  /** Id of a `StyleInfo`. */
  style: string;
  /** Semitones above C. */
  root: number;
  minor: boolean;
  /** 0 takes what is usual for the style. */
  tempo: number;
  length: Length;
  parts: Part[];
  /** Ids of sounds that were chosen. The style chooses the others. */
  sounds: Partial<Record<Part, string>>;
  /** Another number makes another song from the same wishes. */
  seed: number;
}

export interface Understood {
  brief: Brief;
  /** What was found in the words. Empty when all of the brief is a guess. */
  heard: string[];
  /** What was asked for and does not exist, in whole sentences. */
  missing: string[];
}

export interface StyleInfo {
  id: string;
  name: string;
  /** Slowest and fastest that is usual. */
  tempo: [number, number];
  minor: boolean;
  parts: Part[];
}
