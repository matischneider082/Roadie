/** What can stand in each place of the pedalboard, in plain words. */
import type { Patch } from '../../core/model';

export interface Kind<T> {
  value: T;
  name: string;
  /** One line that says what it does to the sound. */
  about: string;
}

export const DIRTS: readonly Kind<Patch['dirt']['kind']>[] = [
  { value: 'none', name: 'No dirt', about: 'The sound goes into the amp as it is.' },
  { value: 'overdrive', name: 'Overdrive', about: 'Warm. Cleans up when you pick softly.' },
  { value: 'distortion', name: 'Distortion', about: 'Tight and even, for riffs and long lead notes.' },
  { value: 'fuzz', name: 'Fuzz', about: 'Thick, woolly and wild.' },
];

export const AMPS: readonly Kind<Patch['shape']['amp']>[] = [
  { value: 'none', name: 'No amp', about: 'Straight into the desk.' },
  { value: 'suitcase', name: 'Suitcase', about: 'Round and warm, made for electric pianos.' },
  { value: 'tweed', name: 'Tweed', about: 'Small and warm. Breaks up early.' },
  { value: 'clean', name: 'Clean', about: 'Big and glassy. Stays clean for long.' },
  { value: 'chime', name: 'Chime', about: 'Bright, and jangles when pushed.' },
  { value: 'stack', name: 'Stack', about: 'Loud with thick mids, for classic rock.' },
  { value: 'modern', name: 'Modern', about: 'Lots of gain and tight lows, for heavy riffs.' },
  { value: 'bass', name: 'Bass', about: 'Deep, with no top.' },
  { value: 'tape', name: 'Tape', about: 'A worn tape machine. Soft, with a gentle wobble.' },
  { value: 'radio', name: 'Radio', about: 'A pocket radio. Thin and boxy.' },
];

export const MOTIONS: readonly Kind<Patch['motion']>[] = [
  { value: 'none', name: 'No motion', about: 'The sound stands still.' },
  { value: 'tremolo', name: 'Tremolo', about: 'The volume pulses.' },
  { value: 'autoPan', name: 'Auto-pan', about: 'Swings from side to side.' },
  { value: 'chorus', name: 'Chorus', about: 'Wide and shimmering, like several at once.' },
  { value: 'rotary', name: 'Rotary', about: 'Speakers that turn: slow below half, fast above.' },
  { value: 'phaser', name: 'Phaser', about: 'A slow, watery swirl.' },
  { value: 'flanger', name: 'Flanger', about: 'Sweeps like a jet passing over.' },
  { value: 'wah', name: 'Wah', about: 'Opens like a vowel with every pluck. Funky.' },
];

export const kindOf = <T>(kinds: readonly Kind<T>[], value: T): Kind<T> => kinds.find((kind) => kind.value === value) ?? kinds[0]!;
