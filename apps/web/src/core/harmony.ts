/** Matches rh_guitar::harmony. All spelling, fingering and harmony choices come from the shared core. */
export interface Study {
  kind: 'chord' | 'scale' | 'mode';
  root: number;
  index: number;
  inversion: number;
  shape: number;
}

export interface Lesson {
  roots: string[];
  options: string[];
  title: string;
  tip: string;
  tones: { pitch: number; name: string; degree: string }[];
  /** `why` has room on the chord itself, and `about` says the same in a sentence. */
  links: { label: string; why: string; about: string; target: Study }[];
  inversions: string[];
  shapes: { bass: number; frets: (number | null)[]; fingers: number[] }[];
  open: number[];
  preview: number[];
  /** The same as one hand plays it on the keys. */
  hand: number[];
  frets: number[];
}
