import type { Patch, PickupKind, Shape, VoiceParams } from './model';
import { keyName } from './music';
import { AMPS, AMP_MODS, CABS, COMPS, DIRTS, ECHOES, MICS, MOTIONS, PICKUPS, SPACES } from '../ui/board/kinds';
import type { InstrumentFamily, SourceRef } from '../ui/showroom/catalog';
import { GUITARS, type Finish, type RGB } from '../ui/showroom/guitars';
import { SHOWCASE_MODELS, type ShowcaseModel } from '../ui/showroom/geometry';

export interface SoundMeasurement {
  sampleRate: number;
  durationSecs: number;
  peakDbfs: number;
  rmsDbfs: number;
  crestDb: number;
  fundamentalHz: number;
  nearestNote: string;
  centsOff: number;
  centroidHz: number;
  lowDb: number;
  midDb: number;
  highDb: number;
  attackMs: number;
  decayT60Secs: number;
  harmonicTiltDb: number;
}

export type ProfileStats = Record<'output' | 'sustain' | 'brightness' | 'attack' | 'warmth', number>;
export interface RigMatch extends Pick<Shape, 'amp' | 'ampMod' | 'cab' | 'mic' | 'comp' | 'echoKind' | 'spaceKind'> {
  dirt: Patch['dirt']['kind'];
  pickup: PickupKind;
  rationale: string;
}

// Mirror rh-lab's amplitude floor so silence survives JSON round trips.
const db = (amplitude: number) => 20 * Math.log10(Math.max(1e-9, amplitude));
// Bound controls even if a measurement passed by the caller is unavailable.
const clamp = (n: number, lo = 0, hi = 1) => (Number.isFinite(n) ? Math.min(hi, Math.max(lo, n)) : lo);

// Use the same periodic Hann window and lower power of two as rh-lab, storing squared magnitudes for all bands.
function spectrum(x: Float32Array): Float64Array {
  if (x.length < 2) return new Float64Array();
  // Bound FFT scratch space for compressed songs while retaining the complete level and duration readings.
  const n = 2 ** Math.min(18, Math.floor(Math.log2(x.length)));
  const re = new Float64Array(n),
    im = new Float64Array(n);
  for (let i = 0, j = 0; i < n; i++) {
    re[j] = x[i]! * (0.5 - 0.5 * Math.cos((2 * Math.PI * i) / n));
    // Write straight into bit-reversed order for the in-place butterflies.
    let bit = n >> 1;
    while (j & bit) {
      j ^= bit;
      bit >>= 1;
    }
    j |= bit;
  }
  for (let size = 2; size <= n; size *= 2) {
    for (let k = 0; k < size / 2; k++) {
      // Each rotation is shared across all blocks of this size.
      const angle = (-2 * Math.PI * k) / size,
        c = Math.cos(angle),
        s = Math.sin(angle);
      for (let i = k; i < n; i += size) {
        // Mix the even and odd halves before overwriting either input.
        const j = i + size / 2,
          r = re[j]! * c - im[j]! * s,
          t = re[j]! * s + im[j]! * c;
        re[j] = re[i]! - r;
        im[j] = im[i]! - t;
        re[i] = re[i]! + r;
        im[i] = im[i]! + t;
      }
    }
  }
  for (let i = 0; i < n / 2; i++) re[i] = (re[i]! ** 2 + im[i]! ** 2) * (4 / n) ** 2;
  return re.subarray(0, n / 2);
}

// Refine the strongest harmonic's pitch with rh-lab's multi-period correlation and parabolic peak.
function pitch(x: Float32Array, rate: number, hz: number) {
  // A silent or aperiodic sample has no note to display.
  const unpitched = { fundamentalHz: 0, nearestNote: '', centsOff: 0 };
  if (hz < 20 || hz > 5000) return unpitched;
  // Search around the closest equal-tempered note, keeping adjacent correlation peaks out of the window.
  const midi = Math.round(69 + 12 * Math.log2(hz / 440)),
    expected = 440 * 2 ** ((midi - 69) / 12);
  const k = clamp(Math.floor(0.05 * expected), 1, 12),
    lag = (rate / expected) * k,
    half = Math.floor(lag / k / 2);
  const end = Math.ceil(lag / 0.944) + 1,
    n = Math.min(x.length - end - 1, 16384);
  if (n < 2 || half < 1) return unpitched;
  // Keep the same overlap at each lag to avoid biasing the result toward higher notes.
  const a = Math.max(1, Math.floor(lag / 1.06), Math.floor(lag) - half),
    b = Math.min(end, Math.floor(lag) + half);
  const ac = new Float64Array(b - a + 1);
  let best = 0,
    energy = 0;
  for (let i = 0; i < n; i++) energy += x[i]! ** 2;
  for (let j = 0; j < ac.length; j++) {
    // Accumulate in double precision as in the Rust reference.
    let sum = 0;
    for (let i = 0; i < n; i++) sum += x[i]! * x[i + j + a]!;
    ac[j] = sum;
    if (sum >= ac[best]!) best = j;
  }
  if (!energy || ac[best]! < energy * 0.2) return unpitched;
  // Interpolate only interior peaks with non-zero curvature.
  const p = ac[best - 1],
    q = ac[best]!,
    r = ac[best + 1];
  const frac = p !== undefined && r !== undefined && p + r !== 2 * q ? (0.5 * (p - r)) / (p - 2 * q + r) : 0;
  const fundamentalHz = (rate * k) / (a + best + frac);
  const note = 69 + 12 * Math.log2(fundamentalHz / 440);
  return { fundamentalHz, nearestNote: keyName(Math.round(note)), centsOff: (note - Math.round(note)) * 100 };
}

// Read equal 50 ms RMS windows on the falling envelope for rh-lab's two-point T60 estimate.
function decay(x: Float32Array, rate: number, peakAt: number): number {
  // Start after the transient and avoid measuring past the end of a short clip.
  const w = Math.max(1, Math.floor(rate * 0.05)),
    from = peakAt + w;
  let to = Math.min(x.length - w, from + Math.floor(rate * 0.5));
  if (to <= from) return 0;
  // Use the same dB floor at both ends of the slope.
  function level(start: number): number {
    // Sum squared amplitude to make the window independent of polarity.
    let power = 0;
    for (let i = start; i < start + w; i++) power += x[i]! ** 2;
    return db(Math.sqrt(power / w));
  }
  // Step back from the noise floor to keep a short decay measurable.
  const start = level(from);
  while (to - from > w && level(to) < start - 60) to -= w;
  const drop = start - level(to);
  return drop < 0.1 ? 0 : (60 * ((to - from) / rate)) / Math.max(drop, 1e-3);
}

// Measure mono PCM without mutating caller-owned buffers or carrying invalid samples into the spectrum.
export function measureAudio(samples: Float32Array, sampleRate: number): SoundMeasurement {
  // Limit invalid rates before calculating lag bounds and time offsets.
  const rate = Number.isFinite(sampleRate) && sampleRate >= 1 && sampleRate <= 768000 ? sampleRate : 48000;
  const x = samples.every(Number.isFinite) ? samples : samples.map((v) => (Number.isFinite(v) ? v : 0));
  let peak = 0,
    peakAt = 0,
    power = 0;
  for (let i = 0; i < x.length; i++) {
    // Keep the first maximum so a steady tone doesn't push the envelope past the clip.
    const value = Math.abs(x[i]!);
    if (value > peak) {
      peak = value;
      peakAt = i;
    }
    power += value * value;
  }
  // Ignore leading silence in a microphone take while preserving the original duration and average.
  const peakDbfs = db(peak),
    rmsDbfs = db(Math.sqrt(power / Math.max(1, x.length)));
  const onset = peak ? x.findIndex((s) => Math.abs(s) >= peak * 0.1) : 0;
  const rise = peak ? x.findIndex((s) => Math.abs(s) >= peak * 0.9) - onset : 0;
  const active = onset > rate * 0.05 ? x.subarray(onset) : x;
  const bins = peak ? spectrum(active) : new Float64Array(),
    step = rate / Math.max(1, 2 * bins.length);
  // Use energy weighting for the centroid, and integrate non-overlapping bands in linear power.
  let moment = 0,
    total = 0,
    low = 0,
    mid = 0,
    high = 0,
    strongest = 0;
  for (let i = 0; i < bins.length; i++) {
    // Include DC in the centroid but keep it out of the note and tone controls.
    const hz = i * step,
      energy = bins[i]!;
    total += energy;
    moment += hz * energy;
    if (hz >= 20 && (!strongest || energy > bins[strongest]!)) strongest = i;
    if (hz < 40) continue;
    if (hz < 280) low += energy;
    else if (hz < 1600) mid += energy;
    else if (hz <= 8000) high += energy;
  }
  // A clearly resolved lower partial takes precedence over a louder overtone.
  let root = strongest;
  for (let divisor = 2; divisor <= 5; divisor++) {
    // Require a local peak so the Hann main lobe cannot be counted twice.
    const i = Math.round(strongest / divisor);
    if (i * step >= 20 && bins[i]! > bins[strongest]! * 0.04 && bins[i]! > bins[i - 1]! && bins[i]! > bins[i + 1]!)
      root = i;
  }
  // Use the same active window for pitch and spectrum so a delayed onset cannot bias the lag.
  const tuning = pitch(active, rate, root * step);
  // Compare the energy near integer overtones with the fundamental, excluding unrelated broadband noise.
  let first = 0,
    harmonics = 0;
  if (tuning.fundamentalHz) {
    for (let h = 1; h <= 8; h++) {
      // Include the adjacent Hann bins even when a partial falls between frequencies.
      const center = Math.round((h * tuning.fundamentalHz) / step);
      for (let i = Math.max(1, center - 2); i <= Math.min(bins.length - 1, center + 2); i++) {
        if (h === 1) first += bins[i]!;
        else harmonics += bins[i]!;
      }
    }
  }
  return {
    sampleRate: rate,
    durationSecs: x.length / rate,
    peakDbfs,
    rmsDbfs,
    crestDb: peakDbfs - rmsDbfs,
    ...tuning,
    centroidHz: moment / Math.max(1e-12, total),
    // The periodic Hann's one-sided power gain is three for this FFT normalization.
    lowDb: db(Math.sqrt(low / 3)),
    midDb: db(Math.sqrt(mid / 3)),
    highDb: db(Math.sqrt(high / 3)),
    attackMs: (1000 * rise) / rate,
    decayT60Secs: decay(x, rate, peakAt),
    harmonicTiltDb: first ? db(Math.sqrt(harmonics)) - db(Math.sqrt(first)) : 0,
  };
}

// Encode sorted keys directly so integer-like names are not reordered by JSON.stringify.
export function canonicalJson(value: unknown): string {
  if (value === null || typeof value === 'string' || typeof value === 'boolean') return JSON.stringify(value);
  if (typeof value === 'number' && Number.isFinite(value)) return JSON.stringify(value);
  if (Array.isArray(value)) return '[' + Array.from(value, canonicalJson).join(',') + ']';
  if (typeof value !== 'object' || ![Object.prototype, null].includes(Object.getPrototypeOf(value)))
    throw new Error('Expected finite numbers and JSON values only.');
  // Sort by UTF-16 code units rather than browser locale for portable derivations.
  const record = value as Record<string, unknown>;
  return (
    '{' +
    Object.keys(record)
      .sort()
      .map((k) => JSON.stringify(k) + ':' + canonicalJson(record[k]))
      .join(',') +
    '}'
  );
}

// FIPS 180-4 round constants keep the synchronous browser digest independent of secure-context APIs.
const roundConstants = [
  0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
  0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
  0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
  0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
  0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
  0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
  0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
  0xc67178f2,
];
// Rotate 32-bit words without sign extension.
const rotate = (x: number, n: number) => (x >>> n) | (x << (32 - n));

// Hash UTF-8 with the standard big-endian length suffix, including a second block when padding spills over.
export function sha256Hex(input: string): string {
  // Each block has 16 input words and a 64-word expanded schedule.
  const bytes = new TextEncoder().encode(input),
    padded = new Uint8Array(Math.ceil((bytes.length + 9) / 64) * 64);
  const view = new DataView(padded.buffer),
    w = new Uint32Array(64);
  const state = new Uint32Array([
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
  ]);
  padded.set(bytes);
  padded[bytes.length] = 0x80;
  view.setBigUint64(padded.length - 8, BigInt(bytes.length) * 8n);
  for (let offset = 0; offset < padded.length; offset += 64) {
    for (let i = 0; i < 16; i++) w[i] = view.getUint32(offset + 4 * i);
    for (let i = 16; i < 64; i++) {
      // Uint32Array stores the schedule modulo 2^32.
      const x = w[i - 15]!,
        y = w[i - 2]!;
      w[i] =
        w[i - 16]! +
        (rotate(x, 7) ^ rotate(x, 18) ^ (x >>> 3)) +
        w[i - 7]! +
        (rotate(y, 17) ^ rotate(y, 19) ^ (y >>> 10));
    }
    // Preserve the incoming chaining value until all rounds are complete.
    let a = state[0]!,
      b = state[1]!,
      c = state[2]!,
      d = state[3]!;
    let e = state[4]!,
      f = state[5]!,
      g = state[6]!,
      h = state[7]!;
    for (let i = 0; i < 64; i++) {
      // Apply choice, majority and the two large sigma functions from the compression step.
      const t1 = h + (rotate(e, 6) ^ rotate(e, 11) ^ rotate(e, 25)) + ((e & f) ^ (~e & g)) + roundConstants[i]! + w[i]!;
      const t2 = (rotate(a, 2) ^ rotate(a, 13) ^ rotate(a, 22)) + ((a & b) ^ (b & c) ^ (a & c));
      h = g;
      g = f;
      f = e;
      e = (d + t1) | 0;
      d = c;
      c = b;
      b = a;
      a = (t1 + t2) | 0;
    }
    for (const [i, word] of [a, b, c, d, e, f, g, h].entries()) state[i] = state[i]! + word;
  }
  return Array.from(state, (word) => word.toString(16).padStart(8, '0')).join('');
}

// Include the algorithm in portable identifiers so the digest is self-describing.
export const hashConfig = (value: unknown) => 'sha256:' + sha256Hex(canonicalJson(value));

// Use fixed references so two takes remain comparable across imports and sessions.
export function measurementToStats(m: SoundMeasurement): ProfileStats {
  // Faster attacks and warmer low bands receive higher scores.
  const score = (fraction: number) => Math.round(100 * clamp(fraction));
  if (m.peakDbfs <= -180) return { output: 0, sustain: 0, brightness: 0, attack: 0, warmth: 0 };
  return {
    output: score((m.rmsDbfs + 54) / 54),
    sustain: score(m.decayT60Secs / 6),
    brightness: score(Math.log2(1 + m.centroidHz / 250) / 4),
    attack: score(1 / (1 + m.attackMs / 18)),
    warmth: score(0.5 + (m.lowDb - m.highDb) / 60),
  };
}

// Recommend a chain from measured tone and dynamics, leaving the player free to keep their own board.
export function matchRigFromMeasurement(m: SoundMeasurement): RigMatch {
  // Require both edge and a transient before suggesting a driven head.
  const bright = m.centroidHz > 1800 || (m.highDb > -180 && m.highDb > Math.max(m.lowDb, m.midDb) - 3);
  const punch = m.crestDb >= 10 || (m.attackMs < 8 && m.crestDb > 6);
  const heavy = bright && punch,
    warm = !bright && (m.lowDb > m.midDb || m.centroidHz < 650);
  const bass = warm && m.fundamentalHz > 0 && m.fundamentalHz < 105 && m.lowDb > m.midDb;
  const long = m.decayT60Secs >= 2.4;
  return {
    amp: bass ? 'bass' : heavy ? 'britishHigh' : bright ? 'chime' : warm ? 'jazzSolid' : 'clean',
    ampMod: heavy ? 'hotRod' : punch && !warm ? 'preampBoost' : 'stock',
    cab: bass ? 'cab4x10Bass' : heavy ? 'cab4x12Vintage' : bright ? 'combo2x12Alnico' : 'combo2x12Open',
    mic: heavy ? 'blend57121' : warm ? 'ribbon121' : 'condenser87',
    dirt: heavy ? 'overdrive' : bright ? 'transparent' : 'none',
    comp: punch ? 'fet' : 'optical',
    echoKind: long ? 'analog' : bright ? 'digital' : 'tape',
    spaceKind: long ? 'studio' : bright ? 'plate' : 'spring',
    pickup: bass
      ? 'auto'
      : heavy
        ? 'humbuckerBridge'
        : bright
          ? 'singleCoilBridge'
          : warm
            ? 'humbuckerNeck'
            : 'singleCoilNeck',
    rationale:
      (bass
        ? 'Strong lows suit a bass cabinet.'
        : heavy
          ? 'Bright peaks suit a driven stack and fast compression.'
          : bright
            ? 'Upper harmonics suit an open, chiming amp.'
            : warm
              ? 'A clean head and ribbon keep the low mids warm.'
              : 'A clean combo leaves the midrange open.') +
      (long ? ' A short room keeps the long tail clear.' : ' Reverb extends the short tail.'),
  };
}

export interface ProfilePatchOptions {
  basePatch: Patch;
  name?: string;
  family?: InstrumentFamily;
  matchedRig?: boolean;
}

// Replace only the primary voice and measured EQ, preserving the second layer and the optional existing rig.
export function measurementToPatch(m: SoundMeasurement, opts: ProfilePatchOptions): Patch {
  // Keep recommendations separate from the shape fields accepted by the engine.
  const base = opts.basePatch,
    rig = matchRigFromMeasurement(m),
    stats = measurementToStats(m);
  const bass = opts.family === 'bass' || (!opts.family && rig.amp === 'bass');
  const bright = stats.brightness / 100,
    attack = stats.attack / 100;
  const voice: VoiceParams = {
    type: 'plucked',
    material: bass ? (bright > 0.5 ? 'bassRound' : 'bassFlat') : bright < 0.32 ? 'nylon' : 'steel',
    pickup: rig.pickup,
    pickPosition: 0.64 - 0.52 * bright,
    body: 0.22 + (0.68 * stats.warmth) / 100,
    attack,
    decaySecs: clamp(m.decayT60Secs || 4, 0.1, 60),
    palmMute: m.decayT60Secs > 0 ? 0.45 * clamp(1 - m.decayT60Secs) : 0,
  };
  // Limit band compensation to three dB in either direction to keep the result playable.
  const trim = (band: number) => clamp((band - m.rmsDbfs + 6) / 80, -0.25, 0.25);
  const patch: Patch = {
    ...base,
    id: '',
    name: opts.name?.trim() || base.name,
    category: bass ? 'bass' : 'guitar',
    layers: [{ ...(base.layers[0] ?? { level: 1, pan: 0, transpose: 0 }), voice }, ...base.layers.slice(1)],
    shape: { ...base.shape, low: trim(m.lowDb), mid: trim(m.midDb), high: trim(m.highDb) },
  };
  if (opts.matchedRig) {
    // Activate the matched effects even when a dry source patch bypassed the board.
    const { amp, ampMod, cab, mic, comp, echoKind, spaceKind } = rig;
    Object.assign(patch.shape, {
      amp,
      ampMod,
      cab,
      mic,
      comp,
      echoKind,
      spaceKind,
      squash: comp === 'fet' ? 0.38 : 0.2,
      room: 0.16,
    });
    patch.dirt = { kind: rig.dirt, amount: rig.dirt === 'none' ? 0 : 0.28, tone: 0.5 };
    patch.bypass = { ...base.bypass, leveler: false, amp: false, dirt: false, echo: false, space: false };
    patch.macros = [...base.macros];
    patch.macros[3] = 0.22;
    patch.macros[4] = 0.13;
  }
  return patch;
}

// Keep the family picker and the upload allowlist identical to the instrument catalog.
export const PROFILE_FAMILIES = [
  'guitar',
  'bass',
  'drums',
  'keyboard',
  'strings',
  'trumpet',
  'saxophone',
  'flute',
] as const satisfies readonly InstrumentFamily[];
export interface ProfileMeta {
  name: string;
  maker: string;
  era: string;
  family: InstrumentFamily;
  model: ShowcaseModel;
  finish: Finish;
  source?: SourceRef;
}
export interface SoundProfile extends ProfileMeta {
  schema: 'roadie-derivation/v1';
  id: string;
  patch: Patch;
  configHash: string;
  metricsHash: string;
  measurements: SoundMeasurement;
  stats: ProfileStats;
  matchedRig: RigMatch;
}

// Enforce byte limits before parsing or decoding, including multi-byte Unicode labels.
export const PROFILE_BYTES = 512 * 1024;
const storageKey = 'roadie:profiles:v1';

// Only accept JSON records, never arrays or primitive values in an object slot.
function record(value: unknown): Record<string, unknown> {
  if (!value || typeof value !== 'object' || Array.isArray(value)) throw new Error('Expected a profile object.');
  return value as Record<string, unknown>;
}

// Reject unexpected fields so a misspelled or future control cannot silently change a patch.
function fields(value: unknown, names: string[]) {
  // Check own properties only, including unusual JSON names such as __proto__.
  const obj = record(value);
  for (const key of Object.keys(obj)) if (!names.includes(key)) throw new Error('Unknown profile field ' + key);
  return obj;
}

// Keep text bounded and single-line before showing it in the studio.
function label(value: unknown, max = 160): string {
  if (typeof value !== 'string' || value.length > max || /[\u0000-\u001f]/.test(value))
    throw new Error('Invalid profile text.');
  return value;
}

// A sound or sample library ID may also be used as part of a file name.
function slug(value: unknown): string {
  // Match the Rust sanitizer's safe alphabet.
  const id = label(value, 64);
  if (!/^[a-zA-Z0-9_-]*$/.test(id)) throw new Error('Invalid sound ID.');
  return id;
}

// Disallow coercion of nulls, booleans or overflowed JSON numbers into controls.
function finite(value: unknown): number {
  if (typeof value !== 'number' || !Number.isFinite(value)) throw new Error('Expected a finite number.');
  return value;
}

// Clamp each accepted control to the same interval as rh-session.
const control = (v: unknown, lo = 0, hi = 1) => clamp(finite(v), lo, hi);
// A string such as "false" must never switch on an effect.
function flag(value: unknown): boolean {
  if (typeof value !== 'boolean') throw new Error('Expected a switch setting.');
  return value;
}

// Reuse the board's typed choice lists so imports can only select playable variants.
function choice<const T extends string>(value: unknown, options: readonly (T | { value: T })[]): T {
  for (const option of options) {
    // Some enums are stored as plain strings and others have a player-facing label.
    const key = typeof option === 'string' ? option : option.value;
    if (value === key) return key;
  }
  throw new Error('Unknown profile choice.');
}

// Use exact tuple lengths for Rust arrays and shader colors.
function tuple(value: unknown, count: number, high = 1) {
  if (!Array.isArray(value) || value.length !== count) throw new Error('Invalid profile array.');
  return value.map((v) => control(v, 0, high));
}

// Validate every layer, including non-plucked voices in a shared sound library.
function readVoice(raw: unknown): VoiceParams {
  // The table lists unit controls per variant, with other ranges handled explicitly below.
  const controls = {
    sampled: 'instrument softness swell noise size',
    live: 'gainDb gate',
    electric: 'bell bark offset felt decaySecs reed',
    grand: 'felt noise shimmer width decaySecs',
    organ: 'drawbars percussion click attackMs',
    plucked: 'material pickPosition body decaySecs attack pickup palmMute',
    drums: 'kit tune damp',
    synth:
      'shape spread sub noise cutoff resonance envAmount attackMs decayMs sustain releaseMs vibrato drop dropMs glass glassRatio',
  } satisfies Record<VoiceParams['type'], string>;
  // Resolve the discriminant before reading the controls for this voice.
  const type = choice(record(raw).type, Object.keys(controls) as VoiceParams['type'][]);
  const keys = controls[type].split(' '),
    v = fields(raw, ['type', ...keys]);
  for (const key of keys) {
    // Older plucks predate pickup selection and palm muting.
    const value = v[key];
    switch (key) {
      case 'instrument':
        v[key] = slug(value);
        break;
      case 'kit':
        v[key] = choice(value, ['brushes', 'studio', 'vinyl', 'machine']);
        break;
      case 'material':
        v[key] = choice(value, ['steel', 'nylon', 'bassFlat', 'bassRound']);
        break;
      case 'pickup':
        v[key] = value === undefined ? 'auto' : choice(value, PICKUPS);
        break;
      case 'palmMute':
        v[key] = value === undefined ? 0 : control(value);
        break;
      case 'drawbars':
        v[key] = tuple(value, 9, 8).map(Math.round);
        break;
      case 'gainDb':
        v[key] = control(value, -24, 36);
        break;
      case 'decaySecs':
        v[key] = control(value, 0.1, 60);
        break;
      case 'attackMs':
      case 'decayMs':
      case 'releaseMs':
        v[key] = control(value, 0, type === 'organ' ? 4000 : 20000);
        break;
      case 'dropMs':
        v[key] = control(value, 5, 400);
        break;
      case 'glassRatio':
        v[key] = control(value, 0.5, 9);
        break;
      default:
        v[key] = control(value);
    }
  }
  return v as unknown as VoiceParams;
}

// Decode a patch from JSON only after checking every required engine field.
function readPatch(raw: unknown): Patch {
  // Resolve legacy rig controls to the same neutral defaults as the Rust decoder.
  const p = fields(raw, [
    'id',
    'name',
    'category',
    'blurb',
    'layers',
    'dirt',
    'shape',
    'motion',
    'bypass',
    'macros',
    'play',
    'gainDb',
  ]);
  const s = fields(p.shape, [
    'amp',
    'ampMod',
    'comp',
    'echoKind',
    'spaceKind',
    'gate',
    'preEcho',
    'cab',
    'mic',
    'low',
    'mid',
    'midHz',
    'high',
    'squash',
    'room',
    'width',
  ]);
  const d = fields(p.dirt, ['kind', 'amount', 'tone']),
    play = fields(p.play, ['mono', 'glideMs', 'velocityCurve', 'expression']);
  const b = fields(p.bypass, ['leveler', 'dirt', 'amp', 'motion', 'echo', 'space']);
  if (!Array.isArray(p.layers) || !p.layers.length || p.layers.length > 2)
    throw new Error('Expected one or two layers.');
  return {
    id: slug(p.id),
    name: label(p.name),
    category: choice(p.category, ['keys', 'organ', 'guitar', 'bass', 'pads', 'leads', 'drums']),
    blurb: label(p.blurb),
    motion: choice(p.motion, MOTIONS),
    gainDb: control(p.gainDb, -60, 24),
    macros: tuple(p.macros, 6) as Patch['macros'],
    layers: p.layers.map((entry) => {
      // A second voice must satisfy the same limits as the primary one.
      const l = fields(entry, ['voice', 'level', 'pan', 'transpose']);
      return {
        voice: readVoice(l.voice),
        level: control(l.level),
        pan: control(l.pan, -1, 1),
        transpose: Math.round(control(l.transpose, -36, 36)),
      };
    }),
    dirt: { kind: choice(d.kind, DIRTS), amount: control(d.amount), tone: control(d.tone) },
    play: {
      mono: flag(play.mono),
      glideMs: control(play.glideMs, 0, 2000),
      velocityCurve: control(play.velocityCurve, 0.2, 3),
      expression: control(play.expression),
    },
    bypass: {
      amp: flag(b.amp),
      dirt: flag(b.dirt),
      leveler: flag(b.leveler),
      motion: flag(b.motion),
      echo: flag(b.echo),
      space: flag(b.space),
    },
    shape: {
      amp: choice(s.amp, AMPS),
      ampMod: s.ampMod === undefined ? 'stock' : choice(s.ampMod, AMP_MODS),
      comp: s.comp === undefined ? 'optical' : choice(s.comp, COMPS),
      echoKind: s.echoKind === undefined ? 'tape' : choice(s.echoKind, ECHOES),
      spaceKind: s.spaceKind === undefined ? 'studio' : choice(s.spaceKind, SPACES),
      cab: s.cab === undefined ? 'matched' : choice(s.cab, CABS),
      mic: s.mic === undefined ? 'dynamic57' : choice(s.mic, MICS),
      gate: s.gate === undefined ? 0 : control(s.gate),
      preEcho: s.preEcho === undefined ? false : flag(s.preEcho),
      low: control(s.low, -1, 1),
      mid: control(s.mid, -1, 1),
      high: control(s.high, -1, 1),
      midHz: control(s.midHz, 200, 5000),
      squash: control(s.squash),
      room: control(s.room),
      width: control(s.width),
    },
  };
}

// Bound shader inputs before they can become CSS colors or GPU uniforms.
function readFinish(raw: unknown): Finish {
  // Only known material slots can reach either renderer.
  const f = fields(raw, [
    'name',
    'grain',
    'body',
    'edge',
    'neck',
    'fretboard',
    'pickguard',
    'hardware',
    'metalness',
    'roughness',
    'clearcoat',
  ]);
  // Each shader color requires exactly three normalized channels.
  const rgb = (v: unknown) => tuple(v, 3) as unknown as RGB;
  return {
    name: label(f.name),
    grain: choice(f.grain, ['flame', 'spruce', 'mahogany', 'ash', 'metallic', 'solid']),
    body: rgb(f.body),
    edge: rgb(f.edge),
    neck: rgb(f.neck),
    fretboard: rgb(f.fretboard),
    pickguard: rgb(f.pickguard),
    hardware: rgb(f.hardware),
    metalness: control(f.metalness),
    roughness: control(f.roughness),
    clearcoat: control(f.clearcoat),
  };
}

// Only absolute web links without control characters or credentials are safe for catalog attribution.
function readSource(raw: unknown): SourceRef {
  // Reject non-web schemes, control chars, userinfo, and ambiguous relative forms.
  const s = fields(raw, ['label', 'url']);
  if (typeof s.label !== 'string' || typeof s.url !== 'string') throw new Error('Source label and URL must be text.');
  if (/[\u0000-\u001f\u007f-\u009f]/.test(s.label) || /[\u0000-\u001f\u007f-\u009f]/.test(s.url))
    throw new Error('Source fields must not contain control characters.');
  const text = label(s.label.trim());
  const url = label(s.url.trim(), 2048);
  if (!text) throw new Error('Source label must not be empty.');
  if (!/^https?:\/\//i.test(url) || /\s/.test(url) || !URL.canParse(url))
    throw new Error('Use an http:// or https:// source URL.');
  const parsed = new URL(url);
  if (parsed.username || parsed.password || url.slice(url.indexOf('://') + 3).split(/[/?#]/)[0]?.includes('@'))
    throw new Error('Source URL must not include credentials.');
  return { label: text, url };
}

// A raw patch contains no audio evidence, so use a zero-duration measurement and preserve its actual controls.
const unmeasured = measureAudio(new Float32Array(), 48000);

// Validate the complete metrics object using the same keys the analyzer emits.
function readMeasurement(raw: unknown): SoundMeasurement {
  // Missing or infinite measurements cannot be silently rehashed as zero.
  const m = fields(raw, Object.keys(unmeasured));
  for (const key of Object.keys(unmeasured)) {
    if (key === 'nearestNote') label(m[key], 16);
    else finite(m[key]);
  }
  if (finite(m.sampleRate) <= 0 || finite(m.durationSecs) < 0) throw new Error('Invalid recording duration or rate.');
  return m as unknown as SoundMeasurement;
}

// Hash the engine configuration and measurement separately so editing attribution leaves audio identity intact.
export function buildDerivation(patch: Patch, m: SoundMeasurement, meta: Partial<ProfileMeta> = {}): SoundProfile {
  // Infer a display model when importing a plain Roadie patch without showroom metadata.
  const family =
    meta.family ??
    (patch.category === 'bass' || patch.category === 'drums' || patch.category === 'guitar'
      ? patch.category
      : 'keyboard');
  const defaults: Record<InstrumentFamily, ShowcaseModel> = {
    guitar: 'singleCut',
    bass: 'bass',
    drums: 'drumKit',
    keyboard: patch.category === 'organ' ? 'organ' : 'stagePiano',
    strings: 'violin',
    trumpet: 'trumpet',
    saxophone: 'saxophone',
    flute: 'flute',
  };
  // Bind local identity to the playable settings so metadata changes update the same entry.
  const configHash = hashConfig(patch),
    metricsHash = hashConfig(m);
  return {
    schema: 'roadie-derivation/v1',
    id: 'profile-' + configHash.slice(7),
    configHash,
    metricsHash,
    patch,
    measurements: m,
    stats: measurementToStats(m),
    matchedRig: matchRigFromMeasurement(m),
    name: meta.name ?? patch.name,
    maker: meta.maker ?? '',
    era: meta.era ?? '',
    family,
    model: meta.model ?? defaults[family],
    finish: meta.finish ?? GUITARS[0]!.finishes[0],
    ...(meta.source !== undefined && { source: readSource(meta.source) }),
  };
}

// Rebuild derived fields rather than trusting uploaded stats, rig labels or identifiers.
function readProfile(raw: unknown): SoundProfile {
  const obj = record(raw);
  // Accept Rust/MCP/lockfile `roadie-derivation/v1` envelopes alongside Web ProfileStudio exports.
  if ('format' in obj) {
    if (obj.format !== 'roadie-derivation/v1') throw new Error('Unsupported profile format.');
    if (!('config' in obj)) throw new Error('Derivation profile is missing its config object.');
    if (obj.configHash !== undefined && obj.configHash !== hashConfig(obj.config))
      throw new Error('Profile configHash mismatch.');
    if (obj.metricsHash !== undefined && ('metrics' in obj) && obj.metricsHash !== hashConfig(obj.metrics))
      throw new Error('Profile metricsHash mismatch.');
    const patch = readPatch(obj.config);
    return buildDerivation(patch, unmeasured, {
      ...(typeof obj.name === 'string' && obj.name.trim() ? { name: label(obj.name.trim()) } : {}),
      ...(obj.source !== undefined && obj.source !== null ? { source: readSource(obj.source) } : {}),
    });
  }
  if (!('schema' in obj)) return buildDerivation(readPatch(raw), unmeasured);
  // Verify the exact supplied JSON before any clamping can conceal a change.
  const p = fields(raw, [
    'schema',
    'id',
    'name',
    'maker',
    'era',
    'family',
    'model',
    'finish',
    'source',
    'patch',
    'configHash',
    'metricsHash',
    'measurements',
    'stats',
    'matchedRig',
  ]);
  if (p.schema !== 'roadie-derivation/v1') throw new Error('Unsupported profile version.');
  if (p.configHash !== undefined && p.configHash !== hashConfig(p.patch))
    throw new Error('Profile configHash mismatch.');
  if (p.metricsHash !== undefined && p.metricsHash !== hashConfig(p.measurements))
    throw new Error('Profile metricsHash mismatch.');
  // Validate display metadata separately because the audio hashes do not cover it.
  const profile = buildDerivation(readPatch(p.patch), readMeasurement(p.measurements), {
    name: label(p.name),
    maker: label(p.maker),
    era: label(p.era),
    family: choice(p.family, PROFILE_FAMILIES),
    model: choice(p.model, SHOWCASE_MODELS),
    finish: readFinish(p.finish),
    ...(p.source !== undefined && { source: readSource(p.source) }),
  });
  for (const key of ['stats', 'matchedRig'] as const) {
    if (p[key] !== undefined && canonicalJson(p[key]) !== canonicalJson(profile[key]))
      throw new Error('Inconsistent profile ' + key);
  }
  return profile;
}

// Enforce the same UTF-8 budget on exports and imports so saved libraries can always be read back.
function bounded(raw: string): string {
  if (raw.length > PROFILE_BYTES || new TextEncoder().encode(raw).length > PROFILE_BYTES)
    throw new Error('Profiles must fit in 512 KB.');
  return raw;
}

// Export only validated data, without accidentally including the original recording.
export function serializeProfile(profile: SoundProfile): string {
  return bounded(canonicalJson(readProfile(structuredClone(profile))));
}

// Accept single profiles, lists, and the versioned sounds wrapper written by SessionCore.
export function parseUploadedProfile(raw: string): SoundProfile[] {
  // JSON accepts exponents which overflow a double, even though it rejects literal Infinity.
  const data: unknown = JSON.parse(bounded(raw), (_, v) => (typeof v === 'number' ? finite(v) : v));
  if (Array.isArray(data)) return data.map(readProfile);
  if ('sounds' in record(data)) {
    // Check the envelope before treating its entries as ordinary patches.
    const bank = fields(data, ['version', 'sounds']);
    if (bank.version !== 1 || !Array.isArray(bank.sounds)) throw new Error('Unsupported sound library.');
    return bank.sounds.map((p) => buildDerivation(readPatch(p), unmeasured));
  }
  return [readProfile(data)];
}

// Treat blocked or damaged local storage as unavailable on startup.
export function loadSavedProfiles(): SoundProfile[] {
  try {
    return parseUploadedProfile(localStorage.getItem(storageKey) ?? '[]');
  } catch {
    return [];
  }
}

// Validate before the atomic setItem, backing up unreadable prior storage once instead of deadlocking.
export function saveProfiles(profiles: SoundProfile[]): boolean {
  try {
    const old = localStorage.getItem(storageKey);
    if (old !== null) {
      try {
        parseUploadedProfile(old);
      } catch {
        // Preserve corrupt data once under a backup key so future saves can recover cleanly.
        const backupKey = storageKey + ':damaged';
        if (localStorage.getItem(backupKey) === null) localStorage.setItem(backupKey, old);
      }
    }
    localStorage.setItem(storageKey, bounded('[' + profiles.map(serializeProfile).join(',') + ']'));
    return true;
  } catch {
    return false;
  }
}

// Decode locally and average channels before measuring so stereo material is treated consistently.
export async function measureAudioFile(file: File): Promise<SoundMeasurement> {
  if (file.size > 12 * 1024 * 1024) throw new Error('Choose an audio file up to 12 MB.');
  if (typeof AudioContext === 'undefined') throw new Error('Audio decoding is unavailable in this browser.');
  // A private context avoids resuming or interrupting the studio's engine.
  const context = new AudioContext({ sampleRate: 48000 });
  try {
    // Retain only the mixed PCM for analysis and never store audio in a derivation.
    const decoded = await context.decodeAudioData(await file.arrayBuffer());
    const mono = new Float32Array(decoded.length);
    for (let channel = 0; channel < decoded.numberOfChannels; channel++) {
      // Scale before adding to avoid increasing the level with the number of channels.
      const samples = decoded.getChannelData(channel);
      for (let i = 0; i < mono.length; i++) mono[i] = mono[i]! + samples[i]! / decoded.numberOfChannels;
    }
    return measureAudio(mono, decoded.sampleRate);
  } finally {
    await context.close();
  }
}

// Stop every microphone track before decoding, including permission grants that arrive after cancellation.
export async function recordMicSample(durationMs = 3000, signal?: AbortSignal): Promise<SoundMeasurement> {
  signal?.throwIfAborted();
  if (!globalThis.navigator?.mediaDevices?.getUserMedia || typeof MediaRecorder === 'undefined')
    throw new Error('Microphone recording is unavailable. Use a secure page or choose a file.');
  // Disable speech processing so the recorder preserves pick transients and level.
  const stream = await navigator.mediaDevices.getUserMedia({
    audio: { echoCancellation: false, autoGainControl: false, noiseSuppression: false },
  });
  // Retain both cleanup handles outside the promise so every failure releases the microphone.
  let timer: ReturnType<typeof setTimeout> | undefined, cancel: (() => void) | undefined;
  let file: File;
  try {
    signal?.throwIfAborted();
    // Wait for the final data event on success, but never depend on a recorder event to cancel.
    const recorder = new MediaRecorder(stream),
      chunks: Blob[] = [];
    await new Promise<void>((resolve, reject) => {
      cancel = () => reject(signal?.reason);
      signal?.addEventListener('abort', cancel, { once: true });
      recorder.ondataavailable = (event) => chunks.push(event.data);
      recorder.onstop = () => resolve();
      recorder.onerror = () => reject(new Error('Microphone recording failed.'));
      recorder.start();
      timer = setTimeout(
        () => {
          try {
            recorder.stop();
          } catch (error) {
            reject(error);
          }
        },
        clamp(durationMs, 1, 30000),
      );
    });
    file = new File(chunks, 'take', { type: recorder.mimeType });
  } finally {
    clearTimeout(timer);
    if (cancel) signal?.removeEventListener('abort', cancel);
    for (const track of stream.getTracks()) track.stop();
  }
  signal?.throwIfAborted();
  return measureAudioFile(file);
}
