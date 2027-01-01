/** Unit tests for mobile workstation viewports, state transitions, touch geometry, and CSS invariants. */
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { beforeEach, describe, expect, it, vi } from 'vitest';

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

import type { Jam } from '../src/core/jam';
import { StudioProvider } from '../src/core/react';
import type { Studio } from '../src/core/studio';
import { controllerOpen, goAsk, goBack, openController, sheet, showView, toggleController, toggleTuner } from '../src/ui/frame/state';
import { playShows } from '../src/ui/board/pedals';
import { MobileTopBar } from '../src/ui/mobile/MobileTopBar';
import { paneOf, panesFor, showPane } from '../src/ui/mobile/panes';
import { arrangeSideCollapsed, closeMobileOverlays, mobileMoreOpen, phonePart } from '../src/ui/mobile/state';
import { follow, landing, meaning } from '../src/ui/mobile/swipe';
import { isPhoneViewport, isTabletViewport } from '../src/ui/mobile/viewport';
import { pianoKeys } from '../src/ui/play/keyShape';
import { getSelection, setSelection } from '../src/ui/selection';
import { askPanel } from '../src/ui/store';
import { centsX, scaleShape, stringY } from '../src/ui/tuner/drawScale';

const root = join(import.meta.dirname, '..');

describe('mobile and tablet viewport classification', () => {
  it('treats portrait phones and short landscape phones as phone viewports', () => {
    for (const [w, h] of [[320, 568], [360, 780], [390, 844], [799, 1024], [667, 375], [844, 390], [932, 430]] as const) {
      expect(isPhoneViewport(w, h), `${w}x${h}`).toBe(true);
      expect(isTabletViewport(w, h), `${w}x${h}`).toBe(false);
    }
  });
  it('treats 800..1179px tall viewports as tablet and 1180+ as desktop', () => {
    for (const [w, h] of [[800, 600], [820, 1180], [1024, 768], [1179, 720]] as const) {
      expect(isPhoneViewport(w, h), `${w}x${h}`).toBe(false);
      expect(isTabletViewport(w, h), `${w}x${h}`).toBe(true);
    }
    for (const [w, h] of [[1180, 720], [1536, 864]] as const) {
      expect(isPhoneViewport(w, h), `${w}x${h}`).toBe(false);
      expect(isTabletViewport(w, h), `${w}x${h}`).toBe(false);
    }
  });
});

describe('controller slot and mobile UI stores', () => {
  /** Minimal studio double for testing frame view/controller/tuner transitions. */
  const pretend = () => {
    const studio = {
      view: { tuner: false },
      status: { state: 'stopped' },
      openTuner: () => void (studio.view = { tuner: true }),
      closeTuner: () => void (studio.view = { tuner: false }),
    };
    return studio as unknown as Studio;
  };

  beforeEach(() => {
    controllerOpen.set(false);
    sheet.set(null);
    askPanel.set(false);
    setSelection({ view: 'play' });
    phonePart.set('play');
    playShows.set('sounds');
    mobileMoreOpen.set(false);
    arrangeSideCollapsed.set(false);
  });

  it('keeps controller mutually exclusive with sheets, ask panel, and views', () => {
    const studio = pretend();
    sheet.set('guitar');
    askPanel.set(true);
    studio.openTuner();
    openController(studio);
    expect([controllerOpen.get(), studio.view.tuner, sheet.get(), askPanel.get()]).toEqual([true, false, null, false]);

    goBack(studio);
    expect(controllerOpen.get()).toBe(false);

    toggleController(studio);
    expect(controllerOpen.get()).toBe(true);
    showView(studio, 'arrange');
    expect([controllerOpen.get(), getSelection().view]).toEqual([false, 'arrange']);

    // It has the tuner where its pads are, and Escape takes one thing away at a time.
    toggleController(studio);
    toggleTuner(studio);
    expect([controllerOpen.get(), studio.view.tuner]).toEqual([true, true]);
    goBack(studio);
    expect([controllerOpen.get(), studio.view.tuner]).toEqual([true, false]);

    goAsk(studio);
    expect([controllerOpen.get(), askPanel.get(), getSelection().view]).toEqual([false, true, 'play']);
  });

  it('closes the Controls sheet when the view changes', () => {
    mobileMoreOpen.set(true);
    closeMobileOverlays();
    expect(mobileMoreOpen.get()).toBe(false);
  });

  it('puts every pedal in front, and out of the way what lies over the one before', () => {
    const studio = pretend();
    const front = () => paneOf(studio.view.tuner, getSelection().view, playShows.get(), phonePart.get());
    for (const { value } of [...panesFor(null), ...panesFor(null).toReversed()]) {
      sheet.set('guitar');
      askPanel.set(true);
      mobileMoreOpen.set(true);
      showPane(studio, value);
      expect(front()).toBe(value);
      expect([sheet.get(), askPanel.get(), mobileMoreOpen.get()], value).toEqual([null, false, false]);
    }
  });

  it('keeps the pedal in front while Roadie is asked', () => {
    const studio = pretend();
    showPane(studio, 'sliders');
    showPane(studio, 'mix');
    goAsk(studio);
    expect(paneOf(studio.view.tuner, getSelection().view, playShows.get(), phonePart.get())).toBe('mix');
  });

  it('begins the row with Create, which a guest does not have', () => {
    expect(paneOf(false, 'create', 'sounds', 'play')).toBe('create');
    expect(panesFor(null)[0]!.value).toBe('create');
    expect(panesFor({} as Jam).map(({ value }) => value)).not.toContain('create');
  });
});

describe('a finger on the pedals', () => {
  it('waits until it is clear where the finger goes', () => {
    expect(meaning(6, 5)).toBeNull();
    expect(meaning(-14, 4)).toBe('swipe');
    expect(meaning(4, 14)).toBe('other');
    // A list that is pushed a little askew still scrolls.
    expect(meaning(12, 11)).toBe('other');
  });
  it('brings the next pedal after a third of the way or a flick, and stays otherwise', () => {
    expect(landing(-130, 0, 377, false)).toBe(1);
    expect(landing(130, 0, 377, false)).toBe(-1);
    expect(landing(-60, -0.1, 377, false)).toBe(0);
    expect(landing(-40, -0.8, 377, false)).toBe(1);
    expect(landing(-12, -0.8, 377, false)).toBe(0);
  });
  it('stays when the finger flicks back, and at the ends', () => {
    expect(landing(-200, 0.6, 377, false)).toBe(0);
    expect(landing(-300, -1, 377, true)).toBe(0);
    expect(follow(-100, false)).toBe(-100);
    expect(follow(-100, true)).toBe(-20);
  });
});

describe('mobile touch geometry', () => {
  it('gives portrait phones one wide finger-sized octave of piano keys while keeping 2 and 3 octaves on wider screens', () => {
    for (const width of [320, 360, 390]) {
      const keys = pianoKeys(width, 200, 26, 48);
      const whites = keys.filter((k) => !k.black);
      expect(whites, `${width}px`).toHaveLength(8);
      expect(whites[0]!.width, `${width}px`).toBeGreaterThanOrEqual(40);
    }
    expect(pianoKeys(844, 180, 26, 48).filter((k) => !k.black)).toHaveLength(15);
    expect(pianoKeys(1180, 260, 26, 48).filter((k) => !k.black)).toHaveLength(15);
    expect(pianoKeys(1536, 260, 26, 48).filter((k) => !k.black)).toHaveLength(22);
  });

  it('keeps the 6-string tuner scale readable and centered on portrait and landscape phones without changing desktop', () => {
    for (const [width, height] of [[320, 210], [360, 240], [390, 260]] as const) {
      const shape = scaleShape({ width, height }, { nut: 46, letters: 18, margin: 16, words: 82, size: 15 });
      expect(shape.cent, `${width}x${height}`).toBeGreaterThan(1.1);
      expect(centsX(shape, -50), `${width}x${height}`).toBeGreaterThan(shape.nut + 10);
      expect(centsX(shape, 50), `${width}x${height}`).toBeLessThan(shape.end - 10);
      expect(stringY(shape, 1)).toBeGreaterThan(shape.top);
      expect(stringY(shape, 6)).toBeLessThan(shape.bottom);
    }
    const landscape = scaleShape({ width: 844, height: 150 }, { nut: 46, letters: 18, margin: 16, words: 88, size: 15 });
    expect(landscape.middle).toBe(422);
    expect(landscape.top).toBe(22);
    expect(stringY(landscape, 1)).toBeGreaterThan(landscape.top);
    expect(stringY(landscape, 6)).toBeLessThan(landscape.bottom);

    const desktop = scaleShape({ width: 1180, height: 334 }, { nut: 84, letters: 38, margin: 28, words: 111, size: 19 });
    expect(desktop.middle).toBe(590);
    expect(desktop.clear).toBe(22);
  });
});

describe('mobile viewport and CSS invariants', () => {
  it('sets viewport-fit=cover, 100dvh, safe-area insets, a swipe-friendly pedalboard, and legible nav/amp controls', () => {
    const html = readFileSync(join(root, 'index.html'), 'utf8');
    const appCss = readFileSync(join(root, 'src/ui/App.css'), 'utf8');
    const tokensCss = readFileSync(join(root, 'src/ui/tokens.css'), 'utf8');
    const boardCss = readFileSync(join(root, 'src/ui/board/board.css'), 'utf8');
    const mobileCss = readFileSync(join(root, 'src/ui/mobile/mobile.css'), 'utf8');
    expect(html).toContain('viewport-fit=cover');
    expect(appCss).toContain('100dvh');
    expect(tokensCss).toContain('env(safe-area-inset-top');
    expect(tokensCss).toContain('env(safe-area-inset-bottom');
    expect(boardCss).not.toContain('scroll-snap-type: x');
    expect(boardCss).toContain('.board-amp-header .board-unit-kind.button');
    expect(boardCss).toContain('outline: 2px solid var(--ivory);');
    expect(mobileCss).toContain('.mobile-nav-bar');
    expect(mobileCss).toContain('.mobile-nav-step');
    expect(mobileCss).toContain('[data-more-after]');
  });

  it('says in MobileTopBar that an AI app may edit the song, or has lost it, and nothing otherwise', () => {
    const renderBar = (live: { state: { status: 'off' } | { status: 'live'; project: string } | { status: 'lost' } } | null) =>
      renderToStaticMarkup(createElement(StudioProvider, {
        studio: {
          subscribe: () => () => {},
          view: { project: { name: 'Sketch', tempo: 96, timeSig: { num: 4, den: 4 } }, canUndo: false, undoLabel: null },
          status: { state: 'stopped' },
          jam: null,
          live,
          dispatch: () => {},
        } as unknown as Studio,
        children: createElement(MobileTopBar),
      }));
    expect(renderBar({ state: { status: 'off' } })).not.toMatch(/AI app|MCP/);
    const live = renderBar({ state: { status: 'live', project: 'web-0123456789abcdef01234567' } });
    expect(live).toMatch(/can edit/);
    // The code by which the app tells this tab from another one.
    expect(live).toContain('An AI app can read and change this song. Tab code: 234567.');
    expect(renderBar({ state: { status: 'lost' } })).toContain('AI app lost');
  });
});
