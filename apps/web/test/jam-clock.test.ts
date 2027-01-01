/** Clocks, positions and staying together, without a browser. */
import { describe, expect, test } from 'vitest';
import { HostClock } from '../src/core/jam/clock';
import { Follower } from '../src/core/jam/follower';
import type { JamTransport } from '../src/core/jam/messages';
import { advance, beatsLeft, ticksBetween, ticksPerMs, type Tempo } from '../src/core/jam/position';
import { SpeakerClock } from '../src/core/jam/speaker';
import type { MovingPosition, ToEngine } from '../src/core/protocol';

/** The same numbers in every run. */
function dice(seed: number): () => number {
  let state = seed;
  return () => {
    state = (Math.imul(state, 1_664_525) + 1_013_904_223) >>> 0;
    return state / 2 ** 32;
  };
}
/** Mostly quick, sometimes held up: what Wi-Fi does. */
const wifi = (random: () => number) => (least: number, jitter: number) =>
  least + jitter * random() ** 3 + (random() < 0.05 ? jitter * 10 : 0);

describe('the clock of the host', () => {
  test('is known within a few milliseconds over an uneven connection', () => {
    const random = dice(5);
    const way = wifi(random);
    const clock = new HostClock();
    const ahead = -987_654;
    let worst = 0;
    for (let at = 1000; at < 200_000; at += clock.nextPing) {
      const there = way(20, 15);
      const back = way(20, 15);
      const hostReceived = at + there + ahead;
      expect(clock.add({ sent: at, hostReceived, hostSent: hostReceived + 0.2, received: at + there + 0.2 + back })).toBe(true);
      if (at > 5000) worst = Math.max(worst, Math.abs(clock.toHost(at) - at - ahead));
    }
    expect(worst).toBeLessThan(3);
    expect(clock.delay).toBeGreaterThan(19);
    expect(clock.delay).toBeLessThan(30);
  });

  test('is still known when the two run at different speeds', () => {
    const clock = new HostClock();
    const host = (at: number) => at * 1.0001 + 50;
    for (let at = 0; at < 300_000; at += 2000) {
      clock.add({ sent: at, hostReceived: host(at + 10), hostSent: host(at + 10), received: at + 20 });
    }
    expect(Math.abs(clock.toHost(302_000) - host(302_000))).toBeLessThan(0.5);
  });

  test('is found again after a computer has slept', () => {
    const clock = new HostClock();
    const ping = (at: number, ahead: number) =>
      clock.add({ sent: at, hostReceived: at + 10 + ahead, hostSent: at + 10 + ahead, received: at + 20 });
    for (let at = 0; at < 20_000; at += 1000) ping(at, 500);
    // This computer's clock stood still for an hour.
    ping(21_000, 3_600_500);
    ping(21_120, 3_600_500);
    expect(clock.toHost(22_000)).toBeCloseTo(3_622_500, 0);
  });

  test('takes a slow first answer for what it is, and keeps the quick ones', () => {
    const clock = new HostClock();
    for (let i = 0; i < 15; i++) {
      const at = i * 1000;
      clock.add({ sent: at, hostReceived: at, hostSent: at, received: at + (i % 5 === 0 ? 100 : 40) });
    }
    expect(clock.jitter).toBe(60);
    expect(clock.delay).toBe(20);
  });

  test('does not believe impossible answers', () => {
    const clock = new HostClock();
    expect(clock.add({ sent: 100, hostReceived: 0, hostSent: 0, received: 90 })).toBe(false);
    expect(clock.add({ sent: 100, hostReceived: 9, hostSent: 5, received: 120 })).toBe(false);
    expect(clock.add({ sent: 0, hostReceived: 0, hostSent: 0, received: 60_000 })).toBe(false);
    expect(clock.add({ sent: 0, hostReceived: NaN, hostSent: 0, received: 10 })).toBe(false);
    expect(clock.known).toBe(false);
  });
});

const LOOP: Tempo = { bpm: 120, cycle: { on: true, start: 3840, end: 3840 + 7680 }, timeSig: { num: 4, den: 4 } };

describe('positions', () => {
  test('go round the cycle in both directions', () => {
    expect(advance(3840, 500, LOOP)).toBe(4800);
    expect(advance(3840, 4000, LOOP)).toBe(3840);
    expect(advance(3840, 4000 * 25 + 500, LOOP)).toBe(4800);
    expect(advance(3840, -500, LOOP)).toBe(3840 + 6720);
    expect(advance(20_000, 1000, LOOP)).toBe(21_920);
    expect(advance(100, -5000, { ...LOOP, cycle: { ...LOOP.cycle, on: false } })).toBe(0);
  });
  test('are apart by the short way round', () => {
    expect(ticksBetween(3850, 3840 + 7670, LOOP)).toBe(-20);
    expect(ticksBetween(3840 + 7670, 3850, LOOP)).toBe(20);
    expect(ticksBetween(3840, 4800, LOOP)).toBe(960);
  });
});

describe('the beats before a recording', () => {
  // As `count_in_shows_the_beats_left_and_keeps_the_song_grid` in crates/rh-engine: a beat lasts half a second.
  const threeFour: Tempo = { ...LOOP, timeSig: { num: 3, den: 4 } };
  const shown = (start: number, bars: number, tempo: Tempo, moments: number[]) => moments.map((ms) => beatsLeft(start, ms, bars, tempo));

  test('are counted down to one, which stays until the recording has begun', () => {
    expect(shown(0, 1, threeFour, [0, 499, 501, 999, 1001, 1499])).toEqual([3, 3, 2, 2, 1, 1]);
    // The news of the start may be late, and a clock may be a little off.
    expect(shown(0, 1, threeFour, [-20, 1700])).toEqual([3, 1]);
    expect(shown(0, 2, threeFour, [0, 2999])).toEqual([6, 1]);
  });
  test('fall on the beats of the song, wherever it starts from', () => {
    expect(shown(960 + 480, 1, threeFour, [0, 249, 251, 749, 751, 1249, 1251, 1499])).toEqual([3, 3, 3, 3, 2, 2, 1, 1]);
  });
  test('are eighths where the song counts in eighths', () => {
    expect(shown(0, 1, { ...LOOP, timeSig: { num: 6, den: 8 } }, [0, 251, 1251, 1499])).toEqual([6, 5, 1, 1]);
  });
});

/** An engine that only knows where it is, behind a speaker, on a computer with a quartz of its own. */
class PretendEngine {
  context = 0;
  playing = false;
  jumps: { at: number; from: number; to: number }[] = [];
  #tick = 0;
  #pending: MovingPosition | null = null;
  #lean = { by: 0, until: 0 };

  constructor(
    readonly tempo: Tempo,
    readonly ports: { late: () => number },
  ) {}
  send(message: ToEngine): void {
    if (typeof message === 'number') return;
    if (message.type === 'follow') setTimeoutLike(this, () => (this.#pending = message.moving));
    if (message.type === 'lean') setTimeoutLike(this, () => (this.#lean = message));
    if (message.type === 'standStill') {
      this.playing = false;
      this.#pending = null;
      this.#tick = message.tick;
    }
  }
  queue: { at: number; act: () => void }[] = [];
  /** One block of sound. */
  block(ms: number): void {
    for (const { act } of this.queue.filter(({ at }) => at <= this.context)) act();
    this.queue = this.queue.filter(({ at }) => at > this.context);
    if (this.#pending) {
      const { tick, at, ticksPerSecond } = this.#pending;
      const to = advance(tick, ((this.context - at) * ticksPerSecond) / ticksPerMs(this.tempo.bpm), this.tempo);
      this.jumps.push({ at: this.context, from: this.#tick, to });
      this.#tick = to;
      this.playing = true;
      this.#pending = null;
    }
    const by = this.context < this.#lean.until ? this.#lean.by : 0;
    if (this.playing) this.#tick = advance(this.#tick, ms * (1 + by), this.tempo);
    this.context += ms / 1000;
  }
  get tick(): number {
    return this.#tick;
  }
}
const setTimeoutLike = (engine: PretendEngine, act: () => void) =>
  engine.queue.push({ at: engine.context + engine.ports.late() / 1000, act });

/** Two computers for a while. `quartz` is how much faster this one's sound runs than its clock. */
function together(options: { secs: number; quartz?: number; tempo?: Tempo; hiccupAt?: number; hiccup?: number; seed?: number }) {
  const { secs, quartz = 0, tempo = LOOP, hiccupAt, hiccup = 200, seed = 1 } = options;
  const random = dice(seed);
  const way = wifi(random);
  const clock = new HostClock();
  const speaker = new SpeakerClock();
  const engine = new PretendEngine(tempo, { late: () => 3 + random() * 10 });
  const follower = new Follower({ clock, speaker, bpm: () => tempo.bpm, send: (message) => engine.send(message) });
  const AHEAD = 40_000;
  const LATENCY = 23;
  const transport: JamTransport = {
    state: 'playing', at: AHEAD, tick: tempo.cycle.start, tempo: tempo.bpm, timeSig: tempo.timeSig, cycle: tempo.cycle, run: 1,
  };
  const hostAt = (now: number) => advance(transport.tick, now, tempo);
  follower.hostSays(transport);
  let now = 0;
  let nextPing = 0;
  let sinceStatus = 0;
  const errors: { now: number; ms: number }[] = [];
  const BLOCK = 128 / 48;
  while (now < secs * 1000) {
    engine.block(BLOCK);
    now += BLOCK / (1 + quartz);
    if (hiccupAt !== undefined && now > hiccupAt && now < hiccupAt + hiccup) {
      // The computer is busy: time passes and no sound is made.
      now += 5;
    }
    if (now >= nextPing) {
      const [there, back] = [way(15, 10), way(15, 10)];
      clock.add({ sent: now - there - back, hostReceived: now - back + AHEAD, hostSent: now - back + AHEAD, received: now });
      nextPing = now + clock.nextPing;
    }
    if (++sinceStatus < 6) continue;
    sinceStatus = 0;
    // Readings of the speaker's position wobble by some milliseconds.
    speaker.read({ context: engine.context - LATENCY / 1000 + (random() - 0.5) * 0.006, now });
    follower.engineAt({ state: engine.playing ? 'playing' : 'stopped', tick: engine.tick }, engine.context, now);
    const heard = now + LATENCY;
    if (engine.playing) errors.push({ now, ms: ticksBetween(engine.tick, hostAt(heard), tempo) / ticksPerMs(tempo.bpm) });
  }
  const worstAfter = (ms: number) => Math.max(...errors.filter((e) => e.now > ms).map((e) => Math.abs(e.ms)));
  return { errors, worstAfter, jumps: engine.jumps, engine, follower };
}

describe('following the host', () => {
  test('starts in step within a second and stays there', () => {
    const { worstAfter, errors } = together({ secs: 60 });
    expect(errors[0]!.now).toBeLessThan(200);
    expect(worstAfter(3500)).toBeLessThan(12);
  });

  test.each([
    ['faster', 1e-4, LOOP],
    ['slower', -1e-4, { ...LOOP, cycle: { on: false, start: 0, end: 3840 } }],
  ])('a %s quartz is made up for without a single jump', (_, quartz, tempo) => {
    const { worstAfter, jumps } = together({ secs: 400, quartz, tempo });
    expect(worstAfter(3500)).toBeLessThan(8);
    expect(jumps.filter(({ at }) => at > 5)).toEqual([]);
  });

  test('a short hiccup of the computer is made good within seconds, a long one at once', () => {
    const worst = ({ errors }: ReturnType<typeof together>, after: number) =>
      Math.max(...errors.filter((e) => e.now > after).map((e) => Math.abs(e.ms)));
    const short = together({ secs: 25, hiccupAt: 10_000, hiccup: 60 });
    expect(worst(short, 10_000)).toBeGreaterThan(25);
    expect(worst(short, 18_000)).toBeLessThan(8);
    expect(short.jumps.filter(({ at }) => at > 5)).toEqual([]);
    const long = together({ secs: 20, hiccupAt: 10_000, hiccup: 200 });
    expect(worst(long, 10_000)).toBeGreaterThan(80);
    expect(worst(long, 11_000)).toBeLessThan(8);
  });

  test('stops with the host', () => {
    const { follower, engine } = together({ secs: 5 });
    follower.hostSays({ ...follower.transport!, state: 'stopped', tick: 960, run: 2 });
    follower.engineAt({ state: 'playing', tick: 5000 }, engine.context, 5000);
    for (let i = 0; i < 100; i++) engine.block(3);
    expect(engine.playing).toBe(false);
    expect(engine.tick).toBe(960);
  });

  test('for as long as sound takes to the ear, the song from before a stop is still heard', () => {
    const { follower } = together({ secs: 1 });
    const before = follower.transport!;
    const after = { ...before, state: 'stopped', tick: 960, run: before.run + 1 } as const;
    // A reminder of where the song is does not count.
    follower.hostSays({ ...before, tick: before.tick + 1 }, 4000);
    expect(follower.heardIn(3990, 23)).toBe(follower.transport);
    const moving = follower.transport!;
    follower.hostSays(after, 5000);
    for (const moment of [4990, 5022]) expect(follower.heardIn(moment, 23)).toBe(moving);
    expect(follower.heardIn(5023, 23)).toBe(after);
    expect(follower.positionAt(5010, moving)).toBeGreaterThan(960);
  });
});

test('the way of the sound to the ear is taken from the middle reading, and found anew after a change', () => {
  const speaker = new SpeakerClock();
  expect(speaker.heardAt(1)).toBeNull();
  const random = dice(3);
  let now = 0;
  const listen = (latency: number, times: number) => {
    for (let i = 0; i < times; i++, now += 16) {
      const wobble = random() < 0.1 ? 0.02 : 0.001 * random();
      speaker.read({ context: now / 1000 - latency + wobble, now });
    }
    return speaker.heardAt(now / 1000)! - now;
  };
  expect(listen(0.02, 60)).toBeCloseTo(20, -0.5);
  // Bluetooth headphones.
  expect(Math.abs(listen(0.18, 12) - 180)).toBeLessThan(3);
  // The page is busy at times and hears about a block of sound late.
  for (const late of [3, 1, 40, 2, 90]) speaker.played(now / 1000, now + late);
  expect(Math.abs(speaker.latency! - 180)).toBeLessThan(4);
  speaker.read(null);
  expect(speaker.heardAt(1)).toBeNull();
  expect(speaker.latency).toBeNull();
});
