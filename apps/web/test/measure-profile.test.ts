import { createHash } from 'node:crypto';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  buildDerivation,
  canonicalJson,
  hashConfig,
  loadSavedProfiles,
  matchRigFromMeasurement,
  measureAudio,
  measureAudioFile,
  measurementToPatch,
  measurementToStats,
  parseUploadedProfile,
  recordMicSample,
  saveProfiles,
  serializeProfile,
  sha256Hex,
} from '../src/core/measureProfile';
import { SessionCore } from '../src/core/session';
import { buildShowcaseModel, MAT, SHOWCASE_MODELS } from '../src/ui/showroom/geometry';
import { GUITARS } from '../src/ui/showroom/guitars';
import { coreModule } from './support/core';

// Mirror rh-lab::profiler_parity_vectors at the PCM boundary, with no generated audio fixtures.
const rate = 48000;
const tone = Float32Array.from({ length: rate }, (_, i) => 0.5 * Math.sin((2 * Math.PI * 440 * i) / rate));
const pluck = Float32Array.from(tone, (_, i) => {
  // All three partials share a 60 dB amplitude drop over 1.5 seconds.
  const t = i / rate,
    a = 2 * Math.PI * 440 * t;
  return (0.5 * Math.sin(a) + 0.25 * Math.sin(2 * a) + 0.125 * Math.sin(5 * a)) * 0.001 ** (t / 1.5);
});
const pure = measureAudio(tone, rate),
  bright = measureAudio(pluck, rate);

// Exercise the actual generated shape, plucked enum and secondary layers accepted by the WASM engine.
const core = new SessionCore(coreModule),
  patches = core.catalog().patches;
const basePatch = patches.find((p) => p.category === 'guitar')!;
const patch = measurementToPatch(bright, { basePatch, matchedRig: true, name: 'Pluck' });
const profile = buildDerivation(patch, bright, {
  model: 'doubleCut',
  finish: GUITARS[1]!.finishes[0],
  source: { label: 'Reference', url: 'https://example.org/sound' },
});

afterEach(() => vi.unstubAllGlobals());

describe('acoustic profiler', () => {
  it('agrees with the half-scale A4 and harmonic decay in rh-lab', () => {
    expect(pure.durationSecs).toBe(1);
    expect(pure.nearestNote).toBe('A4');
    expect(pure.peakDbfs).toBeCloseTo(-6.0206, 3);
    expect(pure.rmsDbfs).toBeCloseTo(-9.0309, 3);
    expect(pure.crestDb).toBeCloseTo(3.0103, 3);
    expect(pure.midDb).toBeCloseTo(pure.rmsDbfs, 3);
    expect(pure.fundamentalHz).toBeCloseTo(440, 1);
    expect(Math.abs(pure.centsOff)).toBeLessThan(0.1);
    expect(pure.centroidHz).toBeCloseTo(440, 2);
    expect(bright.centroidHz).toBeCloseTo(607.619, 2);
    expect(bright.decayT60Secs).toBeCloseTo(1.5, 3);
    expect(bright.harmonicTiltDb).toBeGreaterThan(pure.harmonicTiltDb);
    expect(measurementToStats(bright).brightness).toBeGreaterThan(measurementToStats(pure).brightness);
  });

  it('finds a detuned bass after leading silence and measures linear onset time', () => {
    // A delayed attack must not be mistaken for the rise time itself.
    const bass = Float32Array.from({ length: rate }, (_, i) => {
      // Measure a 100 ms ramp from 10 to 90 percent at a slightly sharp E2.
      const t = Math.max(0, i / rate - 0.22);
      return Math.min(1, t * 10) * Math.sin(2 * Math.PI * 82.40689 * 2 ** (5 / 1200) * t);
    });
    // Compare the detected onset and pitch to the synthesized note.
    const m = measureAudio(bass, rate);
    expect(m.nearestNote).toBe('E2');
    expect(m.centsOff).toBeCloseTo(5, 0);
    expect(m.attackMs).toBeGreaterThan(74);
    expect(m.attackMs).toBeLessThan(86);
    expect(m.lowDb).toBeGreaterThan(m.midDb);
  });

  it('keeps empty, silent, short and non-finite input bounded without mutating samples', () => {
    for (const x of [
      new Float32Array(),
      new Float32Array(100),
      Float32Array.of(NaN, Infinity, -Infinity, 1),
      Float32Array.of(0.1),
    ]) {
      // Compare to a copy so sanitization cannot silently overwrite the input.
      const original = x.slice(),
        m = measureAudio(x, NaN);
      expect(Object.values(m).every((v) => typeof v === 'string' || Number.isFinite(v))).toBe(true);
      expect(Object.values(measurementToStats(m)).every((n) => n >= 0 && n <= 100)).toBe(true);
      expect(x).toEqual(original);
    }
  });

  it('matches clean and aggressive takes to distinct playable studio chains', () => {
    // Change timbre, crest and envelope while holding the PCM reference constant.
    const warm = { ...pure, centroidHz: 350, lowDb: -12, midDb: -20, highDb: -44, decayT60Secs: 4, attackMs: 30 };
    const hot = { ...bright, centroidHz: 3200, lowDb: -35, midDb: -20, highDb: -10, crestDb: 16, attackMs: 1 };
    expect(matchRigFromMeasurement(warm)).toMatchObject({
      amp: 'jazzSolid',
      ampMod: 'stock',
      mic: 'ribbon121',
      comp: 'optical',
      dirt: 'none',
      spaceKind: 'studio',
    });
    expect(matchRigFromMeasurement(hot)).toMatchObject({
      amp: 'britishHigh',
      ampMod: 'hotRod',
      mic: 'blend57121',
      comp: 'fet',
      dirt: 'overdrive',
      spaceKind: 'plate',
    });
    expect(measurementToStats(warm).warmth).toBeGreaterThan(measurementToStats(hot).warmth);
    for (const m of [warm, hot]) {
      // Validate the whole chain in the actual decoder, including matched controls and bypasses.
      const p = measurementToPatch(m, { basePatch, matchedRig: true }),
        rig = matchRigFromMeasurement(m);
      expect(core.sanitize(p).shape).toMatchObject({
        amp: rig.amp,
        ampMod: rig.ampMod,
        cab: rig.cab,
        mic: rig.mic,
        comp: rig.comp,
      });
      expect(p.layers[0]!.voice).toMatchObject({ type: 'plucked', pickup: rig.pickup });
      expect(p.dirt.kind).toBe(rig.dirt);
      expect(p.bypass.amp).toBe(false);
      expect(measurementToPatch(m, { basePatch }).shape.amp).toBe(basePatch.shape.amp);
    }
  });
});

describe('portable derivations', () => {
  it('hashes canonical Unicode, padding boundaries and the NIST abc vector', () => {
    expect(canonicalJson({ z: -0, a: [{ z: 3, a: 'é' }] })).toBe('{"a":[{"a":"é","z":3}],"z":0}');
    expect(canonicalJson({ '2': 1, '10': 2 })).toBe('{"10":2,"2":1}');
    expect(() => canonicalJson({ a: Infinity })).toThrow();
    expect(() => canonicalJson([NaN])).toThrow();
    expect(sha256Hex('abc')).toBe('ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad');
    for (const input of ['', '🎵', 'x'.repeat(55), 'x'.repeat(56), 'x'.repeat(64), canonicalJson(profile)])
      expect(sha256Hex(input)).toBe(createHash('sha256').update(input).digest('hex'));
    expect(profile.configHash).toBe(hashConfig(patch));
    expect(profile.metricsHash).toBe(hashConfig(bright));
  });

  it('round trips derivations and both standalone and banked Roadie patches', () => {
    expect(parseUploadedProfile(serializeProfile(profile))).toEqual([profile]);
    expect(parseUploadedProfile(JSON.stringify([profile, profile]))).toEqual([profile, profile]);
    expect(parseUploadedProfile(JSON.stringify(patch))[0]!.patch).toEqual(patch);
    expect(parseUploadedProfile(JSON.stringify([patch, basePatch])).map((p) => p.patch)).toEqual([patch, basePatch]);
    expect(parseUploadedProfile(JSON.stringify({ version: 1, sounds: [patch] }))[0]!.patch).toEqual(patch);
    for (const p of patches) expect(parseUploadedProfile(JSON.stringify(p))[0]!.patch, p.name).toEqual(p);
  });

  it('clamps controls at the boundary and checks hashes before normalization', () => {
    // Saturating a changed parameter must not restore an otherwise valid digest.
    const altered = { ...patch, shape: { ...patch.shape, gate: -200, midHz: 99999 }, gainDb: 100 };
    expect(parseUploadedProfile(JSON.stringify(altered))[0]!.patch).toMatchObject({
      shape: { gate: 0, midHz: 5000 },
      gainDb: 24,
    });
    expect(() => parseUploadedProfile(JSON.stringify({ ...profile, patch: altered }))).toThrow(/configHash/);
    expect(() => parseUploadedProfile(JSON.stringify({ ...profile, measurements: pure }))).toThrow(/metricsHash/);
    expect(() => parseUploadedProfile(JSON.stringify({ ...profile, configHash: 'sha256:bad' }))).toThrow(/configHash/);
  });

  it('rejects oversized, non-finite, malformed, unsafe and unknown inputs', () => {
    for (const raw of [
      ' '.repeat(512 * 1024 + 1),
      '["' + 'é'.repeat(262144) + '"]',
      'NaN',
      'Infinity',
      '{"a":1e999}',
      'null',
      '[{}]',
    ])
      expect(() => parseUploadedProfile(raw)).toThrow();
    for (const url of [
      'javascript:alert(1)',
      'data:text/html,test',
      'file:///private',
      '//example.org',
      'https://',
      'https://user:pass@example.com',
      '\nhttps://example.com\r\n',
    ])
      expect(() => parseUploadedProfile(JSON.stringify({ ...profile, source: { label: 'Bad', url } }))).toThrow();
    expect(() =>
      parseUploadedProfile(JSON.stringify({ ...profile, source: { label: '   ', url: 'https://example.com' } })),
    ).toThrow();
    expect(() =>
      parseUploadedProfile(JSON.stringify({ ...profile, source: { label: 'Bad\nTitle', url: 'https://example.com' } })),
    ).toThrow();
    for (const bad of [
      { ...profile, model: 'missing' },
      { ...profile, family: 'kazoo' },
      { ...profile, matchedRig: { ...profile.matchedRig, amp: 'nope' } },
      { ...profile, finish: { ...profile.finish, grain: 'bad' } },
      { ...patch, category: 'bad' },
      { ...patch, macros: [0] },
      { ...patch, dirt: { ...patch.dirt, kind: 'bad' } },
      { ...patch, layers: [{ ...patch.layers[0], voice: { ...patch.layers[0]!.voice, pickup: 'bad' } }] },
      ...['amp', 'ampMod', 'cab', 'mic', 'comp', 'echoKind', 'spaceKind'].map((key) => ({
        ...patch,
        shape: { ...patch.shape, [key]: 'bad' },
      })),
    ])
      expect(() => parseUploadedProfile(JSON.stringify(bad))).toThrow();
  });

  it('accepts Rust/MCP format roadie-derivation/v1 envelopes and rejects bad format or hash', () => {
    const rustEnvelope = {
      format: 'roadie-derivation/v1',
      id: patch.id,
      name: patch.name,
      category: patch.category,
      configHash: hashConfig(patch),
      config: patch,
      source: { label: 'Studio Reference', url: 'https://example.com/ref' },
    };
    const [parsed] = parseUploadedProfile(JSON.stringify(rustEnvelope));
    expect(parsed!.patch).toEqual(patch);
    expect(parsed!.configHash).toBe(rustEnvelope.configHash);
    expect(parsed!.source).toEqual(rustEnvelope.source);
    expect(() => parseUploadedProfile(JSON.stringify({ ...rustEnvelope, format: 'bad/v9' }))).toThrow();
    expect(() => parseUploadedProfile(JSON.stringify({ ...rustEnvelope, configHash: 'sha256:bad' }))).toThrow();
  });

  it('keeps the old library intact on quota failure and backs up corrupt storage before recovering', () => {
    // A simulated quota error must leave a valid export recoverable.
    const store = new Map<string, string>();
    const setItem = vi.fn((key: string, value: string) => {
      store.set(key, value);
    });
    vi.stubGlobal('localStorage', { getItem: (key: string) => store.get(key) ?? null, setItem });
    expect(saveProfiles([profile])).toBe(true);
    expect(loadSavedProfiles()).toEqual([profile]);
    setItem.mockImplementationOnce(() => {
      throw new DOMException('full', 'QuotaExceededError');
    });
    expect(saveProfiles([])).toBe(false);
    expect(loadSavedProfiles()).toEqual([profile]);
    store.set('roadie:profiles:v1', '{');
    expect(loadSavedProfiles()).toEqual([]);
    expect(saveProfiles([profile])).toBe(true);
    expect(store.get('roadie:profiles:v1:damaged')).toBe('{');
    expect(loadSavedProfiles()).toEqual([profile]);
  });
});

describe('browser capture', () => {
  it('enforces the byte cap before opening a decoder and downmixes stereo locally', async () => {
    // Right-channel silence halves the amplitude of the mono tone.
    const close = vi.fn(),
      decodeAudioData = vi.fn(async () => ({
        length: tone.length,
        sampleRate: rate,
        numberOfChannels: 2,
        getChannelData: (i: number) => (i ? new Float32Array(tone.length) : tone),
      }));
    vi.stubGlobal(
      'AudioContext',
      class {
        close = close;
        decodeAudioData = decodeAudioData;
      },
    );
    await expect(measureAudioFile({ size: 12 * 1024 * 1024 + 1 } as File)).rejects.toThrow(/12 MB/);
    expect(decodeAudioData).not.toHaveBeenCalled();
    // Inspect the decoded mono level and verify the private audio context was closed.
    const m = await measureAudioFile(new File(['fake'], 'tone.wav'));
    expect(m.peakDbfs).toBeCloseTo(-12.0412, 3);
    expect(close).toHaveBeenCalledOnce();
  });

  it('stops microphone tracks on cancellation, late permission, recorder errors and successful capture', async () => {
    // Avoid real hardware while exercising the recorder's asynchronous stop and error paths.
    const stop = vi.fn(),
      stream = { getTracks: () => [{ stop }] };
    vi.stubGlobal('navigator', { mediaDevices: { getUserMedia: async () => stream } });
    vi.stubGlobal(
      'MediaRecorder',
      class {
        state = 'recording';
        onstop = () => {};
        start() {}
        stop() {
          this.onstop();
        }
      },
    );
    for (const late of [false, true]) {
      // Cancel on either side of the permission promise.
      const signal = new AbortController(),
        recording = recordMicSample(3000, signal.signal);
      if (!late) await Promise.resolve();
      signal.abort();
      await expect(recording).rejects.toMatchObject({ name: 'AbortError' });
    }
    expect(stop).toHaveBeenCalledTimes(2);
    vi.stubGlobal(
      'AudioContext',
      class {
        async decodeAudioData() {
          return { length: tone.length, sampleRate: rate, numberOfChannels: 1, getChannelData: () => tone };
        }
        async close() {}
      },
    );
    await expect(recordMicSample(1)).resolves.toMatchObject({ nearestNote: 'A4' });
    // A failed stop must still close the tracks even when the recorder emits no final event.
    vi.stubGlobal(
      'MediaRecorder',
      class {
        start() {}
        stop() {
          throw new Error('stop failed');
        }
      },
    );
    await expect(recordMicSample(1)).rejects.toThrow('stop failed');
    vi.stubGlobal(
      'MediaRecorder',
      class {
        constructor() {
          throw new Error('unavailable');
        }
      },
    );
    await expect(recordMicSample()).rejects.toThrow('unavailable');
    expect(stop).toHaveBeenCalledTimes(5);
  });
});

describe('showroom families', () => {
  it('builds twenty-nine distinct non-guitar indexed meshes with complete finite attributes', () => {
    // Check the exact non-guitar set independently from the ten legacy silhouettes.
    const models = SHOWCASE_MODELS.filter((model) => !GUITARS.some((g) => g.id === model));
    expect(models).toEqual([
      'bass',
      'violin',
      'viola',
      'cello',
      'uprightBass',
      'flute',
      'vibraphone',
      'drumKit',
      'grandPiano',
      'stagePiano',
      'organ',
      'synth',
      'trumpet',
      'saxophone',
      'ampHead',
      'cabCombo',
      'cab2x12',
      'cabStack',
      'cab8x10',
      'tapeMachine',
      'studioMic',
      'dynamicMic',
      'ribbonMic',
      'micPair',
      'roomMic',
      'mutedTrumpet',
      'drumMachine',
      'signalDirect',
      'pedalFx',
    ]);
    // Compare full extents and topology to catch duplicate placeholder meshes.
    const bounds = new Set<string>(),
      counts = new Set<number>(),
      materials = new Set<number>(Object.values(MAT));
    for (const model of models) {
      // Every attribute shares one vertex index, even on the tubes and inner bell walls.
      const m = buildShowcaseModel(model),
        n = m.materials.length;
      expect(m.positions).toHaveLength(3 * n);
      expect(m.normals).toHaveLength(3 * n);
      expect(m.uvs).toHaveLength(2 * n);
      expect(m.indices.length).toBeGreaterThan(3000);
      expect(m.indices.length % 3).toBe(0);
      expect(m.indices.every((i) => i < n)).toBe(true);
      expect(m.positions.every(Number.isFinite) && m.uvs.every(Number.isFinite)).toBe(true);
      expect(m.materials.every((value) => materials.has(value))).toBe(true);
      // Accumulate bounds and the maximum unit-normal error in a single pass.
      const extrema = [Infinity, Infinity, Infinity, -Infinity, -Infinity, -Infinity];
      let error = 0;
      for (let i = 0; i < m.positions.length; i += 3) {
        error = Math.max(error, Math.abs(1 - Math.hypot(m.normals[i]!, m.normals[i + 1]!, m.normals[i + 2]!)));
        for (let j = 0; j < 3; j++) {
          extrema[j] = Math.min(extrema[j]!, m.positions[i + j]!);
          extrema[j + 3] = Math.max(extrema[j + 3]!, m.positions[i + j]!);
        }
      }
      expect(error, model).toBeLessThan(0.00001);
      expect([0, 1, 2].every((i) => extrema[i + 3]! > extrema[i]!)).toBe(true);
      if (model === 'bass') expect(m.strings).toHaveLength(5);
      if (['violin', 'viola', 'cello', 'uprightBass'].includes(model)) expect(m.strings, model).toHaveLength(4);
      counts.add(n);
      bounds.add(extrema.map((n) => n.toFixed(2)).join());
    }
    // The three smaller viols are one plan in three proportions, and a mute is all that tells one trumpet from the other.
    expect(counts.size).toBeGreaterThanOrEqual(27);
    expect(bounds.size).toBe(29);
  });
});
