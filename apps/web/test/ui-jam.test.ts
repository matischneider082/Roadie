/** A guest's side of the interface: what it says at the door, inside and after the end, and what it lets them touch. */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { granted, isSilent, isWithoutInputs, mayDo, type Jam, type JamPlayer, type JamWhy } from '../src/core/jam';
import type { Action, Patch } from '../src/core/model';
import { SessionCore } from '../src/core/session';
import { byName, MUTED } from '../src/core/jam/words';
import { Timeline } from '../src/ui/arrange/timeline';
import { xOf } from '../src/ui/arrange/axis';
import { TOP_H } from '../src/ui/arrange/drawTimeline';
import { commandFor, SHORTCUTS } from '../src/ui/frame/shortcuts';
import { sheet, toggleTuner } from '../src/ui/frame/state';
import { PLAY_HERE } from '../src/ui/jam/links';
import { doorWords, isNo, turnedAwayUntil, waitedFor } from '../src/ui/jam/doorWords';
import { wordsFor } from '../src/ui/frame/words';
import { keysFor } from '../src/ui/jam/keys';
import { connection, news, ownRights, ownRightsInFull, shortState, timing, whoIsHere } from '../src/ui/jam/peopleWords';
import { roomFor } from '../src/ui/jam/room';
import { withSound, type Sounds } from '../src/ui/jam/soundsBefore';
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
    ['wrongLink', null], ['noSecret', null], ['movedElsewhere', 'back'],
  ];
  it.each(endings)('after "%s" says what happened and offers the one button that helps', (why, does) => {
    const words = doorWords({ ...known, state: 'ended', why, host: 'Sam', message: 'Sam says something.' });
    expect(words.action?.does ?? null).toBe(does);
    expect(words.heading.length).toBeGreaterThan(5);
    expect(words.text).toMatch(/\.$/);
    expect(words.heading + words.text).not.toMatch(/!|undefined|null/);
  });
  it('puts a heading over every reason not to be let in yet that fits it', () => {
    for (const message of [
      'The session is full. Eight people can play together.',
      'Too many people are at the door. Try again in a minute.',
      // Nothing to do with how many there are.
      'Another page or device here is already asking. The host has to answer that one first.',
    ]) {
      expect(doorWords({ ...known, state: 'refused', why: 'full', message })).toMatchObject({ heading: 'You cannot come in yet', text: message });
    }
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
  it('says what Roadie is, that nothing is installed, and what to do', () => {
    for (const controller of [false, true]) {
      const { text } = doorWords({ ...known, host: 'Sam', controller });
      expect(text).toContain('Roadie is a free music workstation. Nothing to install, no account.');
      expect(text).toMatch(/Type a name, so that Sam knows (who|which device) is at the door\./);
      // Said to somebody who has had the page open for ten seconds.
      expect(text).not.toMatch(/\brig\b|shortcut/);
    }
  });
  it('says to keep the page open, and when nobody can be asked, that this is so', () => {
    const waiting = { ...known, state: 'waiting', name: 'Ana', host: 'Sam' } as const;
    for (const controller of [false, true]) {
      expect(doorWords({ ...waiting, controller }).text).toMatch(/^You asked as Ana\. Keep this page open/);
      const cut = doorWords({ ...waiting, controller, message: "Trying to reach Sam's computer again." });
      expect(cut).toMatchObject({ heading: "Trying to reach Sam's computer again", action: { label: 'Try now', does: 'now' }, heat: 'warming' });
      expect(cut.text).toContain('Ana');
    }
    expect(doorWords({ ...waiting, host: null, message: "Trying to reach the host's computer again." }).heading).toBe("Trying to reach the host's computer again");
  });
  it('calls a lost connection what the people inside call it, and says how long the place is kept', () => {
    const words = doorWords({ ...known, state: 'reconnecting', name: 'Ana', host: 'Sam', canAsk: false });
    expect(words).toMatchObject({ heading: 'Connecting again', action: { label: 'Try now', does: 'now' }, heat: 'warming' });
    expect(words.text).toMatch(/Sam's computer.*kept for ten minutes\./);
  });
  it('says at the end where the music went', () => {
    for (const why of ['left', 'sessionEnded'] as const) {
      expect(doorWords({ ...known, state: 'ended', why, host: 'Sam' }).text).toContain("What was recorded stays in Sam's song. Ask Sam for a copy.");
      expect(doorWords({ ...known, state: 'ended', why }).text).toContain("stays in the host's song. Ask the host for a copy.");
    }
  });
  it('says how to come back to whoever left without the link', () => {
    const left = { ...known, state: 'ended', why: 'left', host: 'Sam' } as const;
    expect(doorWords({ ...left, canAsk: false }).text).toContain('To come back, open the link you were sent once more.');
    expect(doorWords(left).text).not.toContain('link');
  });
  it('does not blame the link where the page may have lost it', () => {
    const { heading, text } = doorWords({ ...known, state: 'refused', why: 'noSecret', canAsk: false });
    expect(heading).toBe('Open the invitation once more');
    expect(text).toBe('This page does not have the whole link. Open the link you were sent, or ask for a new one.');
  });
  it('says from when on asking makes sense again, where the host\'s computer turns the same device away', () => {
    const no = { ...known, state: 'refused', why: 'notNow', host: 'Sam', message: 'Sam says not now.' } as const;
    const at = new Date(2026, 11, 31, 20, 44, 10).getTime();
    // To the minute after, so that it is true.
    const time = new Date(2026, 11, 31, 20, 45).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
    expect(doorWords({ ...no, turnedAwayUntil: at }).text).toBe(`Sam says not now. This device can ask again from ${time} on.`);
    expect(doorWords(no).text).toBe('Sam says not now.');
    expect(doorWords({ ...no, state: 'ended', why: 'removed', turnedAwayUntil: at }).text).toBe(`If that was a mistake, this device can ask to come back from ${time} on.`);
    // After a reload inside there is no link left to ask with, and the one they were sent is turned away as well.
    const without = { ...no, canAsk: false, turnedAwayUntil: at };
    expect(doorWords({ ...without, state: 'ended', why: 'removed' }).text).toBe(`If that was a mistake, open the link you were sent once more, from ${time} on.`);
    expect(doorWords(without).text).toBe(`Sam says not now. To try again, open the link you were sent once more, from ${time} on.`);
  });
  it('knows that asking in the meantime does not make it longer, and that only a no of the host counts', () => {
    const minutes = (n: number) => n * 60_000;
    expect(turnedAwayUntil(null, minutes(3))).toBe(minutes(13));
    expect(turnedAwayUntil(minutes(13), minutes(9))).toBe(minutes(13));
    expect(turnedAwayUntil(minutes(13), minutes(14))).toBe(minutes(24));
    expect(isNo({ why: 'notNow', message: 'Sam says not now.' })).toBe(true);
    expect(isNo({ why: 'removed', message: null })).toBe(true);
    expect(isNo({ why: 'notNow', message: 'Nobody has answered. Ask Sam, then try again.' })).toBe(false);
    expect(isNo({ why: 'full', message: 'The session is full.' })).toBe(false);
  });
  it('tells how long somebody has been waiting', () => {
    expect([0, 20_400, 65_000, 299_900].map(waitedFor)).toEqual(['0:00', '0:20', '1:05', '4:59']);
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

/** The whole list is for a song of one's own. */
describe('the keys that a guest is told about', () => {
  afterEach(() => vi.unstubAllGlobals());
  const called = ([key, , where]: (typeof SHORTCUTS)[number]) => (where ? `${where}: ${key}` : key);
  const keys = (me: Partial<JamPlayer>, everyoneTransport = false, sound: Jam['sound'] = 'here', inSmallWindow = false) =>
    keysFor({ me: { ...ana, ...me }, settings: { ...settings, everyoneTransport }, sound }, inSmallWindow).map(called);
  /** What a guest does in Arrange, on a track of their own. The clipboard, the sections and several blocks at once are for the owner. */
  const BLOCKS = [
    ...['Left, Right', 'Ctrl + D', 'Delete', 'Enter', 'Escape'].map((key) => `Arrange: ${key}`),
    ...['Left, Right', 'Up, Down', 'Shift + Up, Down', 'Shift + Left, Right', '+, -', 'Enter', 'Ctrl + A', 'Delete', 'Escape'].map((key) => `Notes of a block: ${key}`),
  ];
  const OWN = ['K', '1, 2, 3', '1 to 6', 'T', 'Up, Down', 'N', '?', ...BLOCKS];

  it('are those that somebody may use', () => {
    vi.stubGlobal('isSecureContext', true);
    expect(keys({})).toEqual(OWN);
    // To be quiet for a while takes nothing away from what they may do.
    expect(keys({ muted: true })).toEqual(OWN);
    expect(keys({}, true)).toEqual(['Space', 'Enter or ,', ...OWN]);
    const [first, ...others] = BLOCKS;
    expect(keys({ rights: 'change' })).toEqual([
      'C', 'K', 'Ctrl + Z', 'Ctrl + Shift + Z', '1, 2, 3', '1 to 6', 'T', 'Up, Down', 'N', '?',
      'Mix: M, Shift + M', first, 'Arrange: Alt + Up, Down', ...others,
    ]);
    expect(keys({ rights: 'listen' })).toEqual(['K', '1, 2, 3', 'Up, Down', '?']);
  });
  it('leave out only what belongs to the computer of the host, for somebody who may do everything', () => {
    vi.stubGlobal('isSecureContext', true);
    const ofTheHost = [
      'Shift + R', '0', 'S', 'Ctrl + S', 'Create: Ctrl + Enter',
      ...['Shift + arrows', 'Ctrl + A', 'Ctrl + C, Ctrl + X', 'Ctrl + V', 'M'].map((key) => `Arrange: ${key}`),
    ];
    const all = SHORTCUTS.map(called).filter((key) => !ofTheHost.includes(key));
    expect(keys({ rights: 'change' }, true)).toEqual(all);
  });
  it('leave out the views, the pedalboard and the tuner in a small window, which has none of them', () => {
    vi.stubGlobal('isSecureContext', true);
    expect(keys({}, true, 'here', true)).toEqual(['Space', 'Enter or ,', 'K', 'Up, Down', 'N', '?']);
    expect(keys({ rights: 'change' }, false, 'here', true)).toEqual(['C', 'K', 'Ctrl + Z', 'Ctrl + Shift + Z', 'Up, Down', 'N', '?']);
  });
  it('leave out the click and the tuner on a plain link, where neither can be had', () => {
    vi.stubGlobal('isSecureContext', false);
    expect(keys({}, false, 'atTheHost')).toEqual(['1, 2, 3', '1 to 6', 'Up, Down', 'N', '?', ...BLOCKS]);
  });
});

describe('the help of a guest', () => {
  afterEach(() => vi.unstubAllGlobals());
  const inTheBars = (me: Partial<JamPlayer>, sound: Jam['sound'] = 'here', isTight = false) =>
    wordsFor('play', { me: { ...ana, ...me }, settings, sound }, { isTight }).slice(1).flatMap(({ words }) => words.map(([word]) => word));

  it('explains only what stands in their bars', () => {
    vi.stubGlobal('isSecureContext', true);
    expect(inTheBars({})).toEqual(['Click', 'Main', 'Tuner']);
    expect(inTheBars({ rights: 'change' })).toEqual(['Cycle', 'Click', 'Main', 'Tuner']);
    expect(inTheBars({ rights: 'listen' })).toEqual(['Click', 'Main']);
    // Without Capture there is always room for the volume.
    expect(inTheBars({}, 'here', true)).toEqual(['Click', 'Main', 'Tuner']);
    // Their device is silent, and the link brings neither MIDI nor a microphone.
    vi.stubGlobal('isSecureContext', false);
    expect(inTheBars({}, 'atTheHost')).toEqual([]);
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
  it('on a phone they are about what can be done on a phone', () => {
    const words = (me: Partial<JamPlayer>, everyoneTransport = false) =>
      [ownRights(jam(me, everyoneTransport), true), ownRightsInFull(jam(me, everyoneTransport), true)];
    expect(words({})).toEqual(['You can play', 'You can play and choose your sound. Sam starts and stops the song.']);
    expect(words({}, true)).toEqual(['You can play', 'You can play, choose your sound, and start and stop the song.']);
    const elsewhere = 'On a tablet or a computer you can change the whole song.';
    expect(words({ rights: 'change' })).toEqual(['You can play', `You can play and choose your sound. Sam starts and stops the song. ${elsewhere}`]);
    expect(words({ rights: 'change' }, true)).toEqual(['You can play', `You can play, choose your sound, and start, stop and record the song. ${elsewhere}`]);
    expect(words({ rights: 'listen' })).toEqual(['You can listen', 'You can listen. Sam can let you play.']);
  });
  it('a guest who is muted reads the same truth on both kinds of link', () => {
    for (const text of [MUTED, ownRightsInFull(jam({ muted: true })), ownRightsInFull(jam({ muted: true }), true)]) {
      expect(text).toContain('The others do not hear you.');
      // On "Same Wi-Fi" they hear themselves through the host's speakers, or not at all.
      expect(text).not.toContain('yourself');
    }
  });
  it('are read aloud by their names, with who is the host and what is the matter with whom', () => {
    const mira: JamPlayer = { ...ana, id: 1, name: 'Mira', rights: 'change' };
    const others = ['Bo', 'Chioma', 'Dee', 'Emil'].map((name, i): JamPlayer => ({ ...ana, id: i + 3, name }));
    const here = (players: JamPlayer[], me: Partial<JamPlayer> = {}) => whoIsHere({ ...jam(me), players });
    expect(here([mira, ana])).toBe('2 people in this session: Ana (you), Mira (the host). You can play.');
    expect(here([mira, ana, { ...others[0]!, link: 'away' }])).toBe('3 people in this session: Ana (you), Mira (the host), Bo (away). You can play.');
    expect(here([mira, ana, ...others])).toBe('6 people in this session: Ana (you), Mira (the host), Bo, Chioma and 2 more. You can play.');
    // Somebody whose connection fails is not among the "2 more".
    expect(here([mira, ana, ...others.slice(0, 3), { ...others[3]!, link: 'poor' }])).toContain('Emil (slow connection), Bo and 2 more.');
  });
  it('are news to somebody who does not see them: being in, what one may do, and that the connection is gone', () => {
    expect(news(jam({}))).toBe("You are in Sam's song. You can play.");
    expect(news({ ...jam({}), host: null })).toBe("You are in the host's song. You can play.");
    expect(news(jam({ rights: 'change' }))).toBe("You are in Sam's song. You can change the song.");
    expect(news(jam({ rights: 'change' }), true)).toBe("You are in Sam's song. You can play.");
    expect(news({ ...jam({}), state: 'reconnecting' })).toBe('Connecting again. Nothing can be changed until Sam is back.');
    expect(news({ ...jam({}), state: 'reconnecting' }, true)).toBe("Connecting again. Waiting for Sam's computer.");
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

describe('the line of people', () => {
  // How wide the words beside the rings are: "Ana, You can play", "Mira, Host", and six others.
  const two = [84, 45];
  const eight = [...two, 100, 52, 30, 36, 44, 60];
  it('has the names of all where there is room for them', () => {
    expect(roomFor(244, two)).toEqual({ named: 2, shown: 2 });
    expect(roomFor(900, eight)).toEqual({ named: 8, shown: 8 });
  });
  it('has the others as rings where there is not, and counts who is left', () => {
    expect(roomFor(406, eight)).toEqual({ named: 2, shown: 5 });
    expect(roomFor(600, eight)).toEqual({ named: 2, shown: 8 });
  });
  it('gives up the name of the host before the host, and shortens the own name for them', () => {
    expect(roomFor(224, two)).toEqual({ named: 1, shown: 2 });
    expect(roomFor(241, eight)).toEqual({ named: 1, shown: 3 });
    const long = [220, ...eight.slice(1)];
    for (let width = 180; width < 700; width++) {
      const { named, shown } = roomFor(width, long);
      expect(shown).toBeGreaterThanOrEqual(2);
      expect(named).toBeGreaterThanOrEqual(1);
      expect(named).toBeLessThanOrEqual(shown);
    }
  });
  it('has only rings where a name would be two letters, and still the host and the number of the others', () => {
    expect(roomFor(125, eight)).toEqual({ named: 0, shown: 2 });
    expect(roomFor(140, eight)).toEqual({ named: 0, shown: 3 });
    expect(roomFor(70, two)).toEqual({ named: 0, shown: 2 });
    expect(roomFor(20, eight)).toEqual({ named: 0, shown: 1 });
  });
  it('is fine with nobody else there', () => {
    expect(roomFor(150, [84])).toEqual({ named: 1, shown: 1 });
    expect(roomFor(100, [84])).toEqual({ named: 1, shown: 1 });
    expect(roomFor(50, [])).toEqual({ named: 0, shown: 0 });
  });
});

describe('the way back to a sound', () => {
  const patch = (name: string, knob = 0.5) => ({ id: name.toLowerCase(), name, macros: [knob] }) as unknown as Patch;
  /** `sounds[i]` came after `ms[i]`. What the button leads back to. */
  const after = (...steps: [ms: number, sound: Patch][]) => {
    let at = 0;
    let sounds: Sounds = { now: steps[0]![1], since: 0, before: [] };
    for (const [ms, sound] of steps) sounds = withSound(sounds, structuredClone(sound), (at += ms));
    return sounds.before.at(-1) ?? null;
  };
  it('leads past all that were only tried, to the one before them', () => {
    expect(after([0, patch('A')])).toBeNull();
    expect(after([0, patch('A')], [900, patch('B')])).toEqual(patch('A'));
    expect(after([0, patch('A')], [900, patch('B')], [2000, patch('C')], [59_000, patch('D')])).toEqual(patch('A'));
  });
  it('keeps what was done to the sound, by whomever', () => {
    expect(after([0, patch('A')], [500, patch('A', 0.9)], [900, patch('B')], [100, patch('B', 0.1)])).toEqual(patch('A', 0.9));
    // The preset under the same name is not that sound.
    expect(after([0, patch('A', 0.9)], [900, patch('B')], [900, patch('A')])).toEqual(patch('A', 0.9));
  });
  it('is over when one has gone back, with the button or an arrow', () => {
    expect(after([0, patch('A', 0.9)], [900, patch('B')], [900, patch('A', 0.9)])).toBeNull();
    expect(after([0, patch('A')], [900, patch('B')], [900, patch('A')], [900, patch('A', 0.2)])).toBeNull();
  });
  it('leads to a sound that was played for a while, and from there to the one before that', () => {
    const steps: [number, Patch][] = [[0, patch('A')], [900, patch('B')], [61_000, patch('C')], [900, patch('D')]];
    expect(after(...steps)).toEqual(patch('B'));
    expect(after(...steps, [900, patch('B')])).toEqual(patch('A'));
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
    expect(sent).toEqual([]);
    // The cycle and the place where the song plays. A tap asks for them, and the answer says who may.
    t.tap(at(10));
    t.tap(at(TOP_H - 10));
    expect(sent.map(({ type }) => type)).toEqual(['setCycle', 'seek']);
    for (const x of [200, xOf(t.axis, session.view.project.cycle.end)]) {
      expect(t.dragStart({ ...at(10), x }, { x: x - 60, y: 10 })).toBe('pan');
      t.dragEnd({ x: 0, y: 0 }, false);
    }
    expect(sent).toHaveLength(2);
  });
  it('a region of one\'s own moves in time but not to somebody else\'s track', () => {
    const mine = tracks().find(({ regions }) => regions.length > 0)!;
    const { t } = timeline(mine.id, { song: false, transport: false });
    setSelection({ region: mine.regions[0]!.id });
    expect(t.dragStart(at(lane(mine.id)), at(lane(mine.id)))).toBe('object');
    t.drag({ x: 600, y: lane(mine.id) + rowH });
    t.dragEnd({ x: 0, y: 0 }, false);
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
