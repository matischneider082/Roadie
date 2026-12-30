/** Local score interchange. No URLs, uploads, remote media, or executable document content. */
import type { Category, Note, Patch, Project, TimeSig } from './model';
import { barTicks, MAX_TRACKS, PPQ } from './music';

export const MAX_SCORE_BYTES = 8 * 1024 * 1024;
export const MAX_NOTES = 60_000;
export const MAX_TICK = PPQ * 4 * 2000;
export type ScoreNote = Pick<Note, 'start' | 'len' | 'key' | 'vel' | 'string'>;
export interface ScorePart {
  name: string;
  category: Category;
  notes: ScoreNote[];
}
export interface ImportedScore {
  name: string;
  tempo: number;
  timeSig: TimeSig;
  parts: ScorePart[];
  warnings: string[];
}

export const cleanName = (value: string, fallback: string): string =>
  value.replace(/[\u0000-\u001f\u007f\u202a-\u202e\u2066-\u2069]/g, ' ').trim().slice(0, 80) || fallback;

export function categoryFor(program: number, drums = false): Category {
  if (drums) return 'drums';
  if (program >= 24 && program < 32) return 'guitar';
  if (program >= 32 && program < 40) return 'bass';
  if (program >= 16 && program < 24) return 'organ';
  if (program >= 80 && program < 88) return 'leads';
  if (program >= 88 && program < 96) return 'pads';
  return 'keys';
}

export function validateScore(score: ImportedScore): ImportedScore {
  if (!score.parts.length) throw new Error('No playable notes were found.');
  if (score.parts.length > MAX_TRACKS) throw new Error('This score has more than 16 playable parts. Export a smaller selection.');
  let count = 0;
  for (const part of score.parts) {
    count += part.notes.length;
    for (const n of part.notes) {
      if (![n.start, n.len, n.key, n.vel, n.string].every(Number.isInteger) ||
          n.start < 0 || n.len < 1 || n.start + n.len > MAX_TICK ||
          n.key < 0 || n.key > 127 || n.vel < 1 || n.vel > 127 || n.string < 0 || n.string > 6) {
        throw new Error('The score contains a note outside Roadie’s supported range.');
      }
    }
    part.notes.sort((a, b) => a.start - b.start || a.key - b.key);
  }
  if (count > MAX_NOTES) throw new Error('This score exceeds 60,000 notes. Export a smaller selection.');
  if (!Number.isFinite(score.tempo) || score.tempo < 30 || score.tempo > 300) {
    score.warnings.push('Tempo adjusted to Roadie’s 30–300 BPM range.');
    score.tempo = Number.isFinite(score.tempo) ? Math.max(30, Math.min(300, score.tempo)) : 120;
  }
  if (![2, 4, 8].includes(score.timeSig.den) || score.timeSig.num < 1 || score.timeSig.num > 16) {
    score.warnings.push('Unsupported time signature; using 4/4.');
    score.timeSig = { num: 4, den: 4 };
  }
  return score;
}

/** Build a native Roadie document with fresh IDs and only local, factory-supplied patches. */
export function scoreProject(score: ImportedScore, patches: readonly Patch[], chosen: readonly number[]): Project {
  validateScore(score);
  const parts = score.parts.filter((_, i) => chosen.includes(i));
  if (!parts.length) throw new Error('Choose at least one part.');
  let nextId = 1;
  const bar = barTicks(score.timeSig);
  const tracks = parts.map((part) => {
    const patch = patches.find((p) => p.category === part.category && !p.layers.some((l) => l.voice.type === 'live')) ??
      patches.find((p) => p.category === 'keys' && !p.layers.some((l) => l.voice.type === 'live'));
    if (!patch) throw new Error('No compatible factory sounds are installed.');
    const id = nextId++;
    const regionId = nextId++;
    const end = part.notes.reduce((max, n) => Math.max(max, n.start + n.len), 1);
    const len = Math.min(MAX_TICK, Math.ceil(end / bar) * bar);
    return {
      id, name: part.name, patch, mix: { volume: 0.65, pan: 0, mute: false, solo: false },
      regions: [{ id: regionId, name: part.name, start: 0, len, contentLen: len, muted: false,
        quantize: { grid: 0, strength: 0.85, swing: 0 }, transpose: 0,
        notes: part.notes.map((n) => ({ ...n, id: nextId++, bends: [], expr: [] })) }],
    };
  });
  return { version: 1, name: score.name, tempo: score.tempo, timeSig: score.timeSig,
    cycle: { on: false, start: 0, end: bar }, metronome: { on: false, onWhileRecording: true, countInBars: 1, volume: 0.6 },
    masterVolume: 0.65, tracks, sections: [], nextId };
}

/** Strict, bounded Standard MIDI File reader (format 0/1, PPQ timing). */
export function readMidi(bytes: Uint8Array, name: string): ImportedScore {
  if (bytes.length > MAX_SCORE_BYTES) throw new Error('MIDI file is too large (8 MB maximum).');
  let at = 0;
  let limit = bytes.length;
  const fail = (): never => { throw new Error('Invalid or unsupported MIDI file.'); };
  const byte = (): number => at < limit ? bytes[at++]! : fail();
  const uint = (n: number): number => { let v = 0; while (n-- > 0) v = v * 256 + byte(); return v; };
  const vlq = (): number => {
    let v = 0;
    for (let i = 0; i < 4; i++) { const b = byte(); v = v * 128 + (b & 127); if (!(b & 128)) return v; }
    return fail();
  };
  const chunk = (tag: string): number => {
    for (const c of tag) if (byte() !== c.charCodeAt(0)) fail();
    const size = uint(4);
    const end = at + size;
    if (end > limit) fail();
    return end;
  };
  const headerEnd = chunk('MThd');
  if (headerEnd - at < 6) fail();
  const format = uint(2), count = uint(2), division = uint(2);
  if (format > 1 || count < 1 || count > 128 || (format === 0 && count !== 1) || division === 0 || division > 32767) fail();
  at = headerEnd;
  const scale = (t: number) => Math.round(t * PPQ / division);
  const parts: ScorePart[] = [];
  const tempos: { tick: number; bpm: number }[] = [];
  const meters: { tick: number; num: number; den: number }[] = [];
  const warnings = new Set<string>();
  let total = 0;
  let eventCount = 0;
  for (let tr = 0; tr < count; tr++) {
    limit = bytes.length;
    limit = chunk('MTrk');
    let tick = 0, running = 0, label = '';
    const channels = new Map<number, { program: number; notes: ScoreNote[]; active: Map<number, { start: number; vel: number }> }>();
    const channel = (ch: number) => {
      let part = channels.get(ch);
      if (!part) { part = { program: 0, notes: [], active: new Map() }; channels.set(ch, part); }
      return part;
    };
    const close = (ch: number, key: number) => {
      const p = channel(ch), note = p.active.get(key);
      if (!note) return;
      p.active.delete(key);
      if (++total > MAX_NOTES) throw new Error('Too many MIDI notes.');
      const start = scale(note.start);
      p.notes.push({ start, len: Math.max(1, scale(tick) - start), key, vel: note.vel, string: 0 });
    };
    while (at < limit) {
      if (++eventCount > 500_000) throw new Error('Too many MIDI events.');
      tick += vlq();
      if (scale(tick) > MAX_TICK) throw new Error('MIDI file exceeds Roadie’s timeline.');
      let status = byte();
      if (status < 128) {
        if (!running) fail();
        at--; status = running;
      }
      if (status === 255) {
        running = 0;
        const kind = byte(), size = vlq(), end = at + size;
        if (end > limit) fail();
        if (kind === 0x03) label = cleanName(new TextDecoder().decode(bytes.subarray(at, Math.min(end, at + 320))), '');
        else if (kind === 0x51 && size === 3) { const us = uint(3); if (!us) fail(); tempos.push({ tick, bpm: 60_000_000 / us }); }
        else if (kind === 0x58 && size === 4) { const num = byte(), power = byte(); meters.push({ tick, num, den: 2 ** power }); }
        else if (kind === 0x2f) { if (size !== 0 || end !== limit) fail(); break; }
        at = end;
      } else if (status === 0xf0 || status === 0xf7) {
        running = 0;
        const size = vlq(); if (at + size > limit) fail(); at += size;
      } else {
        if (status < 128 || status >= 240) fail();
        running = status;
        const kind = status & 240, ch = status & 15, a = byte();
        const b = kind === 0xc0 || kind === 0xd0 ? 0 : byte();
        if (a > 127 || b > 127) fail();
        if (kind === 0x90 && b > 0) { close(ch, a); channel(ch).active.set(a, { start: tick, vel: b }); }
        else if (kind === 0x80 || kind === 0x90) close(ch, a);
        else if (kind === 0xc0) {
          const p = channel(ch);
          if (p.notes.length || p.active.size) warnings.add('Mid-song instrument changes are not imported.');
          else p.program = a;
        } else if (kind === 0xe0 || kind === 0xb0 || kind === 0xa0 || kind === 0xd0) {
          warnings.add('MIDI controllers, pitch bends and aftertouch are not imported.');
        }
      }
    }
    for (const [ch, p] of channels) {
      if (p.active.size) { warnings.add('Unterminated MIDI notes were closed at the end of their track.'); for (const key of p.active.keys()) close(ch, key); }
      if (p.notes.length) parts.push({ name: cleanName(label + (channels.size > 1 ? ' · Ch ' + (ch + 1) : ''), 'Track ' + (tr + 1)), category: categoryFor(p.program, ch === 9), notes: p.notes });
    }
    at = limit;
  }
  if (at !== bytes.length) fail();
  tempos.sort((a,b) => a.tick-b.tick); meters.sort((a,b) => a.tick-b.tick);
  const tempo = tempos[0]?.tick === 0 ? tempos[0].bpm : 120;
  const timeSig = meters[0]?.tick === 0 ? { num: meters[0].num, den: meters[0].den } : { num: 4, den: 4 };
  if (tempos.some(t => t.bpm !== tempo)) warnings.add('Tempo changes are not imported; the starting tempo is used.');
  if (meters.some(m => m.num !== timeSig.num || m.den !== timeSig.den)) warnings.add('Time signature changes are not imported; the starting meter is used.');
  return validateScore({ name: cleanName(name, 'Imported MIDI'), tempo, timeSig, parts, warnings: [...warnings] });
}
