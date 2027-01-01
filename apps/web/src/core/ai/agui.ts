/**
 * AG-UI event stream types, SSE parser, RFC 6902 JSON Patch applier, and local
 * generative Amp/Pedal/Rig card builder matching `crates/rh-ai/src/agui.rs` & `cards.rs`.
 */
import type { Patch } from '../types/Patch';
import type { Reply } from './types';

// ---------------------------------------------------------------- protocol types

/** Surface kind for Roadie generative UI cards (`ui://roadie/*`). */
export type CardKind = 'amp' | 'pedal' | 'rig';

/** Addressable stompbox slot on the Roadie pedalboard. */
export type PedalSlot = 'gate' | 'comp' | 'dirt' | 'motion' | 'echo' | 'space';

/** Historical provenance metadata matching `rh_ai::cards::GearProvenance`. */
export interface GearProvenance {
  id: string;
  name: string;
  era: string;
  maker: string;
  history: string;
  sourceLabel: string;
  sourceUrl: string;
}

/** Amplifier faceplate snapshot carried inside a generative card. */
export interface AmpCardData {
  head: string;
  name: string;
  bypassed: boolean;
  ampMod: string;
  cab: string;
  mic: string;
  drive: number;
  tone: number;
  low: number;
  mid: number;
  midHz: number;
  high: number;
  room: number;
  width: number;
  provenance?: GearProvenance | null;
}

/** Stompbox pedal slot snapshot carried inside a generative card. */
export interface PedalCardData {
  slot: PedalSlot;
  label: string;
  kind: string;
  active: boolean;
  bypassed: boolean;
  amount: number;
  tone: number;
  preEcho: boolean;
  provenance?: GearProvenance | null;
}

/** Macro knob positions normalized to 0..=100. */
export interface MacroData {
  tone: number;
  drive: number;
  motion: number;
  space: number;
  echo: number;
  sustain: number;
}

/** Acoustic summary metrics displayed on Amp and Rig cards. */
export interface CardStats {
  brightnessHz: number;
  warmth: number;
  sustain: number;
  loudnessLufs: number;
}

/** Complete generative UI card payload shared between MCP Apps, AG-UI, and Roadie Web. */
export interface GenerativeCard {
  kind: CardKind;
  uiUri: string;
  title: string;
  subtitle: string;
  patchId: string;
  patchName: string;
  category: string;
  trackId?: number;
  amp: AmpCardData;
  pedals: PedalCardData[];
  activePedal?: PedalSlot;
  macros: MacroData;
  stats: CardStats;
  provenance?: GearProvenance | null;
  sound?: Record<string, unknown>;
}

/** Single RFC 6902 JSON Patch operation emitted inside AG-UI `STATE_DELTA`. */
export interface JsonPatchOp {
  op: 'add' | 'replace' | 'remove';
  path: string;
  value?: unknown;
}

/** Subset of AG-UI `SCREAMING_SNAKE_CASE` events emitted by `POST /v1/ag-ui`. */
export type AgUiEvent =
  | { type: 'RUN_STARTED'; threadId: string; runId: string; timestamp: number }
  | { type: 'STEP_STARTED'; stepName: string; timestamp: number }
  | { type: 'STEP_FINISHED'; stepName: string; timestamp: number }
  | { type: 'TEXT_MESSAGE_START'; messageId: string; role: string; timestamp: number }
  | { type: 'TEXT_MESSAGE_CONTENT'; messageId: string; delta: string }
  | { type: 'TEXT_MESSAGE_END'; messageId: string }
  | { type: 'STATE_SNAPSHOT'; snapshot: Record<string, unknown> }
  | { type: 'STATE_DELTA'; delta: JsonPatchOp[] }
  | { type: 'CUSTOM'; name: string; value: unknown }
  | { type: 'RUN_FINISHED'; threadId: string; runId: string; result?: { reply?: Reply; cards?: GenerativeCard[] } }
  | { type: 'RUN_ERROR'; message: string; code?: string };

/** Custom AG-UI event name carrying a Roadie generative card. */
export const CARD_EVENT_NAME = 'roadie.ui.card';

// ---------------------------------------------------------------- SSE parsing

/** Incrementally parse an SSE byte stream into typed AG-UI events. */
export async function parseAgUiStream(
  body: ReadableStream<Uint8Array>,
  onEvent: (event: AgUiEvent) => void,
): Promise<void> {
  const reader = body.getReader();
  const decoder = new TextDecoder();
  let buffer = '';
  try {
    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      buffer += decoder.decode(value, { stream: true });
      const blocks = buffer.split(/\r?\n\r?\n/);
      buffer = blocks.pop() ?? '';
      for (const block of blocks) {
        const parsed = parseSseBlock(block);
        if (parsed) onEvent(parsed);
      }
    }
    if (buffer.trim()) {
      const parsed = parseSseBlock(buffer);
      if (parsed) onEvent(parsed);
    }
  } finally {
    reader.releaseLock();
  }
}

/** Decode a single SSE frame into an `AgUiEvent` if it carries valid JSON `data:`. */
export function parseSseBlock(block: string): AgUiEvent | null {
  const dataLines = block
    .split(/\r?\n/)
    .filter((line) => line.startsWith('data:'))
    .map((line) => line.slice(5).trimStart());
  if (dataLines.length === 0) return null;
  try {
    const parsed = JSON.parse(dataLines.join('\n')) as AgUiEvent;
    return parsed && typeof parsed === 'object' && typeof parsed.type === 'string' ? parsed : null;
  } catch {
    return null;
  }
}

// ---------------------------------------------------------------- RFC 6902 patch applier

/** Apply a list of RFC 6902 `add`/`replace`/`remove` operations without mutating `base`. */
export function applyJsonPatch<T extends Record<string, unknown>>(base: T, ops: readonly JsonPatchOp[]): T {
  const copy = JSON.parse(JSON.stringify(base)) as Record<string, unknown>;
  for (const op of ops) {
    if (!op.path.startsWith('/')) continue;
    const segments = op.path
      .slice(1)
      .split('/')
      .map((s) => s.replace(/~1/g, '/').replace(/~0/g, '~'));
    if (segments.length === 0 || segments.some((s) => s === '__proto__' || s === 'constructor' || s === 'prototype')) {
      continue;
    }
    let cursor: Record<string, unknown> = copy;
    for (let i = 0; i < segments.length - 1; i++) {
      const seg = segments[i]!;
      const next = cursor[seg];
      if (!next || typeof next !== 'object' || Array.isArray(next)) {
        if (op.op === 'remove') break;
        cursor[seg] = {};
      }
      cursor = cursor[seg] as Record<string, unknown>;
    }
    const last = segments.at(-1)!;
    if (op.op === 'remove') delete cursor[last];
    else cursor[last] = op.value;
  }
  return copy as T;
}

// ---------------------------------------------------------------- local fallback card builder

/** Build a generative card directly from a `Patch` so API-key and Copy/Paste turns also get live cards. */
export function cardFromPatch(patch: Patch, kind: CardKind = 'rig', activePedal?: PedalSlot): GenerativeCard {
  const pct = (n: number) => Math.round(Math.max(0, Math.min(1, n)) * 100);
  const signedPct = (n: number) => Math.round(Math.max(-1, Math.min(1, n)) * 100);
  const s = patch.shape;
  const macros: MacroData = {
    tone: pct(patch.macros[0] ?? 0.5),
    drive: pct(patch.macros[1] ?? 0),
    motion: pct(patch.macros[2] ?? 0),
    space: pct(patch.macros[3] ?? 0),
    echo: pct(patch.macros[4] ?? 0),
    sustain: pct(patch.macros[5] ?? 0.5),
  };
  const labelize = (id: string) =>
    id.replace(/([A-Z])/g, ' $1').replace(/^./, (c) => c.toUpperCase());
  const pedals: PedalCardData[] = [
    { slot: 'gate', label: 'Gate', kind: 'gate', active: s.gate > 0.01, bypassed: false, amount: pct(s.gate), tone: 50, preEcho: false },
    { slot: 'comp', label: 'Leveller', kind: s.comp, active: s.squash > 0.01 && !patch.bypass.leveler, bypassed: patch.bypass.leveler, amount: pct(s.squash), tone: 50, preEcho: false },
    { slot: 'dirt', label: 'Dirt', kind: patch.dirt.kind, active: patch.dirt.kind !== 'none' && !patch.bypass.dirt, bypassed: patch.bypass.dirt, amount: pct(patch.dirt.amount), tone: pct(patch.dirt.tone), preEcho: false },
    { slot: 'motion', label: 'Motion', kind: patch.motion, active: patch.motion !== 'none' && macros.motion > 0 && !patch.bypass.motion, bypassed: patch.bypass.motion, amount: macros.motion, tone: 50, preEcho: false },
    { slot: 'echo', label: 'Echo', kind: s.echoKind, active: macros.echo > 0 && !patch.bypass.echo, bypassed: patch.bypass.echo, amount: macros.echo, tone: 50, preEcho: s.preEcho },
    { slot: 'space', label: 'Space', kind: s.spaceKind, active: (macros.space > 0 || s.room > 0.01) && !patch.bypass.space, bypassed: patch.bypass.space, amount: macros.space, tone: pct(s.room), preEcho: s.preEcho },
  ];
  return {
    kind,
    uiUri: kind === 'amp' ? 'ui://roadie/amp-card' : kind === 'pedal' ? 'ui://roadie/pedal-card' : 'ui://roadie/rig-card',
    title: kind === 'amp' ? `${labelize(s.amp)} Amp` : patch.name,
    subtitle: `${labelize(s.cab)} / ${labelize(s.mic)}`,
    patchId: patch.id,
    patchName: patch.name,
    category: patch.category,
    amp: {
      head: s.amp,
      name: labelize(s.amp),
      bypassed: patch.bypass.amp,
      ampMod: s.ampMod,
      cab: s.cab,
      mic: s.mic,
      drive: macros.drive,
      tone: macros.tone,
      low: signedPct(s.low),
      mid: signedPct(s.mid),
      midHz: Math.round(s.midHz),
      high: signedPct(s.high),
      room: pct(s.room),
      width: pct(s.width),
    },
    pedals,
    activePedal,
    macros,
    stats: {
      brightnessHz: 0,
      warmth: 0,
      sustain: macros.sustain,
      loudnessLufs: -18,
    },
  };
}

/** Human-readable summary for an RFC 6902 delta chip shown after an AG-UI turn. */
export function formatDeltaChip(op: JsonPatchOp): string {
  const path = op.path.replace(/^\//, '').replace(/\//g, '.');
  if (op.op === 'remove') return `removed ${path}`;
  const value = Array.isArray(op.value)
    ? op.value.length === 0
      ? 'all on'
      : op.value.join(', ')
    : String(op.value);
  return `${path} → ${value}`;
}
