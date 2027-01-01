/**
 * What a song is made from: the words, and over them what was chosen by hand in the advanced form. A choice counts
 * until it is taken back; other words and another style fill in only the rest. What the words mean is up to the core.
 */
import type { Brief, Length, Part, StyleInfo, Understood } from '../../core/compose';
import type { Category } from '../../core/model';
import type { Studio } from '../../core/studio';
import { createStore } from '../store';
import { description, EXAMPLE, IDEAS } from './state';

export const KEYS = ['C', 'C# / Db', 'D', 'D# / Eb', 'E', 'F', 'F# / Gb', 'G', 'G# / Ab', 'A', 'A# / Bb', 'B'];
export const LENGTHS: readonly { value: Length; label: string }[] = [
  { value: 'loop', label: 'Loop, 8 bars' },
  { value: 'short', label: 'Short, 24 bars' },
  { value: 'full', label: 'Full, 52 bars' },
];
/** Who can play, and which sounds suit them. The drummer brings the kit that belongs to the style. */
export const PLAYERS: readonly { part: Part; name: string; sounds: readonly Category[] }[] = [
  { part: 'drums', name: 'Drums', sounds: [] },
  { part: 'bass', name: 'Bass', sounds: ['bass'] },
  { part: 'chords', name: 'Chords', sounds: ['keys', 'organ', 'guitar'] },
  { part: 'pad', name: 'Pad', sounds: ['pads'] },
  { part: 'lead', name: 'Lead', sounds: ['leads', 'guitar', 'keys'] },
];

type Field = 'name' | 'style' | 'root' | 'minor' | 'tempo' | 'length';
export interface Choices extends Partial<Pick<Brief, Field>> {
  /** Who was called in, or sent away. */
  players: Partial<Record<Part, boolean>>;
  /** Ids of sounds. '' is the one that suits the style. */
  sounds: Partial<Record<Part, string>>;
}

const NONE: Choices = { players: {}, sounds: {} };
export const chosen = createStore<Choices>(NONE);
export const isAny = ({ players, sounds, ...fields }: Choices): boolean =>
  [players, sounds, fields].some((some) => Object.keys(some).length > 0);

/** What the words mean, and what the same words mean in each style, by its id. */
export interface Told extends Understood {
  words: string;
  styles?: Record<string, Brief>;
}
export function tell(studio: Pick<Studio, 'understand'>, words: string): Told | null {
  const told = studio.understand(words);
  return told && { ...told, words };
}

/** Without a choice. A song that no words were said about gets its name from the core, after its style and key. */
export function plain({ words, brief, styles }: Told, style = brief.style): Brief {
  const { name, ...meant } = styles?.[style] ?? { ...brief, style };
  return { ...meant, name: words.trim() ? name : '' };
}

/** What Create makes. */
export function wishOf(told: Told, { players, sounds, ...fields }: Choices): Brief {
  const brief = { ...plain(told, fields.style), ...fields };
  const parts = PLAYERS.map(({ part }) => part).filter((part) => players[part] ?? brief.parts.includes(part));
  const named = Object.entries({ ...brief.sounds, ...sounds }).filter(([, id]) => id);
  // Nobody at all is not a band.
  return { ...brief, parts: parts.length > 0 ? parts : brief.parts, sounds: Object.fromEntries(named) };
}

/** `all` with this in it. What would be there anyway is no choice, so it goes on following the words. */
function having<T extends object>(all: T, key: keyof T, value: unknown, anyway: unknown): T {
  const { [key]: _, ...others } = all;
  return { ...others, ...(value !== anyway && { [key]: value }) } as T;
}
export function choose<F extends Field>(told: Told, field: F, value: Brief[F]): void {
  const now = chosen.get();
  // A style stands against the one in the words, everything else against what is usual in the style that counts.
  const anyway = plain(told, field === 'style' ? undefined : now.style)[field];
  chosen.set(having(now, field, value, anyway));
}
/** An empty name is none, so the song is called after its words again. */
export function forgetName(): void {
  const { name: _, ...others } = chosen.get();
  chosen.set(others);
}
export function choosePlayer(told: Told, part: Part, plays: boolean): void {
  const now = chosen.get();
  const anyway = plain(told, now.style).parts.includes(part);
  chosen.set({ ...now, players: having(now.players, part, plays, anyway) });
}
export function chooseSound(told: Told, part: Part, id: string): void {
  const now = chosen.get();
  const anyway = plain(told, now.style).sounds[part] ?? '';
  chosen.set({ ...now, sounds: having(now.sounds, part, id, anyway) });
}

/** The choices, for somebody who does not see the fields. */
export function inWords(
  { name, style, root, minor, tempo, length, players, sounds }: Choices,
  wish: Brief,
  styles: readonly StyleInfo[],
  patches: readonly { id: string; name: string }[],
): string[] {
  const nameOf = (id: string, of: readonly { id: string; name: string }[]) => of.find((one) => one.id === id)?.name;
  const words = [
    name && `Called ${name}`,
    style && nameOf(style, styles),
    (root ?? minor) !== undefined && `${KEYS[wish.root]} ${wish.minor ? 'minor' : 'major'}`,
    tempo && `${tempo} bpm`,
    LENGTHS.find(({ value }) => value === length)?.label,
    ...PLAYERS.flatMap(({ part, name: player }) => {
      const plays = wish.parts.includes(part);
      const sound = sounds[part];
      return [
        players[part] !== undefined && `${plays ? 'With' : 'No'} ${player.toLowerCase()}`,
        plays && sound !== undefined && `${player}: ${nameOf(sound, patches) ?? 'what suits the style'}`,
      ];
    }),
  ];
  return words.filter((one): one is string => Boolean(one));
}

/** What an idea, or a fresh start, took the place of. Without `words` it is only about the choices. */
export const earlier = createStore<{ words?: string; choices: Choices } | null>(null);

/** An idea is a whole wish. What somebody wrote or chose can come back; another idea is still in the list. */
export function takeIdea(idea: string): void {
  const [words, choices] = [description.get(), chosen.get()];
  const isOwn = words.trim() !== '' && words !== idea && ![EXAMPLE, ...IDEAS].includes(words);
  if (isOwn || isAny(choices)) earlier.set({ words, choices });
  description.set(idea);
  chosen.set(NONE);
}
export function dropChoices(): void {
  if (isAny(chosen.get())) earlier.set({ ...earlier.get(), choices: chosen.get() });
  chosen.set(NONE);
}
export function bringBack(): void {
  const before = earlier.get();
  if (!before) return;
  earlier.set(null);
  if (before.words !== undefined) takeIdea(before.words);
  chosen.set(before.choices);
}
/** For the form without the words. If there are any to come back, they still can. */
export function bringChoicesBack(): void {
  const before = earlier.get();
  if (!before) return;
  earlier.set(before.words === undefined ? null : { ...before, choices: NONE });
  chosen.set(before.choices);
}
