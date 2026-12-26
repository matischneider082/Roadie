import { importer, midi, Settings } from '@coderline/alphatab/core';
import { categoryFor, cleanName, MAX_NOTES, MAX_SCORE_BYTES, MAX_TICK, validateScore, type ImportedScore, type ScorePart } from './practiceImport';

/** Read only locally selected notation. Run this in a dedicated, time-limited worker. */
export function readNotation(bytes: Uint8Array, name: string): ImportedScore {
  if (!bytes.length || bytes.length > MAX_SCORE_BYTES) throw new Error('Notation file is empty or larger than 8 MB.');
  // ZIP-based GP/MXL scores must fit a bounded uncompressed budget. Do not accept ZIP64 or
  // multi-disk archives. The parser still runs in an isolated worker, with a deadline.
  if (bytes[0] === 0x50 && bytes[1] === 0x4b) checkZip(bytes);
  const settings = new Settings();
  settings.importer.maxDecodingBufferSize = 32 * 1024 * 1024;
  const score = importer.ScoreLoader.loadScoreFromBytes(bytes, settings);
  if (!score.tracks.length || score.tracks.length > 16 || !score.masterBars.length || score.masterBars.length > 2000) {
    throw new Error('Choose a score with up to 16 tracks and 2,000 bars.');
  }
  const parts: ScorePart[] = score.tracks.map((t, i) => ({
    name: cleanName(t.name, 'Track ' + (i + 1)), category: categoryFor(t.playbackInfo.program, t.isPercussion), notes: [],
  }));
  const warnings = new Set<string>();
  let tempo = score.tempo || 120;
  const first = score.masterBars[0]!;
  const timeSig = { num: first.timeSignatureNumerator, den: first.timeSignatureDenominator };
  let count = 0, shift = 0, bars = 0;
  const handler: ConstructorParameters<typeof midi.MidiFileGenerator>[2] = {
    addTickShift: (value) => { shift = value; },
    addTimeSignature: (_tick, num, den) => {
      if (num !== timeSig.num || den !== timeSig.den) warnings.add('Time signature changes are not imported.');
      if (++bars > 2000) throw new Error('Repeated score exceeds 2,000 bars.');
    },
    addNote: (track, start, len, key, vel) => {
      if (++count > MAX_NOTES || start + len + shift > MAX_TICK) throw new Error('Expanded score is too large.');
      const part = parts[track];
      if (!part) throw new Error('Invalid score track.');
      part.notes.push({ start: Math.round(start + shift), len: Math.max(1, Math.round(len)), key: Math.round(key), vel: Math.max(1, Math.min(127, Math.round(vel))), string: 0 });
    },
    addTempo: (tick, value) => { if (tick === 0) tempo = value; else if (value !== tempo) warnings.add('Tempo changes are not imported; the starting tempo is used.'); },
    addBend: () => { warnings.add('Pitch bends and continuous effects are not imported.'); },
    addNoteBend: () => { warnings.add('Pitch bends and continuous effects are not imported.'); },
    addRest: () => {}, addMetronome: () => {}, addControlChange: () => {}, addProgramChange: () => {},
    finishTrack: (_track, tick) => { if (tick + shift > MAX_TICK) throw new Error('Expanded score exceeds the timeline.'); },
  };
  new midi.MidiFileGenerator(score, settings, handler).generate();
  warnings.add('Notation layout, original fingerings, backing audio and continuous effects are not carried into Arrange.');
  return validateScore({ name: cleanName(score.title || name, 'Imported score'), tempo, timeSig, parts: parts.filter(p => p.notes.length), warnings: [...warnings] });
}

export function checkZip(bytes: Uint8Array): void {
  const data = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const u16 = (at: number) => data.getUint16(at, true);
  const u32 = (at: number) => data.getUint32(at, true);
  let end = bytes.length - 22;
  while (end >= Math.max(0, bytes.length - 65557) && !(u32(end) === 0x06054b50 && end + 22 + u16(end + 20) === bytes.length)) end--;
  if (end < Math.max(0, bytes.length - 65557) || end + 22 + u16(end + 20) !== bytes.length || u32(end) !== 0x06054b50 || u16(end + 4) || u16(end + 6)) throw new Error('Invalid or unsupported notation archive.');
  const count = u16(end + 10);
  const size = u32(end + 12), offset = u32(end + 16);
  if (!count || count > 256 || u16(end + 8) !== count || offset + size !== end) throw new Error('Notation archive exceeds safe limits.');
  let at = offset, total = 0;
  for (let i = 0; i < count; i++) {
    if (at + 46 > end || u32(at) !== 0x02014b50 || (u16(at + 8) & 1)) throw new Error('Invalid or encrypted notation archive.');
    total += u32(at + 24);
    if (total > 32 * 1024 * 1024) throw new Error('Expanded notation archive is too large.');
    at += 46 + u16(at + 28) + u16(at + 30) + u16(at + 32);
  }
  if (at !== end) throw new Error('Invalid notation archive directory.');
}
