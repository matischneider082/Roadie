/** Unit tests for mobile workstation viewports, state transitions, touch geometry, and CSS invariants. */
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { beforeEach, describe, expect, it } from 'vitest';
import type { Studio } from '../src/core/studio';
import { controllerOpen, goAsk, goBack, openController, sheet, showView, toggleController, toggleTuner } from '../src/ui/frame/state';
import { ControllerSlot } from '../src/ui/mobile/ControllerSlot';
import { arrangeSideCollapsed, closeMobileOverlays, mobileMoreOpen, mobilePlayTab, surfaceExpanded } from '../src/ui/mobile/state';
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
    mobilePlayTab.set('sounds');
    surfaceExpanded.set(false);
    mobileMoreOpen.set(false);
    arrangeSideCollapsed.set(false);
  });

  it('keeps controller mutually exclusive with tuner, sheets, ask panel, and views', () => {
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

    toggleController(studio);
    toggleTuner(studio);
    expect([controllerOpen.get(), studio.view.tuner]).toEqual([false, true]);

    toggleController(studio);
    goAsk(studio);
    expect([controllerOpen.get(), askPanel.get(), getSelection().view]).toEqual([false, true, 'play']);
  });

  it('tracks mobile play switcher, expandable surface, More sheet, and collapsed Arrange rail', () => {
    mobilePlayTab.set('sliders');
    surfaceExpanded.set(true);
    mobileMoreOpen.set(true);
    arrangeSideCollapsed.set(true);
    expect([mobilePlayTab.get(), surfaceExpanded.get(), mobileMoreOpen.get(), arrangeSideCollapsed.get()]).toEqual([
      'sliders',
      true,
      true,
      true,
    ]);
    closeMobileOverlays();
    expect(mobileMoreOpen.get()).toBe(false);
  });

  it('renders ControllerSlot cleanly with and without an exit callback', () => {
    const withExit = renderToStaticMarkup(createElement(ControllerSlot, { onExit: () => {} }));
    expect(withExit).toContain('Controller');
    expect(withExit).toContain('Back to Play');
    const standalone = renderToStaticMarkup(createElement(ControllerSlot));
    expect(standalone).toContain('Controller');
    expect(standalone).not.toContain('Back to Play');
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
  it('sets viewport-fit=cover, 100dvh, safe-area insets, and snap-scrolling mobile pedalboard', () => {
    const html = readFileSync(join(root, 'index.html'), 'utf8');
    const appCss = readFileSync(join(root, 'src/ui/App.css'), 'utf8');
    const tokensCss = readFileSync(join(root, 'src/ui/tokens.css'), 'utf8');
    const boardCss = readFileSync(join(root, 'src/ui/board/board.css'), 'utf8');
    expect(html).toContain('viewport-fit=cover');
    expect(appCss).toContain('100dvh');
    expect(tokensCss).toContain('env(safe-area-inset-top');
    expect(tokensCss).toContain('env(safe-area-inset-bottom');
    expect(boardCss).toContain('scroll-snap-type: x mandatory');
  });
});
