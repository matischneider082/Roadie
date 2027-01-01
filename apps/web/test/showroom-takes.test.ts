import { afterEach, describe, expect, it, vi } from 'vitest';
import { measureAudio, parseUploadedProfile, buildDerivation } from '../src/core/measureProfile';
import { SessionCore } from '../src/core/session';
import { measuredSound, whyUnreadable } from '../src/ui/showroom/profiles';
import { NoteCatcher, recordNote, whyNoTake, type TakeStage } from '../src/ui/showroom/takes';
import { coreModule } from './support/core';

const RATE = 48_000;
const BLOCK = 1024;
const session = new SessionCore(coreModule);
const { patches } = session.catalog();

/** The same grains each time, so that a failure can be looked at again. */
function noise(seconds: number, level: number): Float32Array<ArrayBuffer> {
  let seed = 7;
  return Float32Array.from({ length: Math.round(seconds * RATE) }, () => {
    seed = (seed * 16807) % 2147483647;
    return (seed / 2147483647 - 0.5) * 2 * level;
  });
}
const hum = (seconds: number, level: number) =>
  Float32Array.from({ length: Math.round(seconds * RATE) }, (_, i) => level * Math.sin((2 * Math.PI * 50 * i) / RATE));
/** An open low E that dies away. */
const pluck = (seconds: number, level = 0.4) =>
  Float32Array.from({ length: Math.round(seconds * RATE) }, (_, i) => {
    const t = i / RATE;
    const a = 2 * Math.PI * 82.4069 * t;
    return level * Math.min(1, t / 0.003) * 0.001 ** (t / 2.4) * (Math.sin(a) + 0.5 * Math.sin(2 * a) + 0.2 * Math.sin(3 * a));
  });
function join(...parts: Float32Array[]): Float32Array<ArrayBuffer> {
  const whole = new Float32Array(parts.reduce((sum, { length }) => sum + length, 0));
  let at = 0;
  for (const part of parts) {
    whole.set(part, at);
    at += part.length;
  }
  return whole;
}
/** One upon the other, as in a room. */
const over = (room: Float32Array, sound: Float32Array, at: number) =>
  Float32Array.from(room, (sample, i) => sample + (sound[i - Math.round(at * RATE)] ?? 0));

function listen(catcher: NoteCatcher, sound: Float32Array): Float32Array | null {
  for (let at = 0; at + BLOCK <= sound.length; at += BLOCK) {
    const take = catcher.hear(sound.subarray(at, at + BLOCK));
    if (take) return take;
  }
  return null;
}

describe('a take for the profiler', () => {
  it('begins with the note, however late that comes, and has all of its attack', () => {
    const take = listen(new NoteCatcher(RATE), over(noise(9, 0.001), pluck(4), 4.2))!;
    expect(take.length / RATE).toBeGreaterThan(3);
    expect(take.length / RATE).toBeLessThan(3.1);
    const begins = take.findIndex((sample) => Math.abs(sample) > 0.05) / RATE;
    // What is kept before it, and at most two blocks.
    expect(begins).toBeGreaterThan(0.01);
    expect(begins).toBeLessThan(0.03 + (2 * BLOCK) / RATE + 0.02);
    const measured = measureAudio(take, RATE);
    expect(measured.nearestNote).toBe('E2');
    expect(measured.decayT60Secs).toBeCloseTo(2.4, 1);
  });

  it('takes neither the hum of an amp for a note, nor the button that was pressed', () => {
    const catcher = new NoteCatcher(RATE);
    const press = over(noise(0.4, 0.001), pluck(0.04, 0.3), 0.02);
    expect(listen(catcher, press)).toBeNull();
    expect(catcher.begun).toBe(false);
    const buzzing = new NoteCatcher(RATE);
    expect(listen(buzzing, hum(8, 0.02))).toBeNull();
    expect(buzzing.begun).toBe(false);
    expect(listen(buzzing, over(hum(5, 0.02), pluck(4), 0.5))).not.toBeNull();
  });

  // Some microphones send nothing at all for a moment, and some browsers cut out what they take for silence.
  it('is not misled by a microphone that wakes up slowly, and hears the first note after a dead silence', () => {
    const waking = new NoteCatcher(RATE);
    listen(waking, join(new Float32Array(0.25 * RATE), noise(3, 0.01)));
    expect(waking.begun).toBe(false);
    expect(listen(new NoteCatcher(RATE), join(new Float32Array(2 * RATE), pluck(4)))).not.toBeNull();
  });

  // "Play one note now" would otherwise be a promise that the first note finds broken.
  it('is ready as soon as it would catch a note, and not before', () => {
    const rooms = [noise(5, 0.001), new Float32Array(5 * RATE), join(new Float32Array(0.25 * RATE), noise(4.75, 0.01))];
    for (const room of rooms) {
      const catcher = new NoteCatcher(RATE);
      let at = 0;
      while (!catcher.isReady && at < RATE) catcher.hear(room.subarray(at, (at += BLOCK)));
      expect(at / RATE).toBeGreaterThan(0.1);
      expect(at / RATE).toBeLessThan(0.6);
      expect(listen(catcher, over(room.subarray(at), pluck(4), 0))).not.toBeNull();
    }
  });

  it('counts the seconds that are left, and gives up when nobody plays', () => {
    const catcher = new NoteCatcher(RATE);
    listen(catcher, noise(1, 0.001));
    expect(catcher.left).toBeCloseTo(3, 1);
    listen(catcher, pluck(1));
    expect(catcher.begun).toBe(true);
    expect(catcher.left).toBeCloseTo(2, 1);
    expect(catcher.gaveUp).toBe(false);

    const alone = new NoteCatcher(RATE);
    listen(alone, noise(14, 0.001));
    expect(alone.gaveUp).toBe(false);
    listen(alone, noise(2, 0.001));
    expect(alone.gaveUp).toBe(true);
    expect(alone.isMute).toBe(false);
    const dead = new NoteCatcher(RATE);
    listen(dead, new Float32Array(2 * RATE));
    expect(dead.isMute).toBe(true);
  });
});

describe('the microphone of the profiler', () => {
  afterEach(() => vi.unstubAllGlobals());

  /** A browser with a microphone that hears what it is told. */
  function browser() {
    const stopped = vi.fn();
    const closed = vi.fn(async () => {});
    const stream = { getTracks: () => [{ stop: stopped }], getAudioTracks: () => [{ addEventListener: () => {} }] };
    let allow!: () => void;
    let refuse!: (error: unknown) => void;
    let port: { onmessage: ((event: { data: Float32Array }) => void) | null } = { onmessage: null };
    vi.stubGlobal('navigator', {
      mediaDevices: { getUserMedia: () => new Promise((resolve, reject) => { allow = () => resolve(stream); refuse = reject; }) },
    });
    vi.stubGlobal('AudioContext', class {
      sampleRate = RATE;
      state = 'running';
      destination = {};
      audioWorklet = { addModule: async () => {} };
      resume = async () => {};
      close = closed;
      createMediaStreamSource = () => ({ connect: (node: unknown) => node });
    });
    const node = { connect: (next: unknown) => next };
    vi.stubGlobal('AudioWorkletNode', class { port = (port = { onmessage: null }); connect = node.connect; });
    vi.stubGlobal('GainNode', class { connect = node.connect; });
    return {
      stopped,
      closed,
      allow: () => allow(),
      refuse: (error: unknown) => refuse(error),
      hears: async (sound: Float32Array) => {
        await vi.waitFor(() => expect(port.onmessage).not.toBeNull());
        for (let at = 0; at + BLOCK <= sound.length; at += BLOCK) port.onmessage?.({ data: sound.slice(at, at + BLOCK) });
      },
    };
  }

  it('says to play only when it can hear, and then how long it still listens', async () => {
    const { allow, hears, stopped, closed } = browser();
    const stages: TakeStage[] = [];
    const take = recordNote(new AbortController().signal, (stage) => stages.push(stage));
    await Promise.resolve();
    expect(stages).toEqual(['asking']);
    allow();
    // It is still waking up.
    await hears(new Float32Array(0.2 * RATE));
    expect(stages).toEqual(['asking']);
    await hears(over(noise(6, 0.001), pluck(4), 1));
    await expect(take).resolves.toMatchObject({ nearestNote: 'E2' });
    expect(stages).toEqual(['asking', 'listening', 3, 2, 1]);
    expect(stopped).toHaveBeenCalledOnce();
    expect(closed).toHaveBeenCalledOnce();
  });

  it('gives the microphone back when it is cancelled, even if it was allowed only afterwards', async () => {
    const { allow, stopped, closed } = browser();
    const press = new AbortController();
    const take = recordNote(press.signal, () => {});
    press.abort();
    allow();
    await expect(take).rejects.toMatchObject({ name: 'AbortError' });
    expect(stopped).toHaveBeenCalledOnce();
    expect(closed).toHaveBeenCalledOnce();
  });

  it('says in plain words what went wrong and what helps', async () => {
    const said = async (after: (here: ReturnType<typeof browser>) => unknown): Promise<string> => {
      const here = browser();
      const take = recordNote(new AbortController().signal, () => {}).then(() => 'it worked', whyNoTake);
      await after(here);
      return take;
    };
    expect(await said(({ refuse }) => refuse(new DOMException('Requested device not found', 'NotFoundError')))).toMatch(
      /^No microphone was found\. Plug one in/,
    );
    expect(await said(({ refuse }) => refuse(new DOMException('Permission denied', 'NotAllowedError')))).toMatch(/allow the microphone/);
    expect(await said(({ refuse }) => refuse(new DOMException('Could not start audio source', 'NotReadableError')))).toMatch(
      /Another program may be using it/,
    );
    expect(await said(({ allow, hears }) => (allow(), hears(noise(16, 0.001))))).toMatch(/^Roadie heard no note\. /);
    expect(await said(({ allow, hears }) => (allow(), hears(new Float32Array(16 * RATE))))).toMatch(/completely silent/);
    vi.stubGlobal('navigator', {});
    expect(await recordNote(new AbortController().signal, () => {}).then(() => '', whyNoTake)).toMatch(/secure pages/);
  });
});

describe('a measured sound', () => {
  const heard = measureAudio(pluck(3), RATE);

  // It used to keep the second voice and the pedals of whatever the armed track had.
  it('is a guitar or a bass and nothing else', () => {
    for (const family of ['guitar', 'bass'] as const) {
      const sound = measuredSound(heard, { name: 'My tone', family, matched: true }, patches);
      expect(sound.layers).toHaveLength(1);
      expect(sound.layers[0]!.voice.type).toBe('plucked');
      expect(sound).toMatchObject({ category: family, name: 'My tone', motion: 'none' });
      expect(session.sanitize(sound).shape).toMatchObject({ amp: sound.shape.amp, cab: sound.shape.cab, mic: sound.shape.mic });
    }
  });

  it('has another amp when the suggested one is left out', () => {
    const [with_, without] = [true, false].map((matched) => measuredSound(heard, { name: 'A', family: 'guitar', matched }, patches));
    expect(with_!.shape.amp).not.toBe(without!.shape.amp);
    expect(with_!.layers).toEqual(without!.layers);
  });
});

describe('a file that Roadie cannot use', () => {
  const heard = measureAudio(pluck(3), RATE);
  const profile = buildDerivation(measuredSound(heard, { name: 'My tone', family: 'guitar', matched: true }, patches), heard);
  const whyNot = (text: string): string => {
    try {
      parseUploadedProfile(text);
    } catch (reason) {
      return whyUnreadable(reason, 'profile');
    }
    return 'it worked';
  };

  it('is answered with what it needs instead of the words of the machine', () => {
    expect(whyNot(JSON.stringify(profile))).toBe('it worked');
    for (const other of ['hello', '{"hello":1}', '[1]', '{"schema":"roadie-derivation/v1"}', '{"format":"roadie-derivation/v1"}']) {
      expect(whyNot(other), other).toBe('This file is not a Roadie profile. Choose one that ends in .rhprofile.json or .rhsound.json.');
    }
    const louder = { ...profile, patch: { ...profile.patch, gainDb: 3 } };
    expect(whyNot(JSON.stringify(louder))).toMatch(/^This profile was changed after Roadie saved it/);
    expect(whyNot(JSON.stringify({ ...profile, stats: { ...profile.stats, output: 1 } }))).toMatch(/^This profile was changed/);
    expect(whyNot(JSON.stringify({ ...profile, schema: 'roadie-derivation/v9' }))).toMatch(/newer Roadie/);
    expect(whyNot(' '.repeat(600 * 1024))).toMatch(/too large/);
    expect(whyUnreadable(new DOMException('Unable to decode audio data', 'EncodingError'), 'recording')).toBe(
      'Roadie cannot read this file. Choose a WAV, MP3, FLAC, M4A or OGG.',
    );
  });
});
