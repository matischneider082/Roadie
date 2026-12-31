/** Companion Device Controller UI: pure logic, protocol words, SSR component rendering, and SessionCore state flows. */
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { afterEach, describe, expect, it, vi } from 'vitest';

// Client-only hooks in core/react.tsx omit getServerSnapshot; mirror getSnapshot for Node SSR smoke renders.
vi.mock('react', async (importOriginal) => {
  const actual = await importOriginal<typeof import('react')>();
  return {
    ...actual,
    useSyncExternalStore: <T,>(
      subscribe: (onStoreChange: () => void) => () => void,
      getSnapshot: () => T,
      getServerSnapshot?: () => T,
    ) => actual.useSyncExternalStore(subscribe, getSnapshot, getServerSnapshot ?? getSnapshot),
  };
});
import { granted, isControllerMode, mayDo, type Jam, type JamPlayer } from '../src/core/jam';
import type { Action, Patch, SessionView } from '../src/core/model';
import { StudioProvider } from '../src/core/react';
import { SessionCore } from '../src/core/session';
import { emptyStatus } from '../src/core/status';
import type { Studio } from '../src/core/studio';
import { MACRO, PEDALS, withDirt, withMotion } from '../src/ui/board/pedals';
import {
  buildRecallSlots,
  chooseAxis,
  connectionSummary,
  ControllerView,
  formatAmpRig,
  formatMacroReadout,
  haptic,
  MAX_BPM,
  MIN_BPM,
  pedalSubtitle,
  TapTempo,
  whatStops,
  whyStopped,
  XY_PRESETS,
  xySpringNeutral,
  xyValuesFromPoint,
} from '../src/ui/controller';
import { PedalsDeck } from '../src/ui/controller/PedalsDeck';
import { ShortcutsDeck } from '../src/ui/controller/ShortcutsDeck';
import { keepScreenOn, type ScreenState } from '../src/ui/controller/useWakeLock';
import { XYPadDeck } from '../src/ui/controller/XYPadDeck';
import { Door } from '../src/ui/jam/Door';
import { doorWords } from '../src/ui/jam/doorWords';
import { ownRights, ownRightsInFull, shortState } from '../src/ui/jam/peopleWords';
import { coreModule } from './support/core';

/** Build a lightweight fake Studio backed by a real SessionCore for component render & action tests. */
function makeStudio(jam: Jam | null = null) {
  const core = new SessionCore(coreModule);
  core.dispatch({ type: 'newProject', template: 'slowSoul' });
  const dispatched: Action[] = [];
  const listeners = new Set<() => void>();
  const catalog = core.catalog();
  const dispatch = (action: Action) => {
    dispatched.push(action);
    core.dispatch(action);
    for (const fn of listeners) fn();
  };
  const studio = {
    catalog,
    get view(): SessionView {
      return core.view;
    },
    status: emptyStatus(),
    audio: { state: 'running' as const },
    link: { state: 'unsupported' as const, message: '', ports: [] },
    jam,
    tuner: {
      state: { open: false, source: 'guitar' as const, reading: null, message: null, mic: 'idle' as const },
      subscribe: () => () => {},
    },
    ai: {
      state: { designer: null },
      subscribe: () => () => {},
      open: async () => {},
    },
    instruments: new Map(),
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    playheadTick: () => 0,
    dispatch,
    openTuner() {
      dispatch({ type: 'setTuner', open: true });
    },
    closeTuner() {
      dispatch({ type: 'setTuner', open: false });
    },
  } as unknown as Studio;
  return { studio, core, dispatched };
}

/** Build a controller Jam object for live companion tests. */
function controllerJam(overrides: Partial<Jam> = {}): Jam {
  const settings = { rights: 'play', everyoneTransport: false, timing: 'auto' } as const;
  const host: JamPlayer = {
    id: 1, name: 'Sam', color: '#f3e3c3', track: 1, rights: 'change',
    muted: false, makesSound: true, link: 'good', delayMs: 0, later: false,
  };
  const me: JamPlayer = {
    id: 2, name: 'iPad', color: '#9fdcd0', track: null, rights: 'control',
    muted: false, makesSound: false, link: 'good', delayMs: 6, later: false,
  };
  const state = overrides.state ?? 'joined';
  const actualMe = overrides.me !== undefined ? overrides.me : me;
  return {
    state,
    message: null,
    why: null,
    host: 'Sam',
    name: 'iPad',
    me: actualMe,
    players: [host, ...(actualMe ? [actualMe] : [])],
    settings,
    rights: actualMe?.rights ?? 'control',
    may: mayDo(state, actualMe, settings),
    granted: granted(actualMe, settings),
    delay: 6,
    mode: 'rightAway',
    sound: 'atTheHost',
    controller: true,
    canAsk: false,
    join: vi.fn(),
    leave: vi.fn(),
    ...overrides,
  };
}

describe('TapTempo', () => {
  it('computes moving average BPM across multiple taps', () => {
    const tapper = new TapTempo();
    expect(tapper.tap(1000)).toBeNull();
    expect(tapper.count).toBe(1);
    // 500 ms interval = 120 BPM.
    expect(tapper.tap(1500)).toBe(120);
    expect(tapper.tap(2000)).toBe(120);
    expect(tapper.count).toBe(3);
  });

  it('resets after a long pause and ignores bounce taps below 150 ms', () => {
    const tapper = new TapTempo();
    expect(tapper.tap(0)).toBeNull();
    expect(tapper.tap(600)).toBe(100);
    // Accidental double-bounce 40 ms later keeps previous BPM.
    expect(tapper.tap(640)).toBe(100);
    // Pause longer than 2.2 seconds starts a fresh tap streak.
    expect(tapper.tap(4000)).toBeNull();
    expect(tapper.count).toBe(1);
    expect(tapper.tap(4500)).toBe(120);
  });

  it('clamps extreme speeds into 30..300 BPM', () => {
    const fast = new TapTempo();
    fast.tap(0);
    expect(fast.tap(155)).toBe(MAX_BPM);

    const slow = new TapTempo();
    slow.tap(0);
    expect(slow.tap(2100)).toBe(MIN_BPM);
  });
});

describe('XY pad geometry and spring return', () => {
  const rect = { left: 100, top: 200, width: 400, height: 200 };

  it('maps pointer coordinates with Y increasing upwards and clamps outside bounds', () => {
    expect(xyValuesFromPoint(100, 400, rect)).toEqual({ x: 0, y: 0 });
    expect(xyValuesFromPoint(500, 200, rect)).toEqual({ x: 1, y: 1 });
    expect(xyValuesFromPoint(300, 300, rect)).toEqual({ x: 0.5, y: 0.5 });
    expect(xyValuesFromPoint(-50, 999, rect)).toEqual({ x: 0, y: 0 });
    expect(xyValuesFromPoint(999, -50, rect)).toEqual({ x: 1, y: 1 });
  });

  it('returns sound usual values or 0.5 neutral for spring mode', () => {
    const pair = XY_PRESETS[0]!;
    expect(xySpringNeutral([0.7, 0.25, 0.1, 0.2, 0.3, 0.4], pair)).toEqual({ x: 0.25, y: 0.7 });
    expect(xySpringNeutral(null, pair)).toEqual({ x: 0.5, y: 0.5 });
    expect(formatMacroReadout(MACRO.drive, 0.642)).toBe('Drive 64');
  });

  it('springs back to where the finger found it when nobody knows the values of the sound itself', () => {
    const pair = XY_PRESETS[0]!;
    expect(xySpringNeutral(null, pair, { x: 0.2, y: 0.9 })).toEqual({ x: 0.2, y: 0.9 });
    expect(xySpringNeutral([0.7, 0.25, 0.1, 0.2, 0.3, 0.4], pair, { x: 0.2, y: 0.9 })).toEqual({ x: 0.25, y: 0.7 });
  });

  it('swaps the two knobs when one is chosen that the other way already has', () => {
    const knobs = { x: MACRO.drive, y: MACRO.tone };
    expect(chooseAxis(knobs, 'x', MACRO.echo)).toEqual({ x: MACRO.echo, y: MACRO.tone });
    expect(chooseAxis(knobs, 'x', MACRO.tone)).toEqual({ x: MACRO.tone, y: MACRO.drive });
    expect(chooseAxis(knobs, 'y', MACRO.drive)).toEqual({ x: MACRO.tone, y: MACRO.drive });
    expect(chooseAxis(knobs, 'y', MACRO.tone)).toEqual(knobs);
  });

  it('knows which knob moves nothing, because its pedal is off or its place is empty', () => {
    const base = makeStudio().core.catalog().patches[0]!;
    const sound = withMotion(base, 'chorus');
    expect(whatStops(sound, MACRO.space)).toBeNull();
    expect(whatStops({ ...sound, bypass: { ...sound.bypass, space: true } }, MACRO.space)).toEqual({ command: 'stomp6' });
    expect(whatStops({ ...sound, bypass: { ...sound.bypass, amp: true } }, MACRO.drive)).toEqual({ command: 'stomp3' });
    expect(whatStops(withMotion(base, 'none'), MACRO.motion)).toEqual({ empty: 'motion' });
    expect(whatStops(withMotion(base, 'none'), MACRO.tone)).toBeNull();
  });
});

describe('pedal subtitles and Wave-2 amp cab/mic readiness', () => {
  const { core } = makeStudio();
  const basePatch = core.catalog().patches[0]!;

  it('formats live labels for every stompbox and reports empty slots', () => {
    const dressed = withMotion(withDirt(basePatch, 'fuzz'), 'chorus');
    expect(pedalSubtitle(dressed, 'dirt')).toBe('Fuzz');
    expect(pedalSubtitle(dressed, 'motion')).toBe('Chorus');
    expect(pedalSubtitle(dressed, 'leveler')).toMatch(/%$/);
    // This sound has an echo that is on and stands at nothing.
    expect(pedalSubtitle(dressed, 'echo')).toBe('Turned down');
    expect(pedalSubtitle(dressed, 'space')).toMatch(/%$/);

    const bare = withMotion(withDirt(basePatch, 'none'), 'none');
    expect(pedalSubtitle(bare, 'dirt')).toBe('Add dirt');
    expect(pedalSubtitle(bare, 'motion')).toBe('Add motion');
  });

  it('names only the amp on its pad, and says when a pedal is on and turned all the way down', () => {
    const rig = { ...basePatch, shape: { ...basePatch.shape, amp: 'tweed' as const, mic: 'ribbon121' as const, squash: 0 } };
    expect(pedalSubtitle(rig, 'amp')).toBe('Tweed');
    expect(pedalSubtitle(rig, 'leveler')).toBe('Turned down');
    const with_ = (macro: number, value: number) =>
      ({ ...withMotion(rig, 'chorus'), macros: rig.macros.map((usual, i) => (i === macro ? value : usual)) as Patch['macros'] });
    expect(pedalSubtitle(with_(MACRO.echo, 0), 'echo')).toBe('Turned down');
    expect(pedalSubtitle(with_(MACRO.echo, 0.01), 'echo')).toBe('1%');
    expect(pedalSubtitle(with_(MACRO.space, 0.004), 'space')).toBe('Turned down');
    expect(pedalSubtitle(with_(MACRO.motion, 0), 'motion')).toBe('Turned down');
    expect(pedalSubtitle(with_(MACRO.motion, 0.5), 'motion')).toBe('Chorus');
  });

  it('formats canonical cab and mic names and hides inactive mics on direct cabs', () => {
    const plain = { ...basePatch.shape, amp: 'tweed' as const, cab: 'matched' as const, mic: 'dynamic57' as const };
    expect(formatAmpRig(plain)).toBe('Tweed · Close dynamic');

    const custom = { ...plain, cab: 'combo1x12Tweed' as const, mic: 'ribbon121' as const };
    expect(formatAmpRig(custom)).toBe('Tweed · 1x12 open tweed · Soft ribbon');

    const directCab = { ...plain, cab: 'direct' as const, mic: 'ribbon121' as const };
    expect(formatAmpRig(directCab)).toBe('Tweed · Direct');
  });
});

describe('quick recall slots and controller helpers', () => {
  const { core } = makeStudio();
  const tracks = core.view.project.tracks;
  const patches = core.catalog().patches;

  it('has a slot for every track and highlights the armed one, also beyond the sixth', () => {
    const slots = buildRecallSlots(tracks, tracks[1]!.id, [], patches, 'tracks');
    expect(slots.length).toBe(tracks.length);
    expect(slots[0]!.active).toBe(false);
    expect(slots[1]!.active).toBe(true);
    expect(slots[1]!.title).toBe(tracks[1]!.name);

    const eight = Array.from({ length: 8 }, (_, i) => ({ ...tracks[0]!, id: 100 + i, name: `Track ${i + 1}` }));
    const all = buildRecallSlots(eight, 107, [], patches, 'tracks');
    expect(all).toHaveLength(8);
    expect(all.filter((slot) => slot.active).map((slot) => slot.title)).toEqual(['Track 8']);
  });

  it('does not say the same name twice on one pad', () => {
    const [first] = tracks;
    const same = { ...first!, name: first!.patch.name };
    const renamed = { ...first!, id: 99, name: 'Verse keys' };
    const slots = buildRecallSlots([same, renamed], null, [], patches, 'tracks');
    expect(slots.map((slot) => slot.detail)).toEqual(['', first!.patch.name]);
  });

  it('prioritizes saved mySounds before factory sounds in sounds recall mode', () => {
    const custom: Patch = { ...patches[0]!, id: 'custom-lead', name: 'My Lead' };
    const slots = buildRecallSlots(tracks, tracks[0]!.id, [custom], patches, 'sounds');
    expect(slots).toHaveLength(6);
    expect(slots[0]!.id).toBe('custom-lead');
    expect(slots[0]!.title).toBe('My Lead');
    expect(new Set(slots.map((slot) => slot.id)).size).toBe(6);
  });

  it('detects controller mode, summarizes connection status, and guards haptics safely', () => {
    expect(isControllerMode(null)).toBe(false);
    expect(isControllerMode(controllerJam())).toBe(true);
    expect(isControllerMode(controllerJam({ me: { ...controllerJam().me!, rights: 'play' }, rights: 'play' }))).toBe(false);

    expect(connectionSummary(null)).toEqual({ label: 'This device only', detail: 'How to connect', live: false, warning: false });
    expect(connectionSummary(controllerJam())).toEqual({ label: 'Sam', detail: 'Good connection', live: true, warning: false });
    expect(connectionSummary(controllerJam({ state: 'reconnecting' }))).toMatchObject({ detail: 'Connecting again', live: false, warning: true });
    expect(connectionSummary(controllerJam({ me: { ...controllerJam().me!, muted: true } }))).toMatchObject({ detail: 'Muted for now', live: false, warning: true });
    expect(connectionSummary(controllerJam({ host: null })).label).toBe('The host');

    expect(() => haptic(12)).not.toThrow();
  });

  it('says in full why no pad answers, and nothing while they do', () => {
    expect(whyStopped(null)).toBeNull();
    expect(whyStopped(controllerJam())).toBeNull();
    expect(whyStopped(controllerJam({ state: 'reconnecting' }))).toEqual({
      title: 'Connecting again',
      text: 'Nothing can be changed until Sam is back.',
    });
    const muted = whyStopped(controllerJam({ me: { ...controllerJam().me!, muted: true } }));
    expect(muted?.title).toBe('Sam has muted you for now');
    expect(muted?.text).toContain('Sam');
  });

  it('provides plain controller wording for door and people views', () => {
    const known = { state: 'naming', message: null, why: null, host: 'Sam', name: 'iPad', canAsk: true, controller: true } as const;
    expect(doorWords(known).heading).toBe('Connect to Sam as a controller');
    expect(doorWords({ ...known, state: 'waiting' }).heading).toBe('Waiting for Sam to let this controller in');

    const jam = controllerJam();
    expect(ownRights(jam)).toBe('Control rig');
    expect(ownRightsInFull(jam)).toContain("Sam's pedalboard");
    expect(shortState(jam.me!)).toBe('Control rig');
  });
});

describe('controller UI rendering and SessionCore state flows', () => {
  const renderWith = (studio: Studio, child: ReturnType<typeof createElement>) =>
    renderToStaticMarkup(createElement(StudioProvider, { studio, children: child }));

  it('renders ControllerView cleanly in both standalone and live companion modes', () => {
    const standalone = makeStudio(null);
    const htmlStandalone = renderWith(standalone.studio, createElement(ControllerView, { onExit: () => {} }));
    expect(htmlStandalone).toContain('This device only');
    // Written as everywhere else in Roadie.
    expect(htmlStandalone).toContain('<small>bpm</small>');
    expect(htmlStandalone).toContain('How to connect');
    expect(htmlStandalone).toContain('Pedals');
    expect(htmlStandalone).toContain('Shortcuts');
    expect(htmlStandalone).toContain('XY pad');
    expect(htmlStandalone).toContain('Exit');
    for (const unit of PEDALS) expect(htmlStandalone).toContain(unit.name);

    const live = makeStudio(controllerJam());
    const htmlLive = renderWith(live.studio, createElement(ControllerView));
    expect(htmlLive).toContain('Sam');
    expect(htmlLive).toContain('Good connection');
    expect(htmlLive).not.toContain('6 ms');
    expect(htmlLive).toContain('Leave');
  });

  it('has one way out: Exit where the controller is only a view, Leave where it is all there is', () => {
    const player = controllerJam({ me: { ...controllerJam().me!, rights: 'change', track: 1 } });
    const asView = renderWith(makeStudio(player).studio, createElement(ControllerView, { onExit: () => {} }));
    expect(asView).toContain('ctrl-exit');
    expect(asView).not.toContain('leave-button');
    const paired = renderWith(makeStudio(controllerJam()).studio, createElement(ControllerView));
    expect(paired).toContain('leave-button');
    expect(paired).not.toContain('ctrl-exit');
  });

  it('writes its words as the rest of Roadie does', () => {
    const { studio } = makeStudio();
    const track = studio.view.project.tracks[0]!;
    const pages = [
      renderWith(studio, createElement(ControllerView, { onExit: () => {} })),
      renderWith(studio, createElement(ShortcutsDeck, { track })),
      renderWith(studio, createElement(XYPadDeck, { track })),
    ].join('');
    for (const word of ['macro', 'behavior', 'On note', 'XY Pad', 'Tone &amp; Rig', 'Standalone', 'locked', 'on the rig']) {
      expect(pages).not.toContain(word);
    }
    expect(pages).toContain('Start when I play');
    expect(pages).toContain('When you let go');
    expect(pages).toContain('The pad stays where you leave it.');
    // Two pairs of the same arrows, and the track often has the name of its sound.
    expect(pages).toMatch(/Track 1 of \d/);
    expect(pages).toMatch(/>Sound<\/span><h2[^>]*>/);
  });

  it('renders PedalsDeck, ShortcutsDeck, XYPadDeck, and controller Door without errors', () => {
    const { studio } = makeStudio(controllerJam());
    const track = studio.view.project.tracks[0]!;

    const pedalsHtml = renderWith(studio, createElement(PedalsDeck, { track }));
    expect(pedalsHtml).toContain('Tone and rig');
    expect(pedalsHtml).toContain('Leveller');
    expect(pedalsHtml).toContain('Space');

    const shortcutsHtml = renderWith(studio, createElement(ShortcutsDeck, { track }));
    expect(shortcutsHtml).toContain(track.patch.name);
    expect(shortcutsHtml).toContain('Capture');
    expect(shortcutsHtml).toContain('Tap tempo');
    expect(shortcutsHtml).toContain('Panic');
    expect(shortcutsHtml).toContain('Quick recall');

    const xyHtml = renderWith(studio, createElement(XYPadDeck, { track }));
    expect(xyHtml).toContain('Drive × Tone');
    expect(xyHtml).toContain('Latch');
    expect(xyHtml).toContain('Spring');

    const namingJam = controllerJam({ state: 'naming', me: null, canAsk: true });
    const namingStudio = makeStudio(namingJam).studio;
    const doorHtml = renderWith(namingStudio, createElement(Door));
    expect(doorHtml).toContain('Connect to Sam as a controller');
    expect(doorHtml).toContain('Connect as a controller');
  });

  it('drives standalone rig controls against SessionCore cleanly', () => {
    const { studio } = makeStudio(null);
    const first = studio.view.project.tracks[0]!;
    expect(studio.view.armed).toBe(first.id);

    // Toggle stomp6 (Space) via runRemote.
    const beforeBypass = first.patch.bypass.space;
    studio.dispatch({ type: 'runRemote', command: 'stomp6' });
    expect(studio.view.project.tracks[0]!.patch.bypass.space).toBe(!beforeBypass);

    // XY pad macro sweep + endGesture groups cleanly for Undo.
    studio.dispatch({ type: 'setMacro', track: first.id, index: MACRO.drive, value: 0.82 });
    studio.dispatch({ type: 'setMacro', track: first.id, index: MACRO.tone, value: 0.34 });
    studio.dispatch({ type: 'endGesture' });
    expect(studio.view.project.tracks[0]!.patch.macros[MACRO.drive]).toBeCloseTo(0.82);
    expect(studio.view.project.tracks[0]!.patch.macros[MACRO.tone]).toBeCloseTo(0.34);

    // Tap tempo sets BPM and track switcher arms the next track.
    studio.dispatch({ type: 'setTempo', bpm: 128 });
    studio.dispatch({ type: 'armNeighbour', offset: 1 });
    expect(studio.view.project.tempo).toBe(128);
    expect(studio.view.armed).toBe(studio.view.project.tracks[1]!.id);
  });
});

describe('keeping the screen on', () => {
  /** A page that is seen, in a browser that answers as the test says, or that cannot be asked at all. */
  const browser = (request?: () => Promise<unknown>) => {
    const page = Object.assign(new EventTarget(), { visibilityState: 'visible' });
    vi.stubGlobal('document', page);
    vi.stubGlobal('navigator', request ? { wakeLock: { request } } : {});
    vi.useFakeTimers();
    return page;
  };
  /** What the browser gives when it says yes. */
  const lock = () => Object.assign(new EventTarget(), { release: vi.fn(async () => {}) });
  const settle = () => vi.advanceTimersByTimeAsync(0);
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it('says at once when the browser has no way to do it, as on a plain http address', () => {
    browser();
    const said: ScreenState[] = [];
    keepScreenOn((state) => said.push(state));
    expect(said).toEqual(['missing']);
  });

  it('holds the lock until the page is left', async () => {
    const held = lock();
    browser(async () => held);
    const said: ScreenState[] = [];
    const letGo = keepScreenOn((state) => said.push(state));
    await settle();
    expect(said).toEqual(['awake']);
    letGo();
    await settle();
    expect(held.release).toHaveBeenCalledTimes(1);
  });

  it('gives a browser that wants a touch first the time for one before it says no', async () => {
    let touched = false;
    const page = browser(async () => {
      if (!touched) throw new DOMException('not yet', 'NotAllowedError');
      return lock();
    });
    const said: ScreenState[] = [];
    keepScreenOn((state) => said.push(state));
    await vi.advanceTimersByTimeAsync(1000);
    expect(said).toEqual([]);
    touched = true;
    page.dispatchEvent(new Event('pointerup'));
    await vi.advanceTimersByTimeAsync(60_000);
    expect(said).toEqual(['awake']);
  });

  it('says so when it is refused, as to save the battery, and takes it back once it is allowed', async () => {
    let isSaving = true;
    const page = browser(async () => {
      if (isSaving) throw new DOMException('low battery', 'NotAllowedError');
      return lock();
    });
    const said: ScreenState[] = [];
    keepScreenOn((state) => said.push(state));
    await settle();
    page.dispatchEvent(new Event('pointerup'));
    await settle();
    expect(said).toEqual(['refused']);
    isSaving = false;
    page.dispatchEvent(new Event('pointerup'));
    await settle();
    expect(said).toEqual(['refused', 'awake']);
  });

  it('says so in time even when nobody touches the screen', async () => {
    browser(async () => {
      throw new DOMException('low battery', 'NotAllowedError');
    });
    const said: ScreenState[] = [];
    keepScreenOn((state) => said.push(state));
    await vi.advanceTimersByTimeAsync(10_000);
    expect(said).toEqual(['refused']);
  });

  it('asks again when the page comes back, and does not go round in circles when the lock never lasts', async () => {
    const locks: ReturnType<typeof lock>[] = [];
    const page = browser(async () => {
      locks.push(lock());
      return locks.at(-1);
    });
    const said: ScreenState[] = [];
    keepScreenOn((state) => said.push(state));
    await vi.advanceTimersByTimeAsync(5000);

    page.visibilityState = 'hidden';
    locks[0]!.dispatchEvent(new Event('release'));
    page.dispatchEvent(new Event('visibilitychange'));
    await settle();
    expect(locks).toHaveLength(1);
    page.visibilityState = 'visible';
    page.dispatchEvent(new Event('visibilitychange'));
    await settle();
    expect(locks).toHaveLength(2);

    await vi.advanceTimersByTimeAsync(5000);
    for (let i = 1; i < 6; i++) {
      locks[i]?.dispatchEvent(new Event('release'));
      await settle();
    }
    expect(locks.length).toBeLessThan(5);
    expect(said.at(-1)).toBe('refused');
  });
});
