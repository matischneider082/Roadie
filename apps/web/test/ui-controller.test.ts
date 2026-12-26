/** Companion Device Controller UI: pure logic, protocol words, SSR component rendering, and SessionCore state flows. */
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vitest';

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
  connectionSummary,
  ControllerView,
  formatAmpRig,
  formatMacroReadout,
  haptic,
  MAX_BPM,
  MIN_BPM,
  pedalSubtitle,
  TapTempo,
  XY_PRESETS,
  xySpringNeutral,
  xyValuesFromPoint,
} from '../src/ui/controller';
import { PedalsDeck } from '../src/ui/controller/PedalsDeck';
import { ShortcutsDeck } from '../src/ui/controller/ShortcutsDeck';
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
});

describe('pedal subtitles and Wave-2 amp cab/mic readiness', () => {
  const { core } = makeStudio();
  const basePatch = core.catalog().patches[0]!;

  it('formats live labels for every stompbox and reports empty slots', () => {
    const dressed = withMotion(withDirt(basePatch, 'fuzz'), 'chorus');
    expect(pedalSubtitle(dressed, 'dirt')).toBe('Fuzz');
    expect(pedalSubtitle(dressed, 'motion')).toBe('Chorus');
    expect(pedalSubtitle(dressed, 'leveler')).toMatch(/%$/);
    expect(pedalSubtitle(dressed, 'echo')).toMatch(/%$/);
    expect(pedalSubtitle(dressed, 'space')).toMatch(/%$/);

    const bare = withMotion(withDirt(basePatch, 'none'), 'none');
    expect(pedalSubtitle(bare, 'dirt')).toBe('Empty');
    expect(pedalSubtitle(bare, 'motion')).toBe('Empty');
  });

  it('appends optional cab and mic names dynamically when present on shape', () => {
    const plain = { ...basePatch.shape, amp: 'tweed' as const };
    expect(formatAmpRig(plain)).toBe('Tweed · Dynamic 57');

    const future = { ...plain, cab: 'open1x12', mic: 'ribbon-121' } as unknown as Patch['shape'];
    expect(formatAmpRig(future)).toBe('Tweed · Open 1x12 · Ribbon 121');

    const noneCab = { ...plain, cab: 'none', mic: 'auto' } as unknown as Patch['shape'];
    expect(formatAmpRig(noneCab)).toBe('Tweed');

    const matchedCab = { ...plain, cab: 'matched', mic: 'none' } as unknown as Patch['shape'];
    expect(formatAmpRig(matchedCab)).toBe('Tweed');
  });
});

describe('quick recall slots and controller helpers', () => {
  const { core } = makeStudio();
  const tracks = core.view.project.tracks;
  const patches = core.catalog().patches;

  it('builds track slots up to 6 and highlights the armed track', () => {
    const slots = buildRecallSlots(tracks, tracks[1]!.id, [], patches, 'tracks');
    expect(slots.length).toBeLessThanOrEqual(6);
    expect(slots.length).toBe(tracks.length);
    expect(slots[0]!.active).toBe(false);
    expect(slots[1]!.active).toBe(true);
    expect(slots[1]!.title).toBe(tracks[1]!.name);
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

    expect(connectionSummary(null)).toEqual({ label: 'Local rig', detail: 'Standalone', live: true, warning: false });
    expect(connectionSummary(controllerJam())).toEqual({ label: 'Sam', detail: '6 ms', live: true, warning: false });
    expect(connectionSummary(controllerJam({ state: 'reconnecting' }))).toMatchObject({ detail: 'Reconnecting', live: false, warning: true });
    expect(connectionSummary(controllerJam({ me: { ...controllerJam().me!, muted: true } }))).toMatchObject({ detail: 'Muted by host', live: false, warning: true });

    expect(() => haptic(12)).not.toThrow();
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
    expect(htmlStandalone).toContain('Local rig');
    expect(htmlStandalone).toContain('Standalone');
    expect(htmlStandalone).toContain('Pedals');
    expect(htmlStandalone).toContain('Shortcuts');
    expect(htmlStandalone).toContain('XY Pad');
    expect(htmlStandalone).toContain('Exit');
    for (const unit of PEDALS) expect(htmlStandalone).toContain(unit.name);

    const live = makeStudio(controllerJam());
    const htmlLive = renderWith(live.studio, createElement(ControllerView));
    expect(htmlLive).toContain('Sam');
    expect(htmlLive).toContain('6 ms');
    expect(htmlLive).toContain('Leave');
  });

  it('renders PedalsDeck, ShortcutsDeck, XYPadDeck, and controller Door without errors', () => {
    const { studio } = makeStudio(controllerJam());
    const track = studio.view.project.tracks[0]!;

    const pedalsHtml = renderWith(studio, createElement(PedalsDeck, { track }));
    expect(pedalsHtml).toContain('Tone &amp; Rig');
    expect(pedalsHtml).toContain('Leveler');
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
