/**
 * How the band looks: yours as you chose it, remembered on this device, and everybody else by their track. To add a
 * colour, add `--band-<name>` or `--dye-<name>` to tokens.css and its name here.
 */
import { createSavedStore } from '../store';
import { INSTRUMENTS, type InstrumentName } from './instruments';
import { HAIR, type Cut, type Hair } from './shapes';

export { HAIR };

export const CUTS = {
  pick: { label: 'Pick' },
  sharp: { label: 'Sharp pick' },
  wide: { label: 'Wide pick' },
  blob: { label: 'Round blob' },
} satisfies Record<Cut, { label: string }>;

/** In this order neighbouring tracks are easy to tell apart. */
export const SKINS = {
  orange: { label: 'Orange' },
  teal: { label: 'Teal' },
  yellow: { label: 'Yellow' },
  violet: { label: 'Violet' },
  blue: { label: 'Blue' },
  green: { label: 'Green' },
  silver: { label: 'Silver' },
  slate: { label: 'Slate' },
} as const;
export type Skin = keyof typeof SKINS;

export const DYES = {
  brown: { label: 'Brown' },
  night: { label: 'Night' },
  blond: { label: 'Blond' },
  white: { label: 'White' },
  grey: { label: 'Grey' },
  red: { label: 'Red' },
  navy: { label: 'Navy' },
  teal: { label: 'Teal' },
} as const;
export type Dye = keyof typeof DYES;

export const FACES = {
  calm: { label: 'Calm' },
  happy: { label: 'Happy' },
  cool: { label: 'Cool' },
  wide: { label: 'Wide' },
  wink: { label: 'Wink' },
  fierce: { label: 'Fierce' },
  sleepy: { label: 'Sleepy' },
} as const;
export type FaceName = keyof typeof FACES;

export const LIPS = { bare: { label: 'Nothing' }, moustache: { label: 'Moustache' } } as const;
export type Lip = keyof typeof LIPS;

/** `track`: whatever belongs to the sound of the track that you play. */
export const PLAYS = { track: { label: 'What the track is' }, ...INSTRUMENTS } as const;
export type Plays = 'track' | InstrumentName;

export interface Look {
  cut: Cut;
  skin: Skin;
  hair: Hair;
  dye: Dye;
  face: FaceName;
  lip: Lip;
}

export const plainLook: Look = { cut: 'pick', skin: 'orange', hair: 'none', dye: 'brown', face: 'calm', lip: 'bare' };

const names = <T extends string>(of: Record<T, unknown>) => Object.keys(of) as T[];

/** Yours, piece by piece. */
export const mine = {
  cut: createSavedStore('roadie.band-cut', names(CUTS), plainLook.cut),
  skin: createSavedStore('roadie.band-skin', names(SKINS), plainLook.skin),
  hair: createSavedStore('roadie.band-hair', names(HAIR), plainLook.hair),
  dye: createSavedStore('roadie.band-dye', names(DYES), plainLook.dye),
  face: createSavedStore('roadie.band-face', names(FACES), plainLook.face),
  lip: createSavedStore('roadie.band-lip', names(LIPS), plainLook.lip),
};
export const myInstrument = createSavedStore<Plays>('roadie.band-plays', names(PLAYS), 'track');

export function useMyLook(): Look {
  return { cut: mine.cut.use(), skin: mine.skin.use(), hair: mine.hair.use(), dye: mine.dye.use(), face: mine.face.use(), lip: mine.lip.use() };
}

/** Put on a whole look at once. */
export function wear(look: Look): void {
  mine.cut.set(look.cut);
  mine.skin.set(look.skin);
  mine.hair.set(look.hair);
  mine.dye.set(look.dye);
  mine.face.set(look.face);
  mine.lip.set(look.lip);
}

/** Looks to begin with. */
export const STARTS: readonly { label: string; look: Look }[] = [
  { label: 'Glam', look: { cut: 'pick', skin: 'orange', hair: 'long', dye: 'blond', face: 'happy', lip: 'bare' } },
  { label: 'Emo', look: { cut: 'pick', skin: 'violet', hair: 'fringe', dye: 'night', face: 'sleepy', lip: 'bare' } },
  { label: 'Punk', look: { cut: 'sharp', skin: 'teal', hair: 'mohawk', dye: 'white', face: 'fierce', lip: 'bare' } },
  { label: 'New wave', look: { cut: 'blob', skin: 'yellow', hair: 'quiff', dye: 'brown', face: 'cool', lip: 'bare' } },
  { label: 'Ska', look: { cut: 'wide', skin: 'blue', hair: 'hat', dye: 'navy', face: 'wide', lip: 'bare' } },
  { label: 'Grunge', look: { cut: 'pick', skin: 'green', hair: 'beanie', dye: 'red', face: 'cool', lip: 'bare' } },
  { label: 'Soft rock', look: { cut: 'pick', skin: 'orange', hair: 'curls', dye: 'brown', face: 'calm', lip: 'moustache' } },
  { label: 'Metal', look: { cut: 'sharp', skin: 'slate', hair: 'long', dye: 'white', face: 'fierce', lip: 'bare' } },
  { label: 'Hip-hop', look: { cut: 'blob', skin: 'silver', hair: 'phones', dye: 'night', face: 'wink', lip: 'bare' } },
];

const pick = <T extends string>(of: Record<T, unknown>, at: number): T => names(of)[at % names(of).length]!;

/**
 * Everybody else, by the numbers of their tracks, so that they stay who they are when others come. Nobody has your
 * colour, and nobody somebody else's before all of them are taken.
 */
export function castOf(tracks: readonly number[], yours: Skin): Map<number, Look> {
  const others = names(SKINS).filter((skin) => skin !== yours);
  let free: Skin[] = [];
  const cast = new Map<number, Look>();
  for (const track of [...tracks].sort((a, b) => a - b)) {
    if (free.length === 0) free = [...others];
    const wanted = others[track % others.length]!;
    const skin = free.includes(wanted) ? wanted : free[0]!;
    free = free.filter((one) => one !== skin);
    cast.set(track, {
      skin,
      cut: pick(CUTS, track * 3 + 1),
      hair: pick(HAIR, track * 5 + 2),
      dye: pick(DYES, track * 3 + 2),
      face: (['calm', 'happy', 'cool', 'calm', 'wide', 'fierce'] as const)[track % 6]!,
      lip: 'bare',
    });
  }
  return cast;
}

/** Anything at all. `chance` gives numbers from 0 to 1. */
export function anyLook(chance: () => number = Math.random): Look {
  const any = <T extends string>(of: Record<T, unknown>) => pick(of, Math.floor(chance() * names(of).length));
  return { cut: any(CUTS), skin: any(SKINS), hair: any(HAIR), dye: any(DYES), face: any(FACES), lip: chance() < 0.2 ? 'moustache' : 'bare' };
}
