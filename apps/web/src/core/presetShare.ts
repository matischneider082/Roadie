import type { Patch } from './model';

export const PRESET_FRAGMENT = '#preset=';
const MAX_LINK = 8192;

/** Reuse the existing Roadie sound file format, with no project, recording or user session data. */
export function presetJson({ id, name, category, blurb, layers, dirt, shape, motion, bypass, macros, play, gainDb }: Patch): string {
  return JSON.stringify({ version: 1, sounds: [{ id, name, category, blurb, layers, dirt, shape, motion, bypass, macros, play, gainDb }] });
}

export function presetLink(patch: Patch, page: string): string {
  const url = new URL(page);
  url.search = '';
  url.hash = PRESET_FRAGMENT + encodeURIComponent(presetJson(patch));
  if (url.href.length > MAX_LINK) throw new Error('This preset is too large for a link. Share it as a sound file instead.');
  return url.href;
}

/** Parse only a single sound envelope. The Rust core performs detailed Patch validation when the
 * player explicitly chooses Import. Never load anything or follow URLs from this data. */
export function readPresetLink(hash: string): { json: string; name: string } {
  if (!hash.startsWith(PRESET_FRAGMENT) || hash.length > MAX_LINK) throw new Error('Invalid or oversized preset link.');
  const json = decodeURIComponent(hash.slice(PRESET_FRAGMENT.length));
  const value: unknown = JSON.parse(json);
  if (!value || typeof value !== 'object') throw new Error('Invalid preset link.');
  if (Object.keys(value).some(key => key !== 'version' && key !== 'sounds')) throw new Error('Unexpected preset data.');
  const { version, sounds } = value as { version?: unknown; sounds?: unknown };
  if (version !== 1 || !Array.isArray(sounds) || sounds.length !== 1 || !sounds[0] || typeof sounds[0] !== 'object') throw new Error('Expected one Roadie sound.');
  const patch = sounds[0] as Partial<Patch>;
  const fields = new Set(['id', 'name', 'category', 'blurb', 'layers', 'dirt', 'shape', 'motion', 'bypass', 'macros', 'play', 'gainDb']);
  if (Object.keys(patch).some(key => !fields.has(key))) throw new Error('Unexpected sound data.');
  if (typeof patch.name !== 'string' || !Array.isArray(patch.layers) || patch.layers.length < 1 || patch.layers.length > 2) throw new Error('Invalid sound configuration.');
  return { json, name: patch.name.slice(0, 80) };
}
