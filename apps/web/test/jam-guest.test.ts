/** A guest in somebody else's song: the whole browser side against a pretend host. */
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import type { GuestStudio } from '../src/core/jam/guest';
import { HeldGuestNotes } from '../src/core/jam/playing';
import { advance } from '../src/core/jam/position';
import type { EngineCmd } from '../src/core/model';
import { PageStorage } from '../src/core/siteData';
import { heldKeys } from '../src/core/status';
import { Studio } from '../src/core/studio';
import { LATENCY_SECS, openBrowser, PretendHost, SECRET, TICKET } from './jam-host';
import { FakeContext, FakeInput, FakeMidi, settle } from './support/browser';

// A second of song is a lot of work for a busy computer.
vi.setConfig({ testTimeout: 30_000, hookTimeout: 30_000 });

let studio: Studio;
let host: PretendHost;
let browser: ReturnType<typeof openBrowser>;
const link = `#join=${SECRET}`;
const jam = () => studio.jam!;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'setInterval', 'clearInterval', 'performance'] });
  for (const how of ['error', 'warn'] as const) vi.spyOn(console, how).mockImplementation(() => {});
});
afterEach(async () => {
  await studio?.dispose();
  studio = undefined as unknown as Studio;
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

/** Time goes by for everybody: timers, the network and, 8 ms at a time, the sound. Returns the loudest sample. */
async function pass(ms: number): Promise<number> {
  let peak = 0;
  for (let i = 0; i < ms / 8; i++) {
    vi.advanceTimersByTime(8);
    const context = FakeContext.all.at(-1);
    if (context?.state === 'running') peak = Math.max(peak, await context.render(0.008));
    else await settle(1);
  }
  return peak;
}

/** Loading an engine takes real time, whatever the pretend clock says. */
async function engineLoaded(): Promise<void> {
  const latest = Date.now() + 15_000;
  while (studio.audio.state === 'starting' && Date.now() < latest) await settle(5);
}

async function open(hash = link, options: Parameters<typeof openBrowser>[1] = {}): Promise<void> {
  browser = openBrowser(hash, options);
  host ??= new PretendHost();
  studio = await Studio.create();
}
async function joined(options: Parameters<typeof openBrowser>[1] = {}, prepare?: () => void): Promise<void> {
  browser = openBrowser(link, options);
  host = new PretendHost();
  prepare?.();
  studio = await Studio.create();
  jam().join('Ana');
  await engineLoaded();
  await pass(400);
  expect(jam().state).toBe('joined');
}
const mine = () => studio.view.project.tracks.find((track) => track.id === jam().me!.track)!;
const hostTick = (ahead = 0) => {
  const { tick, at, tempo: bpm, cycle, timeSig, state } = host.transport;
  return state === 'playing' ? advance(tick, host.now() + ahead - at, { bpm, cycle, timeSig }) : tick;
};

describe('joining', () => {
  test('a long name is not cut in the middle of an emoji', async () => {
    host = undefined as unknown as PretendHost;
    await open();
    jam().join(`Ana ${'🎸'.repeat(30)}`);
    await pass(100);
    expect(host.of('hello')[0]!.name).toBe(`Ana ${'🎸'.repeat(20)}`);
    jam().leave();
    await open(`${link}&from=${'%F0%9F%8E%B8'.repeat(30)}`);
    expect(jam().host).toBe('🎸'.repeat(24));
  });

  test('a name, the host\'s yes, and the song is there', async () => {
    host = undefined as unknown as PretendHost;
    openBrowser(link);
    host = new PretendHost();
    host.welcoming = false;
    await open();
    expect(jam()).toMatchObject({ state: 'naming', me: null, message: null });
    expect(browser.location.hash).toBe('');
    expect(JSON.stringify(browser.history.replaceState.mock.calls)).not.toContain(SECRET);

    // Installing the browser again took the pretend sockets with it.
    host = new PretendHost();
    host.welcoming = false;
    jam().join('  Ana\u202e\n ');
    expect(jam().state).toBe('waiting');
    await settle(5);
    await pass(60);
    expect(host.of('hello')).toHaveLength(1);
    expect(host.of('hello')[0]).toMatchObject({ protocol: 1, secret: SECRET, name: 'Ana', ticket: null, makesSound: true });
    expect(jam()).toMatchObject({ state: 'waiting', host: 'Mira' });

    host.letIn();
    await engineLoaded();
    await pass(100);
    expect(jam()).toMatchObject({ state: 'joined', rights: 'play', mode: 'rightAway', sound: 'here' });
    expect(jam().players.map(({ name }) => name)).toEqual(['Mira', 'Ana']);
    expect(studio.view.project).toEqual(host.project);
    expect(studio.view.armed).toBe(host.me.track);
    expect(studio.audio.state).toBe('running');
    await pass(400);
    expect(jam().delay).toBe(5);
  });

  test('the secret is nowhere to be found, and the ticket only in this tab', async () => {
    await joined();
    const { sessionStorage, localStorage } = globalThis;
    expect(sessionStorage.getItem('roadie.jam-ticket')).toContain(TICKET);
    expect(JSON.stringify(browser.location)).not.toContain(SECRET);
    const kept = ['roadie.jam-ticket', 'roadie.port', 'roadie.tuner'].map((key) => `${sessionStorage.getItem(key)}${localStorage.getItem(key)}`);
    expect(kept.join()).not.toContain(SECRET);
  });

  test('a link that was cut short says so', async () => {
    await open('#join=0123');
    expect(jam()).toMatchObject({ state: 'refused', canAsk: false, message: expect.stringContaining('the whole link') });
    jam().join('Ana');
    expect(jam().state).toBe('refused');
  });

  test('the page of a session without a secret is not taken for one\'s own app', async () => {
    browser = openBrowser('');
    const core = globalThis.fetch;
    const asked: unknown[] = [];
    vi.stubGlobal('fetch', async (url: string, options?: RequestInit) => {
      if (url !== '/jam') return core(url);
      asked.push(options?.method);
      return new Response(null, { status: 426 });
    });
    studio = await Studio.create();
    expect(asked).toEqual(['HEAD']);
    expect(jam()).toMatchObject({ state: 'refused', message: expect.stringContaining('the whole link') });
  });

  test('a host who cannot be reached is tried a few times', async () => {
    await open();
    host = new PretendHost();
    host.reachable = false;
    jam().join('Ana');
    await settle(5);
    for (let i = 0; i < 40; i++) vi.advanceTimersByTime(1000);
    expect(host.lines).toBe(5);
    expect(jam()).toMatchObject({ state: 'refused', message: expect.stringContaining('cannot be reached') });
    host.reachable = true;
    jam().join('Ana');
    await pass(200);
    expect(jam().state).toBe('joined');
  });

  test('not now is an answer, and asking again is possible', async () => {
    await open();
    host = new PretendHost();
    host.welcoming = false;
    jam().join('Ana');
    await pass(60);
    host.say({ type: 'closed', why: 'notNow', text: 'Mira cannot let you in right now.', comeBack: false });
    await pass(60);
    expect(jam()).toMatchObject({ state: 'refused', message: 'Mira cannot let you in right now.' });
    host.welcoming = true;
    jam().join('Ana');
    await pass(100);
    expect(jam().state).toBe('joined');
  });
});

/**
 * The secret of the link is worth a place in somebody's session. Between opening the link and the host's yes this tab
 * keeps it, or a reload would lose it. Nothing else ever does.
 */
describe('a page that is reloaded before the host has said yes', () => {
  let tab: PageStorage;
  let browserKeeps: PageStorage;
  const secretIn = (storage: Storage) =>
    Array.from({ length: storage.length }, (_, i) => storage.key(i)!).filter((key) => `${key}${storage.getItem(key)}`.includes(SECRET));

  /** A page in this tab, which remembers what the one before has left there. */
  const page = async (hash = '') => {
    await studio?.dispose();
    browser = openBrowser(hash);
    vi.stubGlobal('sessionStorage', tab);
    vi.stubGlobal('localStorage', browserKeeps);
    host = new PretendHost();
    host.welcoming = false;
    studio = await Studio.create();
  };
  beforeEach(() => {
    tab = new PageStorage();
    browserKeeps = new PageStorage();
  });

  test('has the form again, with the host and the name in it', async () => {
    await page(`${link}&from=Mira`);
    jam().draft!('An');
    jam().draft!('Ana', { controller: true });
    await page();
    expect(jam()).toMatchObject({ state: 'naming', host: 'Mira', name: 'Ana', controller: true, canAsk: true, message: null });
    await pass(100);
    // Nobody is asked before Join.
    expect(host.lines).toBe(0);
    jam().join('Ana');
    await pass(60);
    expect(host.of('hello')[0]).toMatchObject({ secret: SECRET, name: 'Ana', controller: true });
  });

  test.each([[false], [true]])('knocks again by itself when it was waiting (as a controller: %s)', async (controller) => {
    await page(link);
    jam().join('Ana', { controller });
    await pass(60);
    expect(jam()).toMatchObject({ state: 'waiting', host: 'Mira' });
    await page();
    expect(jam()).toMatchObject({ state: 'waiting', host: 'Mira', name: 'Ana', controller });
    await pass(60);
    expect(host.of('hello')).toHaveLength(1);
    expect(host.of('hello')[0]).toMatchObject({ secret: SECRET, name: 'Ana', ticket: null, makesSound: !controller });
    expect(host.of('hello')[0]!.controller ?? false).toBe(controller);
    if (controller) host.me = { ...host.me, rights: 'control', track: null, makesSound: false };
    host.letIn();
    await pass(60);
    expect(jam().state).toBe('joined');
  });

  test('does not knock by itself long afterwards, as when a browser opens yesterday\'s tabs again', async () => {
    await page(link);
    jam().join('Ana');
    await pass(60);
    const later = Date.now() + 6 * 60_000;
    vi.spyOn(Date, 'now').mockImplementation(() => later);
    await page();
    await pass(60);
    expect(jam()).toMatchObject({ state: 'naming', name: 'Ana', host: 'Mira' });
    expect(host.lines).toBe(0);
  });

  test.each([
    ['taking the question back', () => jam().leave()],
    ['a no', () => host.say({ type: 'closed', why: 'notNow', text: 'The host says not now.', comeBack: false })],
    ['a full session', () => host.say({ type: 'closed', why: 'full', text: 'The session is full.', comeBack: false })],
  ])('has the form again after %s, and asks nobody', async (_, turnAway) => {
    await page(link);
    jam().join('Ana');
    await pass(60);
    turnAway();
    await pass(60);
    await page();
    await pass(60);
    expect(jam()).toMatchObject({ state: 'naming', name: 'Ana', host: 'Mira', canAsk: true });
    expect(host.lines).toBe(0);
  });

  test.each([
    ['otherVersion', { type: 'closed', why: 'otherVersion', text: 'This page belongs to another version of Roadie. Reload it.', comeBack: false }],
    ['misbehaved', { type: 'closed', why: 'misbehaved', text: 'This page sent something the session does not understand. Reload it.', comeBack: false }],
    ['mismatch', 'nonsense'],
  ])('goes on where it was when a reload is what the page asked for (%s)', async (why, said) => {
    await page(link);
    jam().join('Ana');
    await pass(60);
    host.say(said);
    await pass(60);
    expect(jam()).toMatchObject({ state: 'refused', why });
    await page();
    await pass(60);
    expect(host.of('hello')[0]).toMatchObject({ secret: SECRET, name: 'Ana' });
    expect(jam().state).toBe('waiting');
  });

  test.each([
    ['otherVersion', { type: 'closed', why: 'otherVersion', text: 'This page belongs to another version of Roadie. Reload it.', comeBack: false }],
    ['misbehaved', { type: 'closed', why: 'misbehaved', text: 'This page sent something the session does not understand. Reload it.', comeBack: false }],
  ])('and so does one that was in already (%s)', async (why, said) => {
    await page(link);
    jam().join('Ana');
    await pass(60);
    host.letIn();
    await pass(60);
    host.say(said);
    await pass(60);
    expect(jam()).toMatchObject({ state: 'ended', why });
    await page();
    expect(jam()).toMatchObject({ state: 'reconnecting', name: 'Ana', host: 'Mira' });
    await pass(60);
    expect(host.of('hello')[0]).toMatchObject({ secret: '', ticket: TICKET });
    expect(jam().state).toBe('joined');
  });

  test('knows whether it still has the link, for saying how to come back', async () => {
    await page(link);
    expect(jam().hasLink).toBe(true);
    jam().join('Ana');
    await pass(60);
    host.letIn();
    await pass(60);
    expect(jam()).toMatchObject({ state: 'joined', hasLink: true });
    await page();
    await pass(60);
    // It came back with nothing but the ticket.
    expect(jam()).toMatchObject({ state: 'joined', hasLink: false });
    jam().leave();
    expect(jam()).toMatchObject({ state: 'ended', why: 'left', hasLink: false, canAsk: false });
  });

  test('another link in the same tab takes the place of the first one, and of the ticket', async () => {
    const other = 'cd'.repeat(16);
    await page(link);
    jam().join('Ana');
    await pass(60);
    host.letIn();
    await pass(60);
    browser.location.hash = `#join=${other}&from=Sam`;
    window.dispatchEvent(new Event('hashchange'));
    await page();
    expect(jam()).toMatchObject({ state: 'naming', host: 'Sam', name: 'Ana' });
    // Only a part of a link says nothing about where to go, but it was meant to be another one.
    await page('#join=0123');
    expect(jam()).toMatchObject({ state: 'refused', why: 'noSecret' });
    expect(tab.length).toBe(0);
  });

  test.each<[string, () => void, string]>([
    ['the guest is let in', () => host.letIn(), 'joined'],
    ['the guest leaves', () => (host.letIn(), setTimeout(() => jam().leave(), 50)), 'ended'],
    ['the session is over', () => host.say({ type: 'closed', why: 'sessionEnded', text: 'Over.', comeBack: false }), 'refused'],
    ['the link is no longer good', () => host.say({ type: 'closed', why: 'wrongLink', text: 'This link does not work any more.', comeBack: false }), 'refused'],
    ['the host has taken the guest out', () => (host.letIn(), host.say({ type: 'closed', why: 'removed', text: 'Out.', comeBack: false })), 'ended'],
  ])('the secret is kept in this tab only, and no longer than until %s', async (_, happen, state) => {
    const said: unknown[][] = [];
    for (const how of ['log', 'info', 'debug', 'warn', 'error'] as const) {
      vi.spyOn(console, how).mockImplementation((...words: unknown[]) => void said.push(words));
    }
    // The session's own copy of the browser's storage is one of these as well.
    const written: PageStorage[] = [];
    const keep = PageStorage.prototype.setItem;
    vi.spyOn(PageStorage.prototype, 'setItem').mockImplementation(function (this: PageStorage, key, value) {
      if (`${key}${value}`.includes(SECRET)) written.push(this);
      keep.call(this, key, value);
    });
    const addresses: string[] = [];
    const nowhereElse = () => {
      addresses.push(JSON.stringify(browser.location), JSON.stringify(browser.history.replaceState.mock.calls));
      expect(addresses.join()).not.toContain(SECRET);
      expect(said.flat().map((word) => (word instanceof Error ? `${word.message}${word.stack}` : JSON.stringify(word))).join()).not.toContain(SECRET);
      expect(secretIn(browserKeeps)).toEqual([]);
      expect(secretIn(globalThis.localStorage)).toEqual([]);
      expect(new Set(written)).toEqual(new Set([tab]));
    };

    await page(`${link}&from=Mira`);
    expect(secretIn(tab)).toHaveLength(1);
    nowhereElse();
    // Whatever goes wrong on the way is said without it.
    host.reachable = false;
    jam().join('Ana');
    await pass(400);
    expect(secretIn(tab)).toHaveLength(1);
    nowhereElse();
    await page();
    await pass(60);
    expect(jam().state).toBe('waiting');
    expect(secretIn(tab)).toHaveLength(1);
    nowhereElse();

    happen();
    await pass(200);
    expect(jam().state).toBe(state);
    expect(secretIn(tab)).toEqual([]);
    nowhereElse();
    // Typing another name after the end does not bring it back, and neither does the next page.
    jam().draft?.('Anna');
    expect(secretIn(tab)).toEqual([]);
    await page();
    await pass(60);
    expect(secretIn(tab)).toEqual([]);
    nowhereElse();
  });
});

describe('at the door while the connection comes and goes', () => {
  const again = "Trying to reach Mira's computer again.";
  /** Nobody has answered the question yet. */
  const waiting = async () => {
    await open();
    host = new PretendHost();
    host.welcoming = false;
    jam().join('Ana');
    await pass(60);
    expect(jam()).toMatchObject({ state: 'waiting', message: null, host: 'Mira' });
  };
  /** Timers only: nothing is heard here, and a minute of sound would take a while. */
  const later = async (secs: number) => {
    for (let i = 0; i < secs * 4; i++) {
      vi.advanceTimersByTime(250);
      await settle(1);
    }
  };
  /** Between two attempts: 8 s and up to a quarter more, by chance, and a moment for the answer. */
  const LONGEST_PAUSE = 11;
  const lookAgain = () => browser.page.dispatchEvent(new Event('visibilitychange'));

  test('a broken line is said and made again, and the host is asked again', async () => {
    await waiting();
    host.reachable = false;
    host.line!.cut();
    expect(jam()).toMatchObject({ state: 'waiting', message: again });
    // The host may be deciding about them at this moment, so it is tried for longer than the first time.
    await later(30);
    expect(jam()).toMatchObject({ state: 'waiting', message: again });
    host.reachable = true;
    await later(LONGEST_PAUSE);
    expect(jam()).toMatchObject({ state: 'waiting', message: null });
    expect(host.of('hello').at(-1)).toMatchObject({ secret: SECRET, name: 'Ana' });
    host.letIn();
    await pass(60);
    expect(jam()).toMatchObject({ state: 'joined', message: null });
  });

  test('but not for ever', async () => {
    await waiting();
    host.reachable = false;
    host.line!.cut();
    await later(80);
    expect(jam()).toMatchObject({ state: 'refused', why: 'unreachable' });
  });

  test('a line that died without a word is noticed', async () => {
    await waiting();
    const { answer } = host;
    host.answer = () => {};
    await later(30);
    expect(jam()).toMatchObject({ state: 'waiting', message: again });
    host.answer = answer;
    await later(20);
    expect(jam()).toMatchObject({ state: 'waiting', message: null });
  });

  test('and at once when somebody comes back to the page, as from the chat with the host', async () => {
    await waiting();
    const { answer } = host;
    await later(20);
    host.answer = () => {};
    lookAgain();
    await later(8);
    expect(jam().message).toBe(again);
    // Between two attempts it does not wait for the next one.
    host.answer = answer;
    host.reachable = false;
    await later(20);
    host.reachable = true;
    const { lines } = host;
    lookAgain();
    await pass(60);
    expect(host.lines).toBe(lines + 1);
    expect(jam()).toMatchObject({ state: 'waiting', message: null });
  });

  test('a line that never opens is given up, however often somebody looks at the page', async () => {
    await open();
    host = new PretendHost();
    const opened = vi.fn();
    // Nobody at this address, not even to say no. Browsers wait for minutes.
    vi.stubGlobal('WebSocket', class {
      readyState = 0;
      constructor() {
        opened();
      }
      close() {}
    });
    jam().join('Ana');
    await later(1);
    lookAgain();
    await later(11);
    expect(jam()).toMatchObject({ state: 'waiting', message: "Trying to reach the host's computer again." });
    await later(60);
    expect(opened).toHaveBeenCalledTimes(5);
    expect(jam()).toMatchObject({ state: 'refused', why: 'unreachable' });
  });

  test('a host whose computer still sees the old line at the door is asked until it has let go of it', async () => {
    await waiting();
    const { answer } = host;
    const crowd = { type: 'closed', why: 'full', text: 'Too many people are at the door. Try again in a minute.', comeBack: false };
    host.answer = (message) => (message.type === 'hello' ? host.say(crowd) : answer.call(host, message));
    host.line!.cut();
    await later(25);
    expect(jam()).toMatchObject({ state: 'waiting', message: again });
    host.answer = answer;
    await later(LONGEST_PAUSE);
    expect(jam()).toMatchObject({ state: 'waiting', message: null });
    // Whoever has just been told that the question has arrived hears it when there is no room.
    host.say(crowd);
    await pass(60);
    expect(jam()).toMatchObject({ state: 'refused', why: 'full' });
  });

  test('"Try now" does not wait for the next attempt, neither here nor on the way back', async () => {
    await waiting();
    host.reachable = false;
    host.line!.cut();
    await later(20);
    host.reachable = true;
    const { lines } = host;
    jam().join('Ana');
    await pass(60);
    expect(host.lines).toBe(lines + 1);
    expect(jam()).toMatchObject({ state: 'waiting', message: null });
    // While the line is good there is nothing to try.
    jam().join('Ana');
    await pass(60);
    expect(host.lines).toBe(lines + 1);

    host.letIn();
    await pass(60);
    host.reachable = false;
    host.line!.cut();
    await later(40);
    host.reachable = true;
    const before = host.lines;
    jam().join('Ana');
    await pass(100);
    expect(host.lines).toBe(before + 1);
    expect(jam().state).toBe('joined');
  });

  test('what another window has taken over can be taken back, but only from this page', async () => {
    await joined();
    host.say({ type: 'closed', why: 'movedElsewhere', text: 'You are in this session in another window now.', comeBack: false });
    await pass(60);
    expect(jam()).toMatchObject({ state: 'ended', why: 'movedElsewhere', canAsk: true });
    expect(sessionStorage.getItem('roadie.jam-ticket')).toBeNull();
    expect(sessionStorage.getItem('roadie.jam-invitation')).toBeNull();
    const { lines } = host;
    await later(30);
    expect(host.lines).toBe(lines);
    host.welcoming = false;
    jam().join('Ana');
    await pass(100);
    // With the ticket, so that nobody is asked.
    expect(host.of('hello').at(-1)).toMatchObject({ ticket: TICKET });
    expect(jam().state).toBe('joined');
    expect(sessionStorage.getItem('roadie.jam-ticket')).toContain(TICKET);
  });
});

describe('sound', () => {
  test('own notes sound at once, and go to the host with the place where they were heard', async () => {
    await joined();
    studio.touchOn(1, 60, 100, 0);
    await settle(3);
    expect(await pass(16)).toBeGreaterThanOrEqual(0);
    expect(await pass(200)).toBeGreaterThan(0.01);
    studio.touchOff(1);
    await pass(50);
    const [first] = host.of('notes');
    expect(first).toMatchObject({ track: host.me.track, notes: [{ tick: 0, ev: { type: 'on', key: 60, vel: 100 } }] });
    expect(host.of('notes').flatMap(({ notes }) => notes).at(-1)!.ev.type).toBe('off');
  });

  test('the playhead is where the host\'s is, over an uneven connection', async () => {
    await joined({}, () => {
      let turn = 0;
      host.delay = () => [22, 35, 21, 60, 24][turn++ % 5]!;
    });
    await pass(1500);
    host.play(960);
    await pass(2500);
    expect(studio.status.state).toBe('playing');
    // The status is about sound that is heard a little later.
    const { bpm } = { bpm: host.project.tempo };
    const perMs = (bpm * 960) / 60_000;
    for (let i = 0; i < 20; i++) {
      await pass(64);
      const heard = hostTick(LATENCY_SECS * 1000);
      expect(Math.abs(studio.status.tick - heard) / perMs).toBeLessThan(25);
      expect(Math.abs(studio.playheadTick() - heard) / perMs).toBeLessThan(40);
    }
    studio.touchOn(1, 60, 100, 0);
    await pass(24);
    const { tick } = host.of('notes').at(-1)!.notes[0]!;
    expect(Math.abs(tick - hostTick(-24)) / perMs).toBeLessThan(25);
  });

  test('every note says which run of the song it was heard in', async () => {
    await joined();
    host.play(0);
    await pass(800);
    const { run } = host.transport;
    let finger = 0;
    /** Play a note now, and see what the host is told about it. */
    const strike = async (wait: number) => {
      const before = host.of('notes').length;
      studio.touchOn(++finger, 60, 100, 0);
      await pass(wait);
      const message = host.of('notes').slice(before).find(({ notes }) => notes.some(({ ev }) => ev.type === 'on'))!;
      return { run: message.run, tick: message.notes.find(({ ev }) => ev.type === 'on')!.tick };
    };
    expect(await strike(24)).toMatchObject({ run });
    // The host has stopped, and the guest cannot know yet. The news arrives while the note is under way.
    const there = hostTick();
    host.stop(0);
    const perMs = (host.project.tempo * 960) / 60_000;
    const late = await strike(24);
    expect(late.run).toBe(run);
    expect(Math.abs(late.tick - there) / perMs).toBeLessThan(25);
    await pass(100);
    expect(await strike(24)).toEqual({ run: run + 1, tick: 0 });
  });

  test('a browser that is wrong about when its sound is heard changes nothing', async () => {
    // WebKit on Linux adds the age of the sound to the time, so that it lies further and further in the future.
    await joined({}, () => {
      Object.assign(FakeContext.prototype, {
        getOutputTimestamp(this: FakeContext) {
          return { contextTime: Math.max(1e-9, this.currentTime - LATENCY_SECS), performanceTime: performance.now() + this.currentTime * 1000 };
        },
      });
    });
    await pass(2000);
    host.play(0);
    await pass(800);
    studio.touchOn(1, 60, 100, 0);
    await pass(24);
    const { run, notes } = host.of('notes').at(-1)!;
    expect(run).toBe(host.transport.run);
    const perMs = (host.project.tempo * 960) / 60_000;
    expect(Math.abs(notes[0]!.tick - hostTick(-24)) / perMs).toBeLessThan(25);
  });

  test('stopping and starting again follows', async () => {
    await joined();
    host.play(0);
    await pass(800);
    host.stop(0);
    await pass(100);
    expect(studio.status).toMatchObject({ state: 'stopped', tick: 0 });
    host.play(3840);
    await pass(300);
    expect(studio.status.state).toBe('playing');
    expect(studio.status.tick).toBeGreaterThan(3840);
  });

  test.each([[false], [true]])('the beats before a recording are counted down here as well (without sound of its own: %s)', async (silent) => {
    await joined({ silent });
    await pass(600);
    const beat = 60_000 / host.project.tempo;
    const say = (change: Partial<typeof host.transport>) => {
      host.transport = { ...host.transport, ...change };
      host.say({ type: 'transport', transport: host.transport });
    };
    say({ state: 'countIn', at: host.now() });
    const seen: number[] = [];
    // One bar of four, looked at in the middle of every beat.
    for (let i = 0; i < 4; i++) {
      await pass(i === 0 ? beat / 2 : beat);
      expect(studio.status.state).toBe('countIn');
      seen.push(studio.status.countIn);
      // Another tempo in the middle of it does not begin it again.
      if (i === 1) say({ at: host.now(), tempo: host.project.tempo + 1 });
    }
    expect(seen).toEqual([4, 3, 2, 1]);
    say({ state: 'recording', at: host.now(), run: host.transport.run + 1 });
    await pass(60);
    expect(studio.status).toMatchObject({ state: 'recording', countIn: 0 });
    say({ state: 'countIn', at: host.now() });
    await pass(60);
    expect(studio.status.countIn).toBe(4);
    // Nothing is left of it when the session is over.
    jam().leave();
    expect(studio.status).toMatchObject({ state: 'stopped', countIn: 0 });
  });

  test('a small distance is closed by playing a trace faster, without a jump', async () => {
    await joined();
    host.play(0);
    await pass(3600);
    const perMs = (host.project.tempo * 960) / 60_000;
    // The host's sound card has run ahead by 24 ms, which no guest should hear about.
    host.transport = { ...host.transport, tick: 24 * perMs };
    host.say({ type: 'transport', transport: host.transport });
    const behind = () => (hostTick(LATENCY_SECS * 1000) - studio.status.tick) / perMs;
    await pass(24);
    expect(behind()).toBeGreaterThan(15);
    let steepest = 0;
    for (let i = 0; i < 100; i++) {
      const before = studio.status.tick;
      await pass(48);
      steepest = Math.max(steepest, studio.status.tick - before);
    }
    expect(Math.abs(behind())).toBeLessThan(8);
    // One status of 16 ms more or less may fall into 48 ms; a jump of 24 ms on top would show.
    expect(steepest / perMs).toBeLessThan(48 + 17);
    // And the tempo is what it was.
    const [tick, now] = [studio.status.tick, performance.now()];
    await pass(960);
    expect((studio.status.tick - tick) / perMs / (performance.now() - now)).toBeCloseTo(1, 1.5);
  });

  test('changes of the host arrive in the engine and on the screen, and untouched parts stay the same', async () => {
    await joined();
    const { tracks } = studio.view.project;
    host.do({ type: 'setTempo', bpm: 131 });
    host.do({ type: 'setMix', track: tracks[0]!.id, mix: { volume: 0.1, pan: 0, mute: false, solo: false } });
    await pass(50);
    expect(studio.view.project).toEqual(host.project);
    expect(studio.view.project.tracks[1]).toBe(tracks[1]);
    expect(studio.view).toMatchObject({ canUndo: true, undoLabel: host.session.view.undoLabel });
    host.do({ type: 'addTrack', preset: studio.catalog.patches[3]!.id });
    await pass(50);
    expect(studio.view.project).toEqual(host.project);
    expect(host.lines).toBe(1);
    // The meters of the engine know the new track.
    expect(studio.status.tracks.filter(({ id }) => id !== 0)).toHaveLength(host.project.tracks.length);
  });

  test('others are heard, and fall silent when they are gone', async () => {
    await joined();
    const ev = { type: 'on', note: 7, key: 48, vel: 110, string: 0 };
    host.say({ type: 'notes', player: 3, track: host.project.tracks[0]!.id, later: false, notes: [{ tick: 0, ev }] });
    expect(await pass(250)).toBeGreaterThan(0.003);
    host.say({ type: 'silence', player: 3 });
    await pass(1500);
    expect(await pass(100)).toBeLessThan(0.003);
    expect(host.lines).toBe(1);
  });

  /** Trigger AudioHost.#checkUnderruns() and pause the new engine in `starting` until released. */
  async function restartForUnderruns(
    options: { holdAt?: 'addModule' | 'ready'; capture?: (commands: EngineCmd[]) => void } = {},
  ): Promise<() => Promise<void>> {
    const { holdAt = 'addModule', capture } = options;
    const first = FakeContext.last;
    // Wait past AudioHost's 3 s warm-up window, then record 2 bad seconds.
    await pass(3200);
    first.playbackStats.underrunEvents = 1;
    await pass(1000);
    first.playbackStats.underrunEvents = 2;
    await pass(1000);

    let release!: () => void;
    const hold = new Promise<void>((resolve) => (release = resolve));
    const OriginalContext = globalThis.AudioContext;
    const OriginalNode = globalThis.AudioWorkletNode;
    vi.stubGlobal(
      'AudioContext',
      class extends FakeContext {
        constructor(opts: { latencyHint: number }) {
          super(opts);
          if (holdAt === 'addModule') {
            const addModule = this.audioWorklet.addModule;
            this.audioWorklet.addModule = async () => {
              await addModule();
              await hold;
            };
          }
        }
      },
    );

    if (holdAt === 'ready' || capture) {
      const decoder = new TextDecoder();
      vi.stubGlobal(
        'AudioWorkletNode',
        class extends (OriginalNode as unknown as new (...args: unknown[]) => { port: MessagePort }) {
          constructor(...args: unknown[]) {
            super(...args);
            const real = this.port;
            if (capture) {
              const post = real.postMessage.bind(real) as (message: unknown, transfer?: Transferable[]) => void;
              real.postMessage = ((message: unknown, transfer?: Transferable[]) => {
                if (
                  message &&
                  typeof message === 'object' &&
                  'type' in message &&
                  message.type === 'foreignCommands' &&
                  'json' in message
                ) {
                  capture(JSON.parse(decoder.decode(message.json as Uint8Array)) as EngineCmd[]);
                }
                if (transfer) post(message, transfer);
                else post(message);
              }) as MessagePort['postMessage'];
            }
            if (holdAt === 'ready') {
              let handler: ((event: MessageEvent) => void) | null = null;
              Object.defineProperty(real, 'onmessage', {
                configurable: true,
                get: () => handler,
                set: (fn: ((event: MessageEvent) => void) | null) => {
                  handler =
                    fn &&
                    ((event: MessageEvent) => {
                      const data = event.data as { type?: string };
                      if (data?.type === 'ready') void hold.then(() => fn(event));
                      else fn(event);
                    });
                },
              });
            }
          }
        },
      );
    }

    // Third bad second steps latency up, closes the old context and starts opening the next.
    first.playbackStats.underrunEvents = 3;
    await pass(1000);
    expect(FakeContext.all.length).toBeGreaterThan(1);
    expect(FakeContext.last).not.toBe(first);
    expect(FakeContext.last.hint).toBe(0.02);
    expect(studio.audio.state).toBe('starting');

    return async () => {
      release();
      await engineLoaded();
      vi.stubGlobal('AudioContext', OriginalContext);
      vi.stubGlobal('AudioWorkletNode', OriginalNode);
    };
  }

  test('a host note sent while the engine restarts for underruns still sounds, and stops on note-off', async () => {
    await joined();
    const finish = await restartForUnderruns();
    const track = host.project.tracks[0]!.id;
    host.say({
      type: 'notes',
      player: 1,
      track,
      later: false,
      notes: [{ tick: 0, ev: { type: 'on', note: 11, key: 60, vel: 110, string: 0 } }],
    });
    await pass(50);
    expect(studio.audio.state).toBe('starting');
    await finish();
    expect(await pass(250)).toBeGreaterThan(0.003);
    host.say({ type: 'notes', player: 1, track, later: false, notes: [{ tick: 0, ev: { type: 'off', note: 11 } }] });
    await pass(1500);
    expect(await pass(100)).toBeLessThan(0.003);
  });

  test('remote notes ended or silenced during a restart stay silent after it', async () => {
    await joined();
    const finish = await restartForUnderruns();
    const track = host.project.tracks[0]!.id;
    host.say({
      type: 'notes',
      player: 1,
      track,
      later: false,
      notes: [
        { tick: 0, ev: { type: 'on', note: 12, key: 60, vel: 110, string: 0 } },
        { tick: 0, ev: { type: 'off', note: 12 } },
      ],
    });
    host.say({
      type: 'notes',
      player: 3,
      track,
      later: false,
      notes: [{ tick: 0, ev: { type: 'on', note: 13, key: 48, vel: 110, string: 0 } }],
    });
    host.say({ type: 'silence', player: 3 });
    await pass(50);
    expect(studio.audio.state).toBe('starting');
    await finish();
    expect(await pass(250)).toBeLessThan(0.003);
  });

  test('held remote note bend and expression survive a restart between live and ready', async () => {
    await joined();
    const captured: EngineCmd[] = [];
    const finish = await restartForUnderruns({ holdAt: 'ready', capture: (cmds) => captured.push(...cmds) });
    const track = host.project.tracks[0]!.id;
    host.say({
      type: 'notes',
      player: 1,
      track,
      later: false,
      notes: [
        { tick: 0, ev: { type: 'on', note: 14, key: 60, vel: 100, string: 1 } },
        { tick: 0, ev: { type: 'bend', note: 14, semis: 2 } },
        { tick: 0, ev: { type: 'expr', note: 14, value: 0.7 } },
      ],
    });
    await pass(50);
    expect(studio.audio.state).toBe('starting');
    expect(captured.filter((cmd) => cmd.type === 'guest')).toEqual([]);
    await finish();
    const loadIndex = captured.findIndex((cmd) => cmd.type === 'load');
    expect(loadIndex).toBeGreaterThanOrEqual(0);
    expect(captured.slice(loadIndex + 1).filter((cmd) => cmd.type === 'guest')).toEqual([
      { type: 'guest', player: 1, track, tick: 0, later: false, ev: { type: 'on', note: 14, key: 60, vel: 100, string: 1 } },
      { type: 'guest', player: 1, track, tick: 0, later: false, ev: { type: 'bend', note: 14, semis: 2 } },
      { type: 'guest', player: 1, track, tick: 0, later: false, ev: { type: 'expr', note: 14, value: 0.7 } },
    ]);
    expect(await pass(250)).toBeGreaterThan(0.003);
  });

  test('departed players, welcome, and leaving clear held remote notes during a restart', async () => {
    await joined();
    const track = host.project.tracks[0]!.id;
    const settings = { rights: 'play', everyoneTransport: false, timing: 'auto' } as const;
    const guest3 = { ...host.me, id: 3, name: 'Bo', track };
    host.say({ type: 'players', players: [host.host, host.me, guest3], settings });
    await pass(50);

    const captured: EngineCmd[] = [];
    const finish = await restartForUnderruns({ capture: (cmds) => captured.push(...cmds) });
    host.say({ type: 'notes', player: 1, track, later: false, notes: [{ tick: 0, ev: { type: 'on', note: 21, key: 60, vel: 110, string: 0 } }] });
    host.say({ type: 'notes', player: 3, track, later: false, notes: [{ tick: 0, ev: { type: 'on', note: 20, key: 48, vel: 110, string: 0 } }] });
    await pass(50);
    // Player 3 leaves; host remains (even when omitted from the players list).
    host.say({ type: 'players', players: [host.me], settings });
    await pass(50);
    await finish();
    const guests = captured.filter((cmd) => cmd.type === 'guest');
    expect(guests).toEqual([
      { type: 'guest', player: 1, track, tick: 0, later: false, ev: { type: 'on', note: 21, key: 60, vel: 110, string: 0 } },
    ]);
    expect(await pass(250)).toBeGreaterThan(0.003);

    // Reconnecting (welcome) clears held remote notes before the next restart finishes.
    await studio.dispose();
    await joined();
    const capturedWelcome: EngineCmd[] = [];
    const finishWelcome = await restartForUnderruns({ capture: (cmds) => capturedWelcome.push(...cmds) });
    host.say({ type: 'notes', player: 1, track, later: false, notes: [{ tick: 0, ev: { type: 'on', note: 22, key: 60, vel: 110, string: 0 } }] });
    await pass(50);
    host.line!.cut();
    await pass(600);
    expect(jam().state).toBe('joined');
    await finishWelcome();
    expect(capturedWelcome.filter((cmd) => cmd.type === 'guest')).toEqual([]);
    expect(await pass(250)).toBeLessThan(0.003);

    // Leaving clears held remote notes before the next restart finishes.
    await studio.dispose();
    await joined();
    const capturedLeave: EngineCmd[] = [];
    const finishLeave = await restartForUnderruns({ capture: (cmds) => capturedLeave.push(...cmds) });
    host.say({ type: 'notes', player: 1, track, later: false, notes: [{ tick: 0, ev: { type: 'on', note: 23, key: 60, vel: 110, string: 0 } }] });
    await pass(50);
    jam().leave();
    await pass(50);
    expect(jam().state).toBe('ended');
    await finishLeave();
    expect(capturedLeave.filter((cmd) => cmd.type === 'guest')).toEqual([]);
    expect(await pass(250)).toBeLessThan(0.003);
  });

  test('a guitar plays through this browser\'s engine to the host', async () => {
    const guitar = new FakeInput('j', 'Jamstik MIDI OUT');
    await joined({ midi: new FakeMidi(guitar) });
    expect(studio.link).toMatchObject({ state: 'connected', isJamstik: true });
    guitar.play(0x90, 52, 100);
    await settle(3);
    await pass(100);
    guitar.play(0x80, 52, 0);
    await pass(50);
    const notes = host.of('notes').flatMap((message) => message.notes);
    expect(notes[0]!.ev).toMatchObject({ type: 'on', key: 52 });
    expect(notes.some(({ ev }) => ev.type === 'off')).toBe(true);
  });

  test('without the host\'s leave to play nothing is sent, and the guest is told why', async () => {
    await joined({}, () => (host.me = { ...host.me, rights: 'listen', track: null }));
    studio.touchOn(1, 60, 100, 0);
    await pass(50);
    expect(host.of('notes')).toEqual([]);
    expect(studio.view.notice).toMatch(/You are listening/);
    expect(jam().may).toMatchObject({ play: false, transport: false, song: false });
  });
});

describe('changing the song', () => {
  const knob = (value: number) => studio.dispatch({ type: 'setMacro', track: jam().me!.track!, index: 0, value });

  test('a knob of one\'s own sound turns at once', async () => {
    await joined();
    knob(0.9);
    expect(mine().patch.macros[0]).toBe(0.9);
    await pass(100);
    expect(host.of('wish').at(-1)!.action).toMatchObject({ type: 'setMacro', value: 0.9 });
    expect(host.project.tracks[1]!.patch.macros[0]).toBeCloseTo(0.9);
    expect(mine().patch.macros[0]).toBeCloseTo(0.9);
    expect(studio.view.notice).toBeNull();
  });

  test('and turns back when the host refuses it', async () => {
    await joined({}, () => (host.refuse = () => 'Mira has muted you for the moment.'));
    const before = mine().patch.macros[0];
    knob(0.9);
    expect(mine().patch.macros[0]).toBe(0.9);
    await pass(100);
    expect(mine().patch.macros[0]).toBe(before);
    expect(studio.view.notice).toBe('Mira has muted you for the moment.');
  });

  test('and goes back by itself when the host never answers', async () => {
    await joined();
    const before = mine().patch.macros[0];
    vi.spyOn(host, 'answer').mockImplementation(() => {});
    knob(0.9);
    await pass(2000);
    expect(mine().patch.macros[0]).toBe(0.9);
    await pass(2600);
    expect(mine().patch.macros[0]).toBe(before);
    expect(studio.view.notice).toContain('did not answer');
  });

  test('footswitches of the pedalboard work on the guest\'s own sound', async () => {
    await joined();
    const { patch } = mine();
    studio.dispatch({ type: 'runRemote', command: 'stomp3' });
    expect(mine().patch.bypass).toEqual({ ...patch.bypass, amp: true });
    await pass(100);
    expect(host.of('wish').at(-1)!.action).toMatchObject({ type: 'setSound', track: jam().me!.track });
    expect(host.project.tracks[1]!.patch.bypass.amp).toBe(true);
    studio.dispatch({ type: 'runRemote', command: 'stomp3' });
    await pass(100);
    expect(host.project.tracks[1]!.patch.bypass.amp).toBe(false);
    // Dragging a knob of the board sends a few positions, and the last one counts.
    const wishes = host.of('wish').length;
    for (let i = 1; i <= 40; i++) {
      studio.dispatch({ type: 'setSound', track: mine().id, patch: { ...mine().patch, shape: { ...patch.shape, room: i / 40 } } });
      expect(mine().patch.shape.room).toBeCloseTo(i / 40);
      await pass(16);
    }
    await pass(300);
    expect(host.of('wish').length - wishes).toBeLessThan(18);
    expect(host.project.tracks[1]!.patch.shape.room).toBe(1);
    expect(mine().patch.shape.room).toBe(1);
  });

  test('the parts of the song that is pinned here are nobody else\'s business, but the guitar steps through them', async () => {
    await joined();
    const [bass, keys] = ['bass', 'keys'].map((kind) => studio.catalog.patches.find(({ category }) => category === kind)!.id);
    const press = async (command: 'nextSound' | 'prevSound') => {
      studio.dispatch({ type: 'runRemote', command });
      await pass(100);
      return mine().patch.id;
    };
    const wishes = host.of('wish').length;
    studio.dispatch({ type: 'setSoundRow', presets: [bass!, keys!] });
    await pass(100);
    expect(host.of('wish').length).toBe(wishes);
    expect(studio.view.notice).toBeNull();
    const round = [await press('nextSound'), await press('nextSound'), await press('nextSound'), await press('prevSound')];
    expect(round).toEqual([bass, keys, bass, keys]);
    // From any other sound back to the part that was on.
    studio.dispatch({ type: 'setPreset', track: mine().id, preset: studio.catalog.patches.find(({ category }) => category === 'pads')!.id });
    await pass(100);
    expect(await press('nextSound')).toBe(keys);
    studio.dispatch({ type: 'setSoundRow', presets: [] });
    expect([bass, keys]).not.toContain(await press('nextSound'));
    expect(host.of('wish').some(({ action }) => action.type === 'setSoundRow')).toBe(false);
  });

  test('what is too much for the connection is refused here, in plain words', async () => {
    await joined();
    const bends = Array.from({ length: 9000 }, (_, at) => ({ at, value: 0.123456789 }));
    const note = { id: 1, start: 0, len: 10, key: 60, vel: 90, string: 0, bends, expr: [] };
    studio.dispatch({ type: 'updateNotes', region: 1, notes: [note] });
    expect(studio.view.notice).toContain('too much');
    await pass(100);
    expect(host.of('wish')).toHaveLength(0);
  });

  test('while dragging, older positions coming back do not make it jump', async () => {
    await joined({}, () => (host.delay = () => 60));
    for (let i = 1; i <= 40; i++) {
      knob(i / 40);
      await pass(16);
      expect(mine().patch.macros[0]).toBe(i / 40);
    }
    studio.dispatch({ type: 'endGesture' });
    await pass(400);
    expect(mine().patch.macros[0]).toBe(1);
    expect(host.of('wish').length).toBeLessThan(20);
  });

  test('anything else waits for the host', async () => {
    await joined();
    const { name } = mine();
    studio.dispatch({ type: 'renameTrack', track: mine().id, name: 'Ana on keys' });
    expect(mine().name).toBe(name);
    await pass(50);
    expect(mine().name).toBe('Ana on keys');
  });

  test('volume, click, tuner and guitar settings are one\'s own', async () => {
    await joined();
    studio.dispatch({ type: 'setMaster', volume: 0.2 });
    studio.dispatch({ type: 'setMetronome', metronome: { ...studio.view.project.metronome, on: true } });
    studio.dispatch({ type: 'setInput', config: { ...studio.view.input, transpose: 3 } });
    studio.dispatch({ type: 'setTuner', open: true });
    await pass(50);
    expect(studio.view).toMatchObject({ tuner: true, input: { transpose: 3 }, project: { masterVolume: 0.2, metronome: { on: true } } });
    expect(host.of('wish')).toEqual([]);
    host.do({ type: 'setMaster', volume: 0.7 });
    await pass(50);
    expect(studio.view.project.masterVolume).toBe(0.2);
  });

  test('looking at another track does not take it over', async () => {
    await joined();
    const [theirs] = studio.view.project.tracks;
    studio.dispatch({ type: 'armTrack', track: theirs!.id });
    expect(studio.view.armed).toBe(theirs!.id);
    expect(studio.view.notice).toContain('your own track');
    studio.touchOn(1, 60, 100);
    await pass(50);
    expect(host.of('notes')[0]!.track).toBe(host.me.track);
    expect(host.of('wish')).toEqual([]);
  });

  test('what guests can never do says why and is not even asked', async () => {
    await joined();
    const { view } = studio;
    const patch = mine().patch;
    const file = new File(['x'], 'x');
    const attempts: (() => unknown)[] = [
      () => studio.dispatch({ type: 'newProject', template: 'empty' }),
      () => studio.dispatch({ type: 'loadProject', json: '{}' }),
      () => studio.dispatch({ type: 'saveSound', patch }),
      () => studio.dispatch({ type: 'learn', command: 'record' }),
      () => studio.saveFile(),
      () => studio.exportMidi(),
      () => studio.openFile(file),
      () => studio.importSounds(file),
      () => studio.shareSounds(),
      () => studio.openSaved('x'),
      () => studio.ai.open(),
      () => studio.playDemo(),
      () => studio.dispatch({ type: 'setMix', track: patch ? mine().id : 0, mix: { ...mine().mix, solo: true } }),
    ];
    for (const attempt of attempts) {
      await attempt();
      expect(studio.view.notice, String(attempt)).toMatch(/\w{4,}.*\.$/);
      studio.dispatch({ type: 'endGesture' });
    }
    await expect(studio.exportWav()).rejects.toThrow(/belongs to the host/);
    await expect(studio.exportTracks()).rejects.toThrow(/belongs to the host/);
    expect(await studio.listSaved()).toEqual([]);
    expect(studio.view.project).toBe(view.project);
    await pass(50);
    expect(host.of('wish')).toEqual([]);
  });
});

describe('when the connection breaks', () => {
  test('the song plays on, and the guest is back without asking', async () => {
    await joined();
    host.play(0);
    await pass(600);
    const { project } = studio.view;
    host.line!.cut();
    expect(jam()).toMatchObject({ state: 'reconnecting' });
    studio.dispatch({ type: 'setTempo', bpm: 200 });
    expect(studio.view.notice).toMatch(/Not connected/);
    await pass(100);
    expect(studio.status.state).toBe('playing');
    await pass(500);
    expect(jam().state).toBe('joined');
    expect(host.of('hello').at(-1)).toMatchObject({ ticket: TICKET, secret: SECRET });
    // Nothing was drawn anew and nothing was loaded again.
    expect(studio.view.project).toBe(project);
    expect(studio.status.state).toBe('playing');
    expect(studio.status.tick).toBeGreaterThan(0);
  });

  test('what changed meanwhile is caught up on without stopping', async () => {
    await joined();
    host.play(0);
    await pass(400);
    host.line!.cut();
    host.session.dispatch({ type: 'renameProject', name: 'While you were away' });
    host.session.dispatch({ type: 'deleteTrack', track: host.project.tracks[0]!.id });
    await pass(700);
    expect(jam().state).toBe('joined');
    expect(studio.view.project).toEqual(host.project);
    expect(studio.status.state).toBe('playing');
    expect(studio.status.tracks.filter(({ id }) => id !== 0)).toHaveLength(host.project.tracks.length);
  });

  test('a page that was reloaded comes back with the ticket alone', async () => {
    await joined();
    const kept = sessionStorage.getItem('roadie.jam-ticket')!;
    await studio.dispose();
    openBrowser('');
    sessionStorage.setItem('roadie.jam-ticket', kept);
    host = new PretendHost();
    studio = await Studio.create();
    expect(jam()).toMatchObject({ state: 'reconnecting', name: 'Ana' });
    await pass(100);
    expect(host.of('hello')[0]).toMatchObject({ secret: '', ticket: TICKET, name: 'Ana' });
    expect(jam().state).toBe('joined');
    // Sound needs a tap first. Until then the screen follows the host.
    host.play(960);
    await pass(500);
    expect(studio.audio.state).toBe('off');
    expect(Math.abs(studio.playheadTick() - hostTick())).toBeLessThan(5);
    await studio.start();
    await pass(300);
    expect(studio.audio.state).toBe('running');
    expect(studio.status.tick).toBeGreaterThan(960);
  });

  test('a host who wants to be asked again is asked', async () => {
    // As when this device has another address in the host's network than before.
    await joined();
    const answer = host.answer.bind(host);
    host.answer = (message) => (message.type === 'hello' ? host.say({ type: 'waiting', host: 'Sam' }) : answer(message));
    host.line!.cut();
    await pass(600);
    expect(jam()).toMatchObject({ state: 'waiting', host: 'Sam' });
    host.letIn();
    await pass(50);
    expect(jam().state).toBe('joined');
  });

  test('a connection that died without a word is noticed', async () => {
    await joined();
    // Asleep: packets vanish, the browser believes in the connection.
    host.answer = () => {};
    vi.advanceTimersByTime(20_000);
    expect(jam().state).toBe('reconnecting');
  });

  test('on waking up it is checked at once', async () => {
    await joined();
    host.answer = () => {};
    browser.page.dispatchEvent(new Event('visibilitychange'));
    vi.advanceTimersByTime(4000);
    expect(jam().state).toBe('reconnecting');
  });

  test('a hidden page, whose timers sleep, still answers for itself', async () => {
    await joined();
    const before = host.of('ping').length;
    // Only the engine and the network have anything to say.
    const real = globalThis.setTimeout;
    const timers = vi.spyOn(globalThis, 'setTimeout');
    timers.mockImplementation(((act: () => void, ms = 0) => (ms > 100 ? 0 : real(act, ms))) as typeof setTimeout);
    await pass(6000);
    timers.mockRestore();
    expect(host.of('ping').length - before).toBeGreaterThan(5);
    expect(jam().state).toBe('joined');
  });

  test('for more than ten minutes, it is over', async () => {
    await joined();
    host.reachable = false;
    host.line!.cut();
    for (let i = 0; i < 620; i++) vi.advanceTimersByTime(1000);
    expect(jam()).toMatchObject({ state: 'ended', message: expect.stringContaining('gone') });
    expect(sessionStorage.getItem('roadie.jam-ticket')).toBeNull();
  });
});

describe('the end', () => {
  test.each([
    ['sessionEnded', 'Mira has ended the session.'],
    ['removed', 'Mira has taken you out of the session.'],
  ])('%s is said and final', async (why, text) => {
    await joined();
    host.play(0);
    await pass(200);
    host.say({ type: 'closed', why, text, comeBack: false });
    await pass(100);
    expect(jam()).toMatchObject({ state: 'ended', message: text });
    expect(sessionStorage.getItem('roadie.jam-ticket')).toBeNull();
    const { lines } = host;
    await pass(3000);
    expect(host.lines).toBe(lines);
    expect(studio.status.state).toBe('stopped');
  });

  test('leaving is said to the host', async () => {
    await joined();
    jam().leave();
    await pass(50);
    expect(host.heard.at(-1)).toEqual({ type: 'leave' });
    expect(jam().state).toBe('ended');
  });

  test('another link in the same tab starts over', async () => {
    await joined();
    host.say({ type: 'closed', why: 'sessionEnded', text: 'Over.', comeBack: false });
    await pass(50);
    browser.location.hash = `#join=${'cd'.repeat(16)}`;
    window.dispatchEvent(new Event('hashchange'));
    expect(jam()).toMatchObject({ state: 'naming', name: 'Ana', message: null });
    expect(browser.location.hash).toBe('');
  });
});

describe('a browser without sound of its own', () => {
  test('is an instrument that sounds at the host\'s, and says so', async () => {
    await joined({ silent: true });
    expect(host.of('hello')[0]!.makesSound).toBe(false);
    expect(jam().sound).toBe('atTheHost');
    expect(studio.view.notice).toBe("You will hear yourself through Mira's speakers.");
    expect(studio.link).toMatchObject({ state: 'unsupported', message: expect.stringContaining('Anywhere') });
    expect(studio.audio.state).toBe('running');

    host.play(960);
    await pass(500);
    studio.touchOn(4, 64, 90, 1);
    studio.touchBend(4, 0.5);
    await pass(40);
    expect(heldKeys(studio.status)).toEqual([65]);
    expect(studio.status.strings[0]).toMatchObject({ on: true, key: 64 });
    expect(Math.abs(studio.status.tick - hostTick())).toBeLessThan(80);
    studio.touchOff(4);
    await pass(40);
    const notes = host.of('notes').flatMap((message) => message.notes);
    expect(notes.map(({ ev }) => ev.type)).toEqual(['on', 'bend', 'off']);
    expect(Math.abs(notes[0]!.tick - hostTick(-80))).toBeLessThan(40);
    expect(heldKeys(studio.status)).toEqual([]);
    expect(FakeContext.all).toEqual([]);
    expect(studio.chordName([60, 64, 67])).toBeTruthy();
    await studio.start();
  });

  test('when the sound output fails, notes still reach the host', async () => {
    await joined({}, () => (FakeContext.refuse = true));
    expect(studio.audio.state).toBe('failed');
    expect(jam().sound).toBe('atTheHost');
    expect(host.of('makesSound').at(-1)?.on ?? host.of('hello')[0]!.makesSound).toBe(false);
    studio.touchOn(1, 60, 100);
    await pass(20);
    expect(host.of('notes')).toHaveLength(1);
  });
});

describe('a host who talks nonsense', () => {
  test('one bad message: the song is fetched anew', async () => {
    await joined();
    host.say('{"type":"change","seq":"x"}');
    await pass(600);
    expect(jam().state).toBe('joined');
    expect(host.lines).toBe(2);
  });

  test('a gap in the changes: the same', async () => {
    await joined();
    host.seq += 3;
    host.do({ type: 'setTempo', bpm: 99 });
    await pass(600);
    expect(host.lines).toBe(2);
    expect(studio.view.project.tempo).toBe(99);
  });

  test('an edit into nowhere, and a command the engine cannot read', async () => {
    await joined();
    host.change([], [{ op: 'splice', path: ['project', 'tracks', 77, 'regions'], at: 0, remove: 0, insert: [] }]);
    await pass(600);
    expect(host.lines).toBe(2);
    // The song changes on the screen, and the engine takes in nothing of it.
    host.play(0);
    await pass(300);
    host.session.dispatch({ type: 'setTempo', bpm: 200 });
    host.change([{ type: 'setTempo', bpm: 200 }, { type: 'setPatch', id: 1, patch: { layers: 'none' } }], [{ op: 'set', path: ['project', 'tempo'], value: 200 }]);
    host.play(0);
    await pass(800);
    expect(host.lines).toBe(3);
    const [tick, now] = [studio.status.tick, performance.now()];
    await pass(480);
    // It was loaded again and plays at the right speed: 3.2 ticks a millisecond.
    expect((studio.status.tick - tick) / (performance.now() - now)).toBeCloseTo(3.2, 0.7);
    expect(jam().state).toBe('joined');
    expect(studio.audio.state).toBe('running');
  });

  test('again and again: that is the end, in plain words', async () => {
    await joined();
    for (let i = 0; i < 8 && jam().state !== 'ended'; i++) {
      host.say('nonsense');
      await pass(700);
    }
    expect(jam()).toMatchObject({ state: 'ended', message: expect.stringContaining('understand each other') });
  });

  test('a welcome with a song that is none', async () => {
    await open();
    host = new PretendHost();
    host.letIn = () =>
      host.say({ type: 'welcome', protocol: 1, you: 2, ticket: TICKET, players: [host.host, host.me], settings: { rights: 'play', everyoneTransport: false, timing: 'auto' }, seq: 1, project: { tracks: 5 }, view: {}, transport: host.transport });
    jam().join('Ana');
    await pass(100);
    expect(jam().state).toBe('ended');
    expect(studio.view.project.tracks).toEqual([]);
  });

  test('nothing is believed before the welcome', async () => {
    await open();
    host = new PretendHost();
    host.welcoming = false;
    jam().join('Ana');
    await pass(60);
    host.play(960);
    host.do({ type: 'setTempo', bpm: 99 });
    await pass(60);
    expect(jam()).toMatchObject({ state: 'waiting', players: [] });
  });
});

describe('one\'s own songs and settings', () => {
  test('are not touched by a visit', async () => {
    browser = openBrowser('');
    localStorage.setItem('roadie.port', 'mine');
    studio = await Studio.create();
    expect(studio.jam).toBeNull();
    studio.dispatch({ type: 'renameProject', name: 'My own' });
    await studio.dispose();
    const { indexedDB, localStorage: real } = globalThis;

    openBrowser(link);
    vi.stubGlobal('indexedDB', indexedDB);
    vi.stubGlobal('localStorage', real);
    host = new PretendHost();
    studio = await Studio.create();
    jam().join('Ana');
    await pass(200);
    studio.choosePort('theirs');
    studio.tuner.configure?.({ reference: 432 } as never);
    studio.dispatch({ type: 'renameTrack', track: mine().id, name: 'Theirs' });
    await pass(2000);
    expect(localStorage.getItem('roadie.port')).toBe('theirs');
    await studio.dispose();
    expect(localStorage).toBe(real);
    expect(real.getItem('roadie.port')).toBe('mine');
    expect(real.getItem('roadie.tuner')).toBeNull();

    openBrowser('');
    vi.stubGlobal('indexedDB', indexedDB);
    vi.stubGlobal('localStorage', real);
    studio = await Studio.create();
    expect(studio.jam).toBeNull();
    expect(studio.view.project.name).toBe('My own');
    expect((await studio.listSaved()).map(({ name }) => name)).toEqual(['My own']);
  });
});

test('the interface finds everything a Studio has', async () => {
  await open('');
  const own = studio;
  const names = Object.getOwnPropertyNames(Studio.prototype).filter((name) => name !== 'constructor');
  await own.dispose();
  await open();
  const guest = studio as unknown as GuestStudio & Record<string, unknown>;
  for (const name of [...names, ...Object.keys(own)]) expect(guest[name], name).toBeDefined();
});

describe('companion controller mode', () => {
  test('joins silent with controller flag, forwards rig wishes, and mirrors host armed track and tuner', async () => {
    const contextsBefore = FakeContext.all.length;
    browser = openBrowser(`#join=${SECRET}&from=Mira&mode=controller`);
    host = new PretendHost('slowSoul');
    host.me = { ...host.me, name: 'iPad', rights: 'control', track: null, makesSound: false };
    const firstTrack = host.project.tracks[0]!.id;
    const secondTrack = host.project.tracks[1]!.id;
    host.letIn = () => {
      const { canUndo, canRedo, undoLabel, recording, armed, tuner } = host.session.view;
      host.say({
        type: 'welcome', protocol: 1, you: 2, ticket: TICKET, players: [host.host, host.me],
        settings: { rights: 'play', everyoneTransport: false, timing: 'auto' }, seq: host.seq,
        project: host.project, view: { canUndo, canRedo, undoLabel, recording, armed, tuner }, transport: host.transport,
      });
    };

    studio = await Studio.create();
    expect(jam()).toMatchObject({ state: 'naming', controller: true, sound: 'atTheHost' });
    jam().join('iPad');
    await pass(200);

    // Stayed completely silent and created no AudioContext.
    expect(FakeContext.all.length).toBe(contextsBefore);
    expect(host.of('hello')[0]).toMatchObject({ name: 'iPad', makesSound: false, controller: true });
    expect(jam()).toMatchObject({ state: 'joined', rights: 'control', controller: true, sound: 'atTheHost' });
    expect(jam().granted).toMatchObject({ control: true, play: false, transport: true, record: true, song: false });
    expect(jam().may.track(firstTrack)).toBe(true);
    expect(studio.view.armed).toBe(firstTrack);
    expect(studio.view.tuner).toBe(false);

    // Controller wishes forward directly to the host (including runRemote, capture, armTrack, armNeighbour, setTuner, setSoundRow, setMetronome).
    studio.dispatch({ type: 'runRemote', command: 'stomp2' });
    studio.dispatch({ type: 'capture' });
    studio.dispatch({ type: 'armTrack', track: secondTrack });
    studio.dispatch({ type: 'armNeighbour', offset: 1 });
    studio.dispatch({ type: 'setTuner', open: true });
    studio.dispatch({ type: 'setSoundRow', presets: ['velvet-room'] });
    studio.dispatch({ type: 'setMetronome', metronome: { ...studio.view.project.metronome, on: true } });
    await pass(200);

    const wishTypes = host.of('wish').map(({ action }) => action.type);
    expect(wishTypes).toEqual(
      expect.arrayContaining(['runRemote', 'capture', 'armTrack', 'armNeighbour', 'setTuner', 'setSoundRow', 'setMetronome']),
    );

    // Live updates to host's armed track and tuner sync back into GuestStudio.view.
    host.change([], [
      { op: 'set', path: ['view', 'armed'], value: secondTrack },
      { op: 'set', path: ['view', 'tuner'], value: true },
    ]);
    await pass(80);
    expect(studio.view.armed).toBe(secondTrack);
    expect(studio.view.tuner).toBe(true);
  });

  test('can toggle controller mode on the door even from a standard invite link', async () => {
    browser = openBrowser(`#join=${SECRET}`);
    host = new PretendHost();
    host.me = { ...host.me, rights: 'control', track: null, makesSound: false };
    studio = await Studio.create();
    expect(jam().controller).toBe(false);

    jam().join('Phone', { controller: true });
    await pass(200);
    expect(host.of('hello')[0]).toMatchObject({ name: 'Phone', makesSound: false, controller: true });
    expect(jam().rights).toBe('control');
    expect(jam().sound).toBe('atTheHost');
  });
});

describe('whoever no longer controls the rig', () => {
  /** The host gives them another role. */
  async function become(rights: 'control' | 'play' | 'listen', ms = 60): Promise<void> {
    const track = rights === 'play' ? host.project.tracks[1]!.id : null;
    host.me = { ...host.me, rights, track };
    host.tellPlayers();
    await pass(ms);
  }

  test('hears the song and themselves again, and so does their guitar', async () => {
    const guitar = new FakeInput('j', 'Jamstik MIDI OUT');
    await joined({ midi: new FakeMidi(guitar) });
    await become('control');
    expect(jam()).toMatchObject({ controller: true, sound: 'atTheHost' });
    await become('play');
    await engineLoaded();
    await pass(400);
    expect(jam()).toMatchObject({ controller: false, sound: 'here' });
    expect(studio.audio.state).toBe('running');
    expect(host.of('makesSound').map(({ on }) => on)).toEqual([false, true]);

    studio.touchOn(1, 60, 100, 0);
    await settle(3);
    expect(await pass(250)).toBeGreaterThan(0.01);
    studio.touchOff(1);
    expect(studio.link).toMatchObject({ state: 'connected', isJamstik: true });
    const before = host.of('notes').length;
    guitar.play(0x90, 52, 100);
    await settle(3);
    await pass(50);
    const strokes = host.of('notes').slice(before).flatMap(({ notes }) => notes.filter(({ ev }) => ev.type === 'on'));
    expect(strokes.map(({ ev }) => ev)).toMatchObject([{ key: 52 }]);
    // Others are heard, too.
    host.play(960);
    await pass(600);
    expect(studio.status.state).toBe('playing');
    expect(Math.abs(studio.status.tick - hostTick(LATENCY_SECS * 1000))).toBeLessThan(100);
  });

  test('listens with every sound of the song when that is all they may do now', async () => {
    await joined({}, () => (host.me = { ...host.me, rights: 'listen', track: null }));
    const recorded = [...studio.instruments.keys()];
    expect(recorded.length).toBeGreaterThan(0);
    await become('control');
    await become('listen');
    await engineLoaded();
    await pass(400);
    expect(jam()).toMatchObject({ rights: 'listen', sound: 'here' });
    expect([...studio.instruments.keys()]).toEqual(recorded);
  });

  test('has sound and a guitar as well when only the link was for a controller', async () => {
    const guitar = new FakeInput('j', 'Jamstik MIDI OUT');
    browser = openBrowser(`${link}&from=Mira&mode=controller`, { midi: new FakeMidi(guitar) });
    host = new PretendHost();
    studio = await Studio.create();
    expect(jam()).toMatchObject({ state: 'naming', controller: true, sound: 'atTheHost' });
    expect(FakeContext.all).toEqual([]);
    jam().join('Ana', { controller: false });
    await engineLoaded();
    await pass(400);
    expect(host.of('hello')[0]).toMatchObject({ makesSound: true });
    expect(host.of('hello')[0]).not.toHaveProperty('controller');
    expect(jam()).toMatchObject({ state: 'joined', controller: false, sound: 'here' });
    expect(studio.view.notice).toBeNull();
    expect(studio.link).toMatchObject({ state: 'connected' });
    expect(studio.audio.state).toBe('running');
  });

  test('plays into the song where it is, not at its beginning', async () => {
    await joined();
    host.play(0);
    await pass(2000);
    await become('control');
    await become('play', 24);
    const { run } = host.transport;
    const perMs = (host.project.tempo * 960) / 60_000;
    // The engine is still being made, and then it is there.
    for (const wait of [0, 400]) {
      await engineLoaded();
      await pass(wait);
      const before = host.of('notes').length;
      studio.touchOn(1, 60, 100, 0);
      await pass(24);
      const message = host.of('notes').slice(before).find(({ notes }) => notes.some(({ ev }) => ev.type === 'on'))!;
      expect(message.run).toBe(run);
      expect(Math.abs(message.notes[0]!.tick - hostTick(-24)) / perMs).toBeLessThan(40);
      studio.touchOff(1);
      await pass(24);
    }
  });

  test('the same where notes sound at the host\'s only', async () => {
    await joined({ silent: true });
    host.play(0);
    await pass(2000);
    await become('control');
    await become('play', 24);
    studio.touchOn(1, 60, 100, 0);
    await pass(24);
    const message = host.of('notes').at(-1)!;
    expect(message.run).toBe(host.transport.run);
    expect(message.notes[0]!.tick).toBeGreaterThan(hostTick(-80));
  });
});

describe('HeldGuestNotes', () => {
  test('filters stale beginnings, omits default bend/expr, and forwards offs', () => {
    const held = new HeldGuestNotes();
    // Stale note-on (!later, age > 700 ms) is dropped from both immediate commands and held state.
    expect(
      held.hear(1, 2, [{ tick: 0, ev: { type: 'on', note: 1, key: 60, vel: 90, string: 0 } }], false, () => 800),
    ).toEqual([]);
    // Non-stale later note-on is kept even with age > 700 ms.
    held.hear(1, 2, [{ tick: 10, ev: { type: 'on', note: 2, key: 62, vel: 95, string: 1 } }], true, () => 800);
    // Bend and expr for an unheld note are ignored; expr=0 is kept while semis=0 is omitted.
    held.hear(
      1,
      2,
      [
        { tick: 10, ev: { type: 'bend', note: 99, semis: 3 } },
        { tick: 10, ev: { type: 'expr', note: 99, value: 0.5 } },
        { tick: 10, ev: { type: 'expr', note: 2, value: 0 } },
      ],
      true,
      () => 0,
    );
    expect(held.commands()).toEqual([
      { type: 'guest', player: 1, track: 2, tick: 10, later: true, ev: { type: 'on', note: 2, key: 62, vel: 95, string: 1 } },
      { type: 'guest', player: 1, track: 2, tick: 10, later: true, ev: { type: 'expr', note: 2, value: 0 } },
    ]);
    // Off is still forwarded even for an unheld note, and removes a held note.
    expect(held.hear(1, 2, [{ tick: 20, ev: { type: 'off', note: 2 } }], true, () => 0)).toEqual([
      { type: 'guest', player: 1, track: 2, tick: 20, later: true, ev: { type: 'off', note: 2 } },
    ]);
    expect(held.commands()).toEqual([]);

    // keepOnly prunes players absent from the set, silence removes one player, clear removes all.
    held.hear(1, 2, [{ tick: 0, ev: { type: 'on', note: 3, key: 64, vel: 80, string: 0 } }], false, () => 0);
    held.hear(3, 2, [{ tick: 0, ev: { type: 'on', note: 4, key: 65, vel: 80, string: 0 } }], false, () => 0);
    held.keepOnly(new Set([3]));
    expect(held.commands().map((cmd) => (cmd.type === 'guest' ? cmd.player : null))).toEqual([3]);
    held.silence(3);
    expect(held.commands()).toEqual([]);
    held.hear(1, 2, [{ tick: 0, ev: { type: 'on', note: 5, key: 67, vel: 80, string: 0 } }], false, () => 0);
    held.clear();
    expect(held.commands()).toEqual([]);
  });
});

