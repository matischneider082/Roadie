/** A guest's side of the interface: what it says at the door, inside and after the end, and what it lets them touch. */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { granted, isSilent, isWithoutInputs, mayDo, type Jam, type JamPlayer, type JamWhy } from '../src/core/jam';
import type { Action } from '../src/core/model';
import { SessionCore } from '../src/core/session';
import { byName } from '../src/core/jam/words';
import { Timeline } from '../src/ui/arrange/timeline';
import { xOf } from '../src/ui/arrange/axis';
import { TOP_H } from '../src/ui/arrange/drawTimeline';
import { commandFor } from '../src/ui/frame/shortcuts';
import { sheet, toggleTuner } from '../src/ui/frame/state';
import { PLAY_HERE } from '../src/ui/jam/links';
import { doorWords } from '../src/ui/jam/doorWords';
import { connection, ownRights, ownRightsInFull, shortState, timing } from '../src/ui/jam/peopleWords';
import { clearSelection, getSelection, setSelection } from '../src/ui/selection';
import { askPanel } from '../src/ui/store';
import type { Studio } from '../src/core/studio';
import { coreModule } from './support/core';

// Exercise the public exit without carrying a session address into the player.
it('offers guests the same player as the website', () => {
  expect(PLAY_HERE).toBe('https://getroadie.cloud/play/');
});

// Describe a guest who has not yet chosen a name.
const known = { state: 'naming', message: null, why: null, host: null, name: '', canAsk: true } as const;
const ana: JamPlayer = {
  id: 2, name: 'Ana', color: '#9fdcd0', track: 7, rights: 'play', muted: false, makesSound: true, link: 'good', delayMs: 5, later: false,
};
const settings = { rights: 'play', everyoneTransport: false, timing: 'auto' } as const;

describe('the door', () => {
  it('says who invites as soon as that is known', () => {
    expect(doorWords(known).heading).toBe('You are invited to play');
    expect(doorWords({ ...known, host: 'Sam' }).heading).toBe('Sam invites you to play');
    expect(doorWords({ ...known, state: 'waiting', name: 'Ana', host: 'Sam' })).toMatchObject({
      heading: 'Waiting for Sam to let you in',
      action: { does: 'cancel' },
      heat: 'warming',
    });
  });

  const endings: [JamWhy, string | null][] = [
    ['notNow', 'join'], ['full', 'join'], ['unreachable', 'join'], ['lost', 'join'], ['removed', 'join'], ['left', 'join'],
    ['sessionEnded', 'own'], ['mismatch', 'reload'], ['misbehaved', 'reload'], ['otherVersion', 'reload'],
    ['wrongLink', null], ['noSecret', null], ['movedElsewhere', null],
  ];
  it.each(endings)('after "%s" says what happened and offers the one button that helps', (why, does) => {
    const words = doorWords({ ...known, state: 'ended', why, host: 'Sam', message: 'Sam says something.' });
    expect(words.action?.does ?? null).toBe(does);
    expect(words.heading.length).toBeGreaterThan(5);
    expect(words.text).toMatch(/\.$/);
    expect(words.heading + words.text).not.toMatch(/!|undefined|null/);
  });
  it('does not offer to ask again when this page no longer has the link', () => {
    for (const why of ['notNow', 'unreachable', 'lost', 'removed'] as const) {
      expect(doorWords({ ...known, state: 'ended', why, canAsk: false }).action).toBeNull();
    }
    expect(doorWords({ ...known, state: 'ended', why: 'left', canAsk: false }).action?.does).toBe('own');
  });
  it.each([...endings.map(([why]) => why), 'paused' as JamWhy])('and then says after "%s" what to do instead', (why) => {
    for (const message of ['Sam says something.', null]) {
      const { action, text } = doorWords({ ...known, state: 'ended', why, host: 'Sam', message, canAsk: false });
      expect(action !== null || /open the (whole )?link|Ask Sam for a new one|Go on there/i.test(text), text).toBe(true);
      // Nothing to press must not sound as if there were.
      if (!action) expect(text).not.toContain('you can ask');
      expect(text).not.toMatch(/undefined|null|false|^ | $/);
    }
  });
  it('shows what a newer host says about reasons this page does not know', () => {
    const words = doorWords({ ...known, state: 'ended', why: 'paused' as JamWhy, message: 'Back in five minutes.' });
    expect(words.text).toBe('Back in five minutes.');
  });
  it('calls the host by name', () => {
    expect(byName("The host's computer cannot be reached.", 'Sam')).toBe("Sam's computer cannot be reached.");
    expect(byName('Ask the host for a new one.', 'Sam')).toBe('Ask Sam for a new one.');
    expect(byName('Ask the host for a new one.', null)).toBe('Ask the host for a new one.');
  });
});

describe('a guest on a plain address', () => {
  afterEach(() => vi.unstubAllGlobals());
  const jam = { sound: 'atTheHost' } as Jam;
  const studio = () => {
    const opened: string[] = [];
    return { opened, jam, view: { tuner: false }, openTuner: () => void opened.push('tuner'), closeTuner: () => {} } as unknown as Studio & { opened: string[] };
  };
  it('has no tuner to open, because there is no guitar and no microphone for it', () => {
    vi.stubGlobal('isSecureContext', false);
    const guest = studio();
    toggleTuner(guest);
    expect(guest.opened).toEqual([]);
    vi.stubGlobal('isSecureContext', true);
    toggleTuner(guest);
    expect(guest.opened).toEqual(['tuner']);
  });
  it('is told apart from one on a secure page, and from an app of one\'s own', () => {
    vi.stubGlobal('isSecureContext', false);
    expect([isWithoutInputs(jam), isWithoutInputs(null)]).toEqual([true, false]);
    expect([isSilent(jam), isSilent({ ...jam, sound: 'here' }), isSilent(null)]).toEqual([true, false, false]);
  });
});

describe('the people', () => {
  const jam = (me: Partial<JamPlayer>, everyoneTransport = false): Pick<Jam, 'state' | 'host' | 'me' | 'settings'> => ({
    state: 'joined', host: 'Sam', me: { ...ana, ...me }, settings: { ...settings, everyoneTransport },
  });

  it('own rights are in words, short and in full', () => {
    expect(ownRights(jam({}))).toBe('You can play');
    expect(ownRights(jam({}, true))).toBe('You can play, start and stop');
    expect(ownRights(jam({ rights: 'change' }))).toBe('You can change the song');
    expect(ownRights(jam({ rights: 'listen' }))).toBe('You can listen');
    expect(ownRights(jam({ muted: true }))).toBe('Muted for now');
    expect(ownRightsInFull(jam({}))).toContain('Sam starts and stops it.');
    expect(ownRightsInFull(jam({ rights: 'change' }, true))).toContain('You can start and stop it too.');
  });
  it('others are described by what matters most about them', () => {
    expect(shortState({ ...ana, link: 'away', muted: true })).toBe('Away');
    expect(shortState({ ...ana, muted: true })).toBe('Muted');
    expect(shortState({ ...ana, rights: 'listen' })).toBe('Listening');
    expect(shortState({ ...ana, link: 'poor' })).toBe('Slow connection');
    expect(shortState(ana)).toBe('');
    expect(connection({ ...ana, id: 1 })).toBe('Host');
    expect(timing({ mode: 'oneLoopLater' })).toContain('one round later');
  });
  it('buttons stay while the connection is gone or the host has muted this guest', () => {
    const me = { ...ana, rights: 'change', muted: true } as const;
    const all = { ...settings, everyoneTransport: true };
    expect(mayDo('reconnecting', me, all)).toMatchObject({ play: false, transport: false, song: false });
    expect(granted(me, all)).toMatchObject({ play: true, transport: true, record: true, song: true });
    expect(granted(null, all)).toMatchObject({ play: false, transport: false });
  });
});

describe('the timeline of somebody else\'s song', () => {
  const session = new SessionCore(coreModule);
  let sent: Action[];
  /** Of the timeline that was made last. */
  let rowH = 0;
  const timeline = (mine: number, rights: { song: boolean; transport: boolean }) => {
    sent = [];
    const opened: number[] = [];
    const t = new Timeline({
      song: 'jam',
      get view() {
        return session.view;
      },
      dispatch: (action) => void sent.push(action),
      seek: (tick) => void sent.push({ type: 'seek', tick }),
      openEditor: (region) => void opened.push(region),
      allows: (what) => (typeof what === 'number' ? rights.song || what === mine : rights[what]),
    });
    t.resize(1200, 700);
    rowH = t.rowH;
    return { t, opened };
  };
  const tracks = () => session.view.project.tracks;
  const lane = (track: number) => TOP_H + (tracks().findIndex(({ id }) => id === track) + 0.5) * rowH;
  const at = (y: number) => ({ id: 1, x: 200, y, kind: 'mouse', shift: false, ctrl: false }) as const;

  beforeEach(() => {
    session.dispatch({ type: 'newProject', template: 'slowSoul' });
    clearSelection();
  });

  it('can be looked at, and only the own track can be changed', () => {
    const theirs = tracks().find(({ regions }) => regions.length > 0)!;
    const mine = tracks().find(({ id }) => id !== theirs.id)!;
    const { t, opened } = timeline(mine.id, { song: false, transport: false });
    t.tap(at(lane(theirs.id)));
    t.tap(at(lane(theirs.id)));
    expect(getSelection().region).toBe(theirs.regions[0]!.id);
    expect(opened).toEqual([]);
    expect(t.hold(at(lane(theirs.id)))).toBe(false);
    expect(t.dragStart(at(lane(theirs.id)), { x: 260, y: lane(theirs.id) })).toBe('pan');
    t.drag({ x: 500, y: lane(theirs.id) });
    t.dragEnd({ x: 0, y: 0 }, false);
    // The cycle and the place where the song plays.
    t.tap(at(10));
    t.tap(at(TOP_H - 10));
    for (const x of [200, xOf(t.axis, session.view.project.cycle.end)]) {
      expect(t.dragStart({ ...at(10), x }, { x: x - 60, y: 10 })).toBe('pan');
      t.dragEnd({ x: 0, y: 0 }, false);
    }
    expect(sent).toEqual([]);
  });
  it('a region of one\'s own moves in time but not to somebody else\'s track', () => {
    const mine = tracks().find(({ regions }) => regions.length > 0)!;
    const { t } = timeline(mine.id, { song: false, transport: false });
    setSelection({ region: mine.regions[0]!.id });
    expect(t.dragStart(at(lane(mine.id)), at(lane(mine.id)))).toBe('object');
    t.drag({ x: 600, y: lane(mine.id) + rowH });
    const moves = sent.flatMap((action) => (action.type === 'moveRegion' ? [action] : []));
    expect(moves.length).toBeGreaterThan(0);
    expect(moves.every(({ toTrack }) => toTrack === mine.id)).toBe(true);
  });
  it('with the right to change the song everything works as in one\'s own', () => {
    const theirs = tracks().find(({ regions }) => regions.length > 0)!;
    const { t, opened } = timeline(-1, { song: true, transport: true });
    t.tap(at(lane(theirs.id)));
    t.tap(at(lane(theirs.id)));
    expect(opened).toEqual([theirs.regions[0]!.id]);
    t.tap(at(10));
    t.tap(at(TOP_H - 10));
    expect(sent.map(({ type }) => type)).toEqual(['setCycle', 'seek']);
  });
});

it('keys for what guests cannot have do nothing', () => {
  const asked: string[] = [];
  const studio = {
    jam: {}, view: { tuner: false }, saveFile: () => asked.push('save'), dispatch: ({ type }: Action) => asked.push(type),
  } as unknown as Studio;
  const press = (key: string, more = {}) =>
    commandFor({ key, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...more })?.(studio);
  sheet.set(null);
  askPanel.set(false);
  press('s');
  press('s', { ctrlKey: true });
  press('R', { shiftKey: true });
  expect(asked).toEqual([]);
  expect(askPanel.get()).toBe(false);
  press('r');
  expect(asked).toEqual(['toggleRecord']);
});
