/** What arrives over the network is not believed until it was looked at. Also the way in and wishes. */
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { forgetInvitation, keepInvitation, keepTicket, putLinkBack, takeEntry, type PageAddress } from '../src/core/jam/address';
import { applyEdits } from '../src/core/jam/copy';
import { readCommands, readHostMsg, songCheck, type Edit, type PlayedNote, type Song } from '../src/core/jam/messages';
import { essential, guestCommands, NoteSender, performed, SilentInstrument, Strokes } from '../src/core/jam/playing';
import { isSame } from '../src/core/jam/player';
import { isHarmless, portions, rounded, Wishes } from '../src/core/jam/wishes';
import type { Action, EngineEvent, Note, PerfEvent, Project } from '../src/core/model';
import { SessionCore } from '../src/core/session';
import { emptyStatus, heldKeys } from '../src/core/status';
import { coreModule } from './support/core';

const session = new SessionCore(coreModule);
session.dispatch({ type: 'newProject', template: 'slowSoul' });
session.dispatch({ type: 'addRegion', track: session.view.project.tracks[0]!.id, start: 0, len: 3840 });
for (const start of [0, 960, 1920]) {
  const region = session.view.project.tracks[0]!.regions[0]!.id;
  session.dispatch({ type: 'addNote', region, note: { start, len: 480, key: 60, vel: 90, string: 0 } });
}
const project = session.view.project;
const song = (): Song => ({ project, view: { canUndo: false, canRedo: false, undoLabel: '', recording: null } });

describe('the way in', () => {
  const page = (hash: string, kept: Record<string, string> = {}) => {
    const location = { hash, pathname: '/', search: '?x=1' };
    const items = new Map(Object.entries(kept));
    const address: PageAddress = {
      location,
      history: { state: 7, replaceState: vi.fn() },
      sessionStorage: {
        getItem: (key) => items.get(key) ?? null,
        setItem: (key, value) => void items.set(key, value),
        removeItem: (key) => void items.delete(key),
      },
    };
    return { address, items };
  };
  const secret = 'ab'.repeat(16);
  // What a page knows ends with it.
  afterEach(forgetInvitation);

  test('the secret is taken out of the address and stored nowhere', () => {
    const { address, items } = page(`#join=${secret}`);
    expect(takeEntry(address)).toEqual({ secret });
    expect(address.history.replaceState).toHaveBeenCalledWith(7, '', '/?x=1');
    expect(items.size).toBe(0);
  });
  test('a link may say who invites, which is only a name', () => {
    expect(takeEntry(page(`#join=${secret}&from=Sam%20P%C3%A9rez`).address)).toEqual({ secret, from: 'Sam Pérez' });
    expect(takeEntry(page('#join=abc&from=Sam').address)).toEqual({ secret: null, from: 'Sam' });
  });
  test('a controller link sets controller mode while still stripping the secret from history', () => {
    const { address } = page(`#join=${secret}&from=Sam&mode=controller`);
    expect(takeEntry(address)).toEqual({ secret, from: 'Sam', controller: true });
    expect(address.history.replaceState).toHaveBeenCalledWith(7, '', '/?x=1');
    // Any other mode value is ignored.
    expect(takeEntry(page(`#join=${secret}&mode=player`).address)).toEqual({ secret });
  });
  test('a link that was cut short or tampered with is no secret, and leaves the address too', () => {
    for (const hash of ['#join=', '#join=abc', '#join=<script>alert(1)</script>aaaaaaaaaaaa', `#join=${'a'.repeat(500)}`]) {
      const { address } = page(hash);
      expect(takeEntry(address)).toEqual({ secret: null });
      expect(address.history.replaceState).toHaveBeenCalled();
    }
  });
  test('any other address is one\'s own app', () => {
    for (const hash of ['', '#', '#help', '#rejoin=1']) expect(takeEntry(page(hash).address)).toBeNull();
    expect(takeEntry({} as PageAddress)).toBeNull();
  });
  test('after a reload the ticket opens the door, and a new link comes before it', () => {
    const { address, items } = page('');
    keepTicket('t1', 'Ana', 'Sam', address);
    expect(takeEntry(address)).toEqual({ ticket: 't1', name: 'Ana', host: 'Sam' });
    const again = page(`#join=${secret}`, Object.fromEntries(items));
    expect(takeEntry(again.address)).toEqual({ secret });
    expect(again.items.size).toBe(0);
    for (const broken of ['{', '3', 'null', '{"ticket":5,"name":"x"}']) {
      expect(takeEntry(page('', { 'roadie.jam-ticket': broken }).address)).toBeNull();
    }
    const ctrl = page('');
    keepTicket('t2', 'iPad', 'Sam', ctrl.address, true);
    expect(takeEntry(ctrl.address)).toEqual({ ticket: 't2', name: 'iPad', host: 'Sam', controller: true });
  });

  describe('when the page loads itself anew', () => {
    /** The address that the next page is loaded with, and what this tab has for it. */
    const next = ({ address, items }: ReturnType<typeof page>) => {
      putLinkBack(address);
      const to = vi.mocked(address.history.replaceState).mock.lastCall?.[2] as string | undefined;
      forgetInvitation();
      return { to, ...page(to?.includes('#') ? to.slice(to.indexOf('#')) : '', Object.fromEntries(items)) };
    };

    test('the link stands in the address for that moment, as when it was opened', () => {
      const first = page(`#join=${secret}&from=Sam%20P%C3%A9rez&mode=controller`);
      const entry = takeEntry(first.address);
      const second = next(first);
      expect(second.to).toBe(`/?x=1#join=${secret}&from=Sam+P%C3%A9rez&mode=controller`);
      expect(takeEntry(second.address)).toEqual(entry);
      expect(second.address.history.replaceState).toHaveBeenCalledWith(7, '', '/?x=1');
    });
    test('what was typed goes with it, once, and the secret is stored nowhere on the way', () => {
      const first = page(`#join=${secret}`);
      takeEntry(first.address);
      keepInvitation({ secret, from: 'Sam', name: 'Ana', controller: true, asked: 5 });
      const second = next(first);
      expect([...first.items.values()].join()).not.toContain(secret);
      expect(takeEntry(second.address)).toEqual({ secret, from: 'Sam', name: 'Ana', controller: true, asked: 5 });
      expect(second.items.size).toBe(0);
      forgetInvitation();
      // The same link, opened by somebody, begins at the beginning.
      expect(takeEntry(page(`#join=${secret}`, Object.fromEntries(second.items)).address)).toEqual({ secret });
    });
    test('nothing is put back once it is not needed any more, or without a link', () => {
      const first = page(`#join=${secret}`);
      takeEntry(first.address);
      forgetInvitation();
      expect(next(first).to).toBe('/?x=1');
      for (const hash of ['', '#join=abc']) {
        const { address, items } = page(hash);
        takeEntry(address);
        vi.mocked(address.history.replaceState).mockClear();
        putLinkBack(address);
        expect(address.history.replaceState).not.toHaveBeenCalled();
        expect(items.size).toBe(0);
      }
    });
    test('what somebody else has written there is not believed', () => {
      for (const broken of ['{', '3', 'null', '{"name":{},"asked":"now"}', `{"secret":"${secret}"}`]) {
        const { address, items } = page(`#join=${secret}`, { 'roadie.jam-draft': broken });
        expect(takeEntry(address)).toEqual({ secret });
        expect(items.size).toBe(0);
        expect(takeEntry(page('', { 'roadie.jam-draft': broken }).address)).toBeNull();
      }
    });
    test('the app does it in one place only, where the link is put back', () => {
      const src = join(import.meta.dirname, '../src');
      const files = readdirSync(src, { recursive: true, encoding: 'utf8' }).filter((file) => /\.tsx?$/.test(file));
      const found = files.filter((file) => readFileSync(join(src, file), 'utf8').includes('location.reload('));
      // main.tsx may do so before it has looked at the address.
      expect(found.map((file) => file.replaceAll('\\', '/')).sort()).toEqual(['core/reload.ts', 'main.tsx']);
    });
    test('a browser without room for it still opens the link', () => {
      const first = page(`#join=${secret}`);
      first.address.sessionStorage.setItem = () => {
        throw new DOMException('full', 'QuotaExceededError');
      };
      takeEntry(first.address);
      keepInvitation({ secret, name: 'Ana' });
      expect(takeEntry(next(first).address)).toEqual({ secret });
    });
  });
});

describe('messages of the host', () => {
  const read = (message: unknown) => readHostMsg(JSON.stringify(message));
  const transport = { state: 'playing', at: 5, tick: 9.5, tempo: 120, timeSig: { num: 4, den: 4 }, cycle: { on: true, start: 0, end: 3840 }, run: 3 };

  test('good ones are read, with fields from the future', () => {
    expect(read({ type: 'transport', transport, news: 1 })).toMatchObject({ transport });
    expect(read({ type: 'answer', id: 4, refused: null })).toMatchObject({ id: 4 });
    expect(read({ type: 'notes', player: 3, track: 2, later: false, notes: [{ tick: 1.5, ev: { type: 'off', note: 4_000_000_000 } }] })).toBeTruthy();
    const controllerPlayer = {
      id: 2, name: 'iPad', color: '#9fdcd0', track: null, rights: 'control',
      muted: false, makesSound: false, link: 'good', delayMs: 4, later: false,
    };
    expect(read({
      type: 'players',
      players: [controllerPlayer],
      settings: { rights: 'play', everyoneTransport: false, timing: 'auto' },
    })).toMatchObject({ players: [controllerPlayer] });
  });
  test('a kind that only newer pages know is passed over', () => {
    expect(read({ type: 'confetti' })).toBe('unknown');
  });
  test.each([
    ['no text', 5],
    ['no JSON', '{"type":'],
    ['nothing', 'null'],
    ['a list', '[]'],
    ['a borrowed word', '{"type":"constructor","x":1}'],
  ])('%s is broken or unknown, and never thrown', (_, data) => {
    expect([null, 'unknown']).toContain(readHostMsg(data));
  });
  test.each([
    { type: 'transport', transport: { ...transport, tick: '5' } },
    { type: 'transport', transport: { ...transport, tick: 1e300 } },
    { type: 'transport', transport: { ...transport, tempo: 0 } },
    { type: 'transport', transport: { ...transport, state: 'flying' } },
    { type: 'transport', transport: { ...transport, timeSig: { num: 4, den: 0 } } },
    { type: 'transport', transport: { ...transport, cycle: { on: true, start: -5, end: 1 } } },
    { type: 'transport' },
    { type: 'notes', player: 99, track: 2, later: false, notes: [] },
    { type: 'notes', player: 3, track: 2, later: false, notes: [{ tick: 0, ev: { type: 'on', note: 1, key: 300, vel: 1, string: 0 } }] },
    { type: 'notes', player: 3, track: 2, later: false, notes: Array(5000).fill({ tick: 0, ev: { type: 'off', note: 1 } }) },
    { type: 'pong', n: 1, t0: 1, t1: null, t2: 2 },
    { type: 'players', players: [{ id: 1, name: 'x', color: 'url(javascript:1)' }], settings: {} },
    { type: 'closed', why: 'full', text: 'x'.repeat(10_000), comeBack: false },
    { type: 'change', seq: 1, by: 1, cmds: [], edits: [{ op: 'eval', path: [] }] },
    { type: 'change', seq: 1, by: 1, cmds: [7], edits: [] },
  ])('nonsense is broken: %j', (message) => expect(read(message)).toBeNull());
});

describe('commands for the engine', () => {
  test('only those about the song are passed on', () => {
    const cmds = [
      { type: 'setTempo', bpm: 90 },
      { type: 'setInput', config: {} },
      { type: 'setArmed', id: 1 },
      { type: 'setTuner', on: true },
      { type: 'play' },
      { type: 'touchOn', id: 1, key: 60, vel: 100, string: 0 },
      { type: 'guest', player: 1 },
      { type: 'load', project: {} },
      { type: 'toString' },
      { type: 'panic' },
    ];
    expect(readCommands(cmds)?.map(({ type }) => type)).toEqual(['setTempo', 'panic']);
  });
  test('one that is broken spoils them all', () => {
    expect(readCommands([{ type: 'setTempo', bpm: 90 }, { type: 'setEvents', id: 1, events: [{ tick: 'x' }] }])).toBeNull();
    expect(readCommands([{ type: 'setMix', id: 1, mix: { volume: 9 } }])).toBeNull();
  });
});

describe('the copy of the song', () => {
  const isSong = songCheck((patch): patch is unknown => {
    try {
      session.sanitize(patch as Project['tracks'][0]['patch']);
      return true;
    } catch {
      return false;
    }
  });

  test('takes edits and shares what they do not touch', () => {
    const before = song();
    const [first, second] = before.project.tracks;
    const region = first!.regions[0]!;
    const after = applyEdits(before, [
      { op: 'set', path: ['project', 'tracks', 0, 'mix', 'volume'], value: 0.25 },
      { op: 'splice', path: ['project', 'tracks', 0, 'regions', 0, 'notes'], at: 1, remove: 1, insert: [{ ...region.notes[0]!, id: 999 }] },
      { op: 'set', path: ['view', 'undoLabel'], value: 'Move' },
    ]);
    expect(isSong(after)).toBe(true);
    expect(after.project.tracks[0]!.mix.volume).toBe(0.25);
    expect(after.project.tracks[0]!.regions[0]!.notes[1]!.id).toBe(999);
    expect(after.project.tracks[0]!.patch).toBe(first!.patch);
    expect(after.project.tracks[1]).toBe(second);
    expect(before.project.tracks[0]!.regions[0]).toBe(region);
    expect(applyEdits(before, [{ op: 'remove', path: ['project', 'nextId'] }]).project).not.toHaveProperty('nextId');
  });
  test.each<Edit>([
    { op: 'set', path: ['project', 'tracks', 99], value: {} },
    { op: 'set', path: ['project', 'nothing', 'here'], value: 1 },
    { op: 'set', path: ['project', 5], value: 1 },
    { op: 'remove', path: [] },
    { op: 'remove', path: ['project', 'tracks', 0] },
    { op: 'splice', path: ['project', 'tracks'], at: 90, remove: 1, insert: [] },
    { op: 'splice', path: ['project', 'name'], at: 0, remove: 0, insert: [] },
    { op: 'set', path: ['project', '__proto__', 'x'], value: 1 },
  ])('an edit that leads nowhere is refused: %j', (edit) => {
    expect(() => applyEdits(song(), [edit])).toThrow();
    expect(({} as { x?: number }).x).toBeUndefined();
  });
  test('a song that would break the screen is refused', () => {
    expect(isSong(song())).toBe(true);
    const wrong = (path: Edit['path'], value: unknown) =>
      expect(isSong(applyEdits<unknown>(song(), [{ op: 'set', path, value }])), path.join('/')).toBe(false);
    wrong(['project', 'tracks'], {});
    wrong(['project', 'tracks'], Array(17).fill(project.tracks[0]));
    wrong(['project', 'tracks', 0, 'patch'], { id: 'x' });
    wrong(['project', 'tracks', 0, 'patch', 'layers'], null);
    wrong(['project', 'tracks', 0, 'regions', 0, 'notes'], [{ id: 1 }]);
    wrong(['project', 'timeSig'], { num: 4, den: 0 });
    wrong(['project', 'name'], 'x'.repeat(5000));
    wrong(['view', 'recording'], { track: 1 });
    wrong(['view', 'armed'], 'not-a-track');
    wrong(['view', 'tuner'], 'yes');
    wrong(['view'], null);
    expect(isSong(null)).toBe(false);
    // Armed track and tuner booleans are accepted when present and optional for older hosts.
    expect(isSong({ project, view: { canUndo: false, canRedo: false, undoLabel: '', recording: null, armed: 1, tuner: true } })).toBe(true);
    expect(isSong({ project, view: { canUndo: false, canRedo: false, undoLabel: '', recording: null, armed: null, tuner: false } })).toBe(true);
  });
});

describe('playing', () => {
  const on = (note: number): PerfEvent => ({ type: 'on', note, key: 60, vel: 90, string: 0 });
  const live = (ev: PerfEvent, tick = 100): EngineEvent => ({ type: 'performed', time: 0, tick, recording: false, ev });

  test('what is played goes out with the place at which it was heard; auditions stay here', () => {
    const notes = performed(
      [live(on(1)), live(on(0x8080_0001)), live(on(0x8000_0001)), { type: 'cycleWrapped' }],
      (tick) => tick - 10,
    );
    expect(notes).toEqual([{ tick: 90, ev: on(1) }, { tick: 90, ev: on(0x8000_0001) }]);
  });
  test('of many bends at once only the last goes out, never across a beginning or an end', () => {
    const bend = (note: number, semis: number): PerfEvent => ({ type: 'bend', note, semis });
    const events = [on(1), bend(1, 0.1), bend(2, 5), bend(1, 0.2), { type: 'off', note: 1 } as const, bend(2, 6)];
    let notes: PlayedNote[] = [];
    new NoteSender((sent) => (notes = sent)).add(performed(events.map((ev) => live(ev)), (tick) => tick), 0);
    expect(notes.map(({ ev }) => ev)).toEqual([on(1), bend(1, 0.2), bend(2, 5), { type: 'off', note: 1 }, bend(2, 6)]);
    expect(essential(notes).map(({ ev }) => ev.type)).toEqual(['on', 'off']);
  });
  test('a beginning goes out at once and takes waiting bends along, which alone go a few at a time', () => {
    const sent: string[][] = [];
    const sender = new NoteSender((notes) => sent.push(notes.map(({ ev }) => ev.type)));
    const play = (now: number, ...evs: PerfEvent[]) => sender.add(evs.map((ev) => ({ tick: 0, ev })), now);
    const bend = (note: number): PerfEvent => ({ type: 'bend', note, semis: 1 });
    play(0, bend(1));
    play(3, bend(1));
    play(5, bend(2));
    play(6, on(3));
    play(8, bend(3));
    play(9);
    play(19);
    play(30);
    expect(sent).toEqual([['bend'], ['bend', 'bend', 'on'], ['bend']]);
    // A second of wild playing, six strings bending in every block of sound.
    sent.length = 0;
    for (let now = 100; now < 1100; now += 8 / 3) play(now, ...[1, 2, 3, 4, 5, 6].map(bend));
    expect(sent.length).toBeLessThan(100);
  });
  test('what was heard before the song stopped never shares a message with what came after', () => {
    const sent: [number | undefined, string[]][] = [];
    const sender = new NoteSender((notes, run) => sent.push([run, notes.map(({ ev }) => ev.type)]));
    const bend: PlayedNote = { tick: 0, ev: { type: 'bend', note: 1, semis: 1 } };
    sender.add([{ tick: 0, ev: on(1) }], 0, 4);
    sender.add([bend], 2, 4);
    sender.add([], 3);
    sender.add([{ tick: 0, ev: on(2) }], 4, 5);
    sender.add([bend], 5, 5);
    sender.add([], 40);
    expect(sent).toEqual([[4, ['on']], [4, ['bend']], [5, ['on']], [5, ['bend']]]);
  });
  test('notes from long ago are not all played at once, but every end arrives', () => {
    const notes = [{ tick: 0, ev: on(1) }, { tick: 900, ev: on(2) }, { tick: 0, ev: { type: 'off', note: 1 } as const }];
    const heard = guestCommands(3, 7, notes, false, (tick) => 1000 - tick);
    expect(heard).toEqual([
      { type: 'guest', player: 3, track: 7, tick: 900, later: false, ev: on(2) },
      { type: 'guest', player: 3, track: 7, tick: 0, later: false, ev: { type: 'off', note: 1 } },
    ]);
    expect(guestCommands(3, 7, notes, true, () => 5000)).toHaveLength(3);
    expect(guestCommands(3, 7, notes, false, () => null)).toHaveLength(3);
  });
  test('a stroke is remembered until its note comes back from the engine', () => {
    const strokes = new Strokes();
    strokes.add(60, true, 100);
    strokes.add(64, true, 103);
    strokes.add(60, false, 130);
    expect(strokes.momentOf({ ...on(1), key: 64 } as PerfEvent, 140)).toBe(103);
    expect(strokes.momentOf(on(2), 140)).toBe(100);
    expect(strokes.momentOf({ type: 'bend', note: 2, semis: 1 }, 140)).toBeNull();
    expect(strokes.momentOf({ type: 'off', note: 2 }, 140)).toBe(130);
    expect(strokes.momentOf({ type: 'off', note: 2 }, 140)).toBeNull();
    // A muted string that made no note, and long after it a real one that nobody announced.
    strokes.add(60, true, 200);
    expect(strokes.momentOf(on(3), 900)).toBeNull();
  });
  test('a silent instrument turns fingers into notes and shows them', () => {
    const heard: PerfEvent[] = [];
    const instrument = new SilentInstrument((ev) => heard.push(ev));
    instrument.touchOn(9, 64.2, 300, 1);
    instrument.touchBend(9, 1.2);
    instrument.touchBend(8, 1);
    const status = emptyStatus();
    instrument.fill(status, [64, 59, 55, 50, 45, 40]);
    expect(heldKeys(status)).toEqual([65]);
    expect(status.strings[0]).toMatchObject({ on: true, key: 64, fret: 0, vel: 127, bend: 1.2 });
    instrument.touchOn(9, 127, 50, 0);
    instrument.touchOff(9);
    instrument.touchOff(9);
    expect(heard.map((ev) => `${ev.type} ${ev.note}`)).toEqual(['on 1', 'bend 1', 'off 1', 'on 2', 'off 2']);
    instrument.fill(status, []);
    expect(heldKeys(status)).toEqual([]);
    expect(status.strings[0]!.on).toBe(false);
  });
});

describe('wishes', () => {
  beforeEach(() => void vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] }));
  afterEach(() => void vi.useRealTimers());
  const mine = project.tracks[1]!.id;
  const knob = (value: number, track = mine): Action => ({ type: 'setMacro', track, index: 0, value });

  test('a drag sends the first and the last position and few in between', () => {
    const sent: [number, Action][] = [];
    const wishes = new Wishes((id, action) => sent.push([id, action]));
    for (let i = 0; i <= 100; i++) {
      wishes.wish(knob(i / 100));
      vi.advanceTimersByTime(4);
    }
    wishes.wish({ type: 'endGesture' });
    const values = sent.map(([, action]) => (action.type === 'setMacro' ? action.value : action.type));
    expect(values[0]).toBe(0);
    expect(values.slice(-2)).toEqual([1, 'endGesture']);
    expect(sent.length).toBeLessThan(12);
    vi.advanceTimersByTime(1000);
    expect(sent.length).toBe(values.length);
  });
  test('something else in between keeps the order', () => {
    const sent: string[] = [];
    const wishes = new Wishes((_, action) => sent.push(action.type));
    wishes.wish(knob(0.1));
    wishes.wish(knob(0.2));
    wishes.wish({ type: 'undo' });
    wishes.wish(knob(0.3));
    vi.advanceTimersByTime(100);
    expect(sent).toEqual(['setMacro', 'setMacro', 'undo', 'setMacro']);
  });
  test('an early change shows at once, and goes back when refused', () => {
    let last = 0;
    const wishes = new Wishes((id) => (last = id));
    const value = () => wishes.ahead(project).tracks[1]!.patch.macros[0];
    const truth = project.tracks[1]!.patch.macros[0];
    expect(wishes.ahead(project)).toBe(project);
    wishes.wish(knob(0.77), true);
    expect(value()).toBe(0.77);
    expect(wishes.ahead(project).tracks[0]).toBe(project.tracks[0]);
    expect(wishes.answered(last, true, project)).toEqual([{ type: 'setMacro', id: mine, index: 0, value: truth }]);
    expect(value()).toBe(truth);
  });
  test('an accepted change stays until the song has it, and not for ever if it never does', () => {
    let last = 0;
    const wishes = new Wishes((id) => (last = id));
    wishes.wish(knob(0.77), true);
    expect(wishes.answered(last, false, project)).toBeNull();
    expect(wishes.ahead(project)).not.toBe(project);
    const arrived = wishes.ahead(project);
    expect(wishes.settle(arrived)).toEqual([{ type: 'setMacro', id: mine, index: 0, value: 0.77 }]);
    expect(wishes.ahead(arrived)).toBe(arrived);
    wishes.wish(knob(0.61), true);
    vi.advanceTimersByTime(100);
    wishes.answered(last, false, project);
    vi.advanceTimersByTime(1100);
    expect(wishes.settle(project)).not.toBeNull();
    expect(wishes.ahead(project)).toBe(project);
  });
  test('without any answer an early change goes back after a few seconds', () => {
    const wishes = new Wishes(() => {});
    wishes.wish(knob(0.77), true);
    vi.advanceTimersByTime(3000);
    expect(wishes.settle(project)).toBeNull();
    expect(wishes.takeLost()).toBe(false);
    vi.advanceTimersByTime(1500);
    expect(wishes.settle(project)).toEqual([expect.objectContaining({ type: 'setMacro', id: mine })]);
    expect(wishes.ahead(project)).toBe(project);
    expect([wishes.takeLost(), wishes.takeLost()]).toEqual([true, false]);
  });
  test('a pedal turns at once, and older positions from the host are not heard meanwhile', () => {
    const { patch } = project.tracks[1]!;
    const wishes = new Wishes(() => {});
    const louder = { ...patch, shape: { ...patch.shape, squash: 0.5 } };
    wishes.wish(knob(0.3), true);
    wishes.wish({ type: 'setSound', track: mine, patch: louder }, true);
    expect(wishes.ahead(project).tracks[1]!.patch).toEqual(louder);
    // The latest wins: the knob was turned again after the sound.
    wishes.wish(knob(0.9), true);
    expect(wishes.ahead(project).tracks[1]!.patch.macros[0]).toBe(0.9);
    expect(wishes.commands().map(({ type }) => type)).toEqual(['setPatch', 'setMacro']);
    expect(wishes.overrules({ type: 'setPatch', id: mine, patch })).toBe(true);
    expect(wishes.overrules({ type: 'setPatch', id: project.tracks[0]!.id, patch })).toBe(false);
    expect(wishes.overrules({ type: 'setTempo', bpm: 100 })).toBe(false);
  });
  test('a large edit goes in portions the host takes, and an enormous one not at all', () => {
    const note = (id: number, bends = 0): Note => ({
      id, start: id, len: 10, key: 60, vel: 90, string: 0, expr: [],
      bends: Array.from({ length: bends }, (_, at) => ({ at, value: -12.345678901234567 })),
    });
    const update = (notes: Note[]): Action => ({ type: 'updateNotes', region: 7, notes });
    expect(portions(update([note(1)]))).toHaveLength(1);
    const many = portions(update(Array.from({ length: 300 }, (_, i) => note(i, 60))))!;
    expect(many.length).toBeGreaterThan(1);
    for (const part of many) expect(JSON.stringify(part).length).toBeLessThan(250 * 1024);
    expect(many.flatMap((part) => (part.type === 'updateNotes' ? part.notes.map(({ id }) => id) : []))).toEqual(Array.from({ length: 300 }, (_, i) => i));

    const ids = Array.from({ length: 9000 }, (_, i) => i);
    const deletions = portions({ type: 'deleteNotes', region: 7, notes: ids })!;
    expect(deletions.map((part) => (part.type === 'deleteNotes' ? part.notes.length : 0))).toEqual([4096, 4096, 808]);

    const sent: number[] = [];
    const wishes = new Wishes((id) => sent.push(id));
    expect(wishes.wish(update([note(1, 9000)]))).toBe(false);
    expect(wishes.wish(update(Array.from({ length: 4000 }, (_, i) => note(i, 60))))).toBe(false);
    expect(sent).toEqual([]);
    expect(wishes.wish({ type: 'deleteNotes', region: 7, notes: ids })).toBe(true);
    expect(new Set(sent).size).toBe(3);
  });
  test('only knobs and faders of one\'s own track are done early', () => {
    expect(isHarmless(knob(1), mine)).toBe(true);
    expect(isHarmless(knob(1, project.tracks[0]!.id), mine)).toBe(false);
    expect(isHarmless(knob(1), null)).toBe(false);
    expect(isHarmless({ type: 'deleteTrack', track: mine }, mine)).toBe(false);
  });
  test('fractions of a tick are rounded, as in one\'s own song', () => {
    expect(rounded({ type: 'moveRegion', region: 3, toTrack: 1, start: 99.6 })).toMatchObject({ start: 100 });
    expect(rounded(knob(0.123))).toEqual(knob(0.123));
  });
});

test('two songs are the same whatever the order of their fields', () => {
  expect(isSame({ a: [1, { b: 2 }], c: null }, { c: null, a: [1, { b: 2 }] })).toBe(true);
  for (const other of [{ a: [1, { b: 3 }], c: null }, { a: [1], c: null }, { a: [1, { b: 2 }] }, { a: { 0: 1, 1: { b: 2 } }, c: null }, null]) {
    expect(isSame({ a: [1, { b: 2 }], c: null }, other)).toBe(false);
  }
});
