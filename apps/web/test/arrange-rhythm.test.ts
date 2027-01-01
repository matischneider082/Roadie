/** Regression tests for "Tidy timing" on the selected region: its workflow and UI controls. */
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { renderToStaticMarkup } from 'react-dom/server';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Note, Quantize, Region } from '../src/core/model';
import { StudioProvider, useView } from '../src/core/react';
import { ActionBar, MidiRhythmBar, TidyPanel, TransposePanel } from '../src/ui/arrange/ActionBar';
import { buildMidiRhythmApply, clampGrid, clampUnit, DEFAULT_MIDI_ROLL, midiRhythmState } from '../src/ui/arrange/rhythm';
import { TestRig } from './support/core';
import { installDomShim, makeRigStudio, ShimElement, ShimEvent } from './support/dom';

/** Construct a minimal MIDI note fixture for UI tests. */
const makeNote = (id: number, start: number, key = 60): Note => ({
  id,
  start,
  len: 360,
  key,
  vel: 84,
  string: 0,
  bends: [],
  expr: [],
});

/** Construct a minimal region fixture for UI state and SSR markup assertions. */
const makeRegion = (changes: Partial<Region> = {}): Region => ({
  id: 10,
  start: 0,
  len: 3840,
  contentLen: 3840,
  name: 'Keys',
  muted: false,
  quantize: { grid: 0, strength: 0.85, swing: 0 },
  transpose: 0,
  notes: [makeNote(1, 55, 60), makeNote(2, 535, 64)],
  ...changes,
});

describe('"Tidy timing" state and bounds', () => {
  const off: Quantize = { grid: 0, strength: 0.85, swing: 0 };

  it('guards empty selection, empty regions, and muted regions clearly as MIDI', () => {
    const none = midiRhythmState(null, off);
    expect(none.canEdit).toBe(false);
    expect(none.canApply).toBe(false);
    expect(none.statusText).toContain('MIDI');

    const empty = midiRhythmState(makeRegion({ notes: [] }), off);
    expect(empty.canEdit).toBe(false);
    expect(empty.canApply).toBe(false);
    expect(empty.statusText).toBe('No MIDI notes in this block');
    expect(buildMidiRhythmApply(1, makeRegion({ notes: [] }), { grid: 480, strength: 1, swing: 0 })).toBeNull();

    const muted = midiRhythmState(makeRegion({ muted: true }), off);
    expect(muted.canEdit).toBe(false);
    expect(muted.canApply).toBe(false);
    expect(muted.statusText).toBe('Unmute the block to tidy its timing');
    expect(buildMidiRhythmApply(1, makeRegion({ muted: true }), { grid: 480, strength: 1, swing: 0 })).toBeNull();
  });

  it('builds a bounded region-scoped tidyTrack action and clamps invalid inputs', () => {
    expect(clampUnit(Number.NaN, 0.5)).toBe(0.5);
    expect(clampUnit(2.5, 0.5)).toBe(1);
    expect(clampUnit(-1, 0.5)).toBe(0);
    expect(clampGrid(-10)).toBe(0);
    expect(clampGrid(5)).toBe(30);
    expect(clampGrid(99_999)).toBe(3840);

    const region = makeRegion({ start: 3840, len: 3840 });
    expect(buildMidiRhythmApply(2, region, off)).toBeNull();
    expect(buildMidiRhythmApply(2, region, { grid: 480, strength: 2.0, swing: -0.5 })).toEqual({
      type: 'tidyTrack',
      track: 2,
      from: 3840,
      to: 7680,
      tidy: {
        quantize: { grid: 480, strength: 1, swing: 0 },
        roll: DEFAULT_MIDI_ROLL,
        behind: 0,
        dropTouches: false,
      },
      copy: false,
    });
  });

  it('supports clearing a previously saved non-destructive quantize setting', () => {
    const legacy: Quantize = { grid: 480, strength: 0.7, swing: 0.2 };
    const clearing = midiRhythmState(makeRegion({ quantize: { ...legacy, grid: 0 } }), legacy);
    expect(clearing.clearingLegacy).toBe(true);
    expect(clearing.canApply).toBe(true);
    expect(clearing.applyLabel).toBe('Clear');
  });

  it('disables editing and apply when region.len is zero or negative', () => {
    const zeroLen = makeRegion({ len: 0, quantize: { grid: 480, strength: 0.85, swing: 0 } });
    const zeroState = midiRhythmState(zeroLen, off);
    expect(zeroState.canEdit).toBe(false);
    expect(zeroState.canApply).toBe(false);
    expect(buildMidiRhythmApply(1, zeroLen, zeroLen.quantize)).toBeNull();

    const negLen = makeRegion({ len: -240, quantize: { grid: 480, strength: 0.85, swing: 0 } });
    const negState = midiRhythmState(negLen, off);
    expect(negState.canEdit).toBe(false);
    expect(negState.canApply).toBe(false);
    expect(buildMidiRhythmApply(1, negLen, negLen.quantize)).toBeNull();
  });
});

describe('MidiRhythmBar accessible MIDI markup', () => {
  const off: Quantize = { grid: 0, strength: 0.85, swing: 0 };

  it('labels controls explicitly for MIDI and disables Apply when off or empty', () => {
    const emptyRegion = makeRegion({ notes: [] });
    const emptyHtml = renderToStaticMarkup(
      createElement(MidiRhythmBar, {
        quantize: emptyRegion.quantize,
        state: midiRhythmState(emptyRegion, off),
        onPreview: () => {},
        onCancel: () => {},
        onApply: () => {},
      }),
    );
    expect(emptyHtml).toContain('aria-label="Tidy timing"');
    expect(emptyHtml).toContain('aria-label="MIDI grid"');
    expect(emptyHtml).toContain('No MIDI notes in this block');
    expect(emptyHtml).not.toMatch(/\baudio\b/i);
    expect(emptyHtml).toContain('aria-label="Apply tidy timing"');
    expect(emptyHtml).toContain('disabled=""');

    const previewRegion = makeRegion({ quantize: { grid: 480, strength: 0.6, swing: 0.25 } });
    const previewHtml = renderToStaticMarkup(
      createElement(MidiRhythmBar, {
        quantize: previewRegion.quantize,
        state: midiRhythmState(previewRegion, off),
        onPreview: () => {},
        onCancel: () => {},
        onApply: () => {},
      }),
    );
    expect(previewHtml).toContain('MIDI notes · Live preview');
    expect(previewHtml).toContain('Cancel');
    expect(previewHtml).toContain('aria-label="Apply tidy timing" class="button answer"><span class="button-label">Apply</span></button>');
    expect(previewHtml).not.toContain('disabled=""');
  });
});

describe('end-to-end "Tidy timing" workflow on real WASM core', () => {
  it('previews non-destructively, applies in one undoable step, persists, and preserves outside notes', () => {
    const rig = new TestRig();
    const track1 = rig.session.view.project.tracks[0]!.id;
    const preset = rig.session.view.project.tracks[0]!.patch.id;
    rig.dispatch({ type: 'addTrack', preset });
    const track2 = rig.session.view.project.tracks[1]!.id;

    // Create a selected region and an untouched neighbour on track 1 plus a region on track 2.
    rig.dispatch({ type: 'addRegion', track: track1, start: 0, len: 3840 });
    rig.dispatch({ type: 'addRegion', track: track1, start: 3840, len: 3840 });
    rig.dispatch({ type: 'addRegion', track: track2, start: 0, len: 3840 });
    const selected = rig.session.view.project.tracks[0]!.regions[0]!;
    const neighbour = rig.session.view.project.tracks[0]!.regions[1]!;
    const otherTrackRegion = rig.session.view.project.tracks[1]!.regions[0]!;

    rig.dispatch({ type: 'addNote', region: selected.id, note: { start: 60, len: 360, key: 60, vel: 90, string: 0 } });
    rig.dispatch({ type: 'addNote', region: selected.id, note: { start: 540, len: 360, key: 64, vel: 90, string: 0 } });
    rig.dispatch({ type: 'addNote', region: neighbour.id, note: { start: 70, len: 360, key: 67, vel: 90, string: 0 } });
    rig.dispatch({ type: 'addNote', region: otherTrackRegion.id, note: { start: 80, len: 360, key: 48, vel: 90, string: 0 } });
    rig.dispatch({ type: 'endGesture' });

    const beforeJson = rig.session.projectJson();
    const preview: Quantize = { grid: 480, strength: 0.5, swing: 0.5 };

    // Live non-destructive preview updates audio without overwriting raw MIDI note starts.
    rig.dispatch({ type: 'quantizeRegion', region: selected.id, quantize: preview });
    expect(rig.session.view.project.tracks[0]!.regions[0]!.notes.map((n) => n.start)).toEqual([60, 540]);

    // Explicit apply commits the fix as one undoable edit without double-quantizing.
    const apply = buildMidiRhythmApply(track1, rig.session.view.project.tracks[0]!.regions[0]!, preview);
    expect(apply).not.toBeNull();
    rig.dispatch(apply!);
    rig.dispatch({ type: 'endGesture' });

    const afterRegion = rig.session.view.project.tracks[0]!.regions[0]!;
    expect(afterRegion.quantize.grid).toBe(0);
    expect(afterRegion.notes.map((n) => n.start)).toEqual([30, 550]);
    expect(rig.session.view.project.tracks[0]!.regions[1]!.notes.map((n) => n.start)).toEqual([70]);
    expect(rig.session.view.project.tracks[1]!.regions[0]!.notes.map((n) => n.start)).toEqual([80]);

    // Audible playback renders finite non-silent audio after applying the rhythm fix.
    rig.dispatch({ type: 'seek', tick: 0 });
    rig.dispatch({ type: 'playStop' });
    const rendered = rig.engine.render(0.5);
    expect(rendered.finite).toBe(true);
    expect(rendered.peak).toBeGreaterThan(0.001);
    rig.dispatch({ type: 'playStop' });

    // Persistence round-trip preserves committed MIDI timings.
    const savedJson = rig.session.projectJson();
    rig.dispatch({ type: 'loadProject', json: savedJson });
    expect(rig.session.view.project.tracks[0]!.regions[0]!.notes.map((n) => n.start)).toEqual([30, 550]);

    // Reload original project, re-run preview + apply, and verify single Undo/Redo restores pre-preview state.
    rig.dispatch({ type: 'loadProject', json: beforeJson });
    const freshSelected = rig.session.view.project.tracks[0]!.regions[0]!;
    rig.dispatch({ type: 'quantizeRegion', region: freshSelected.id, quantize: preview });
    rig.dispatch(buildMidiRhythmApply(track1, rig.session.view.project.tracks[0]!.regions[0]!, preview)!);
    rig.dispatch({ type: 'endGesture' });
    expect(rig.session.view.project.tracks[0]!.regions[0]!.notes.map((n) => n.start)).toEqual([30, 550]);

    rig.dispatch({ type: 'undo' });
    expect(rig.session.view.project.tracks[0]!.regions[0]!.notes.map((n) => n.start)).toEqual([60, 540]);
    expect(rig.session.view.project.tracks[0]!.regions[0]!.quantize.grid).toBe(0);

    rig.dispatch({ type: 'redo' });
    expect(rig.session.view.project.tracks[0]!.regions[0]!.notes.map((n) => n.start)).toEqual([30, 550]);
  });

  it('preserves open quantize preview across playStop and seek for Cancel and 1-step Undo', () => {
    const rig = new TestRig();
    const track = rig.session.view.project.tracks[0]!.id;
    rig.dispatch({ type: 'addRegion', track, start: 0, len: 3840 });
    const region = rig.session.view.project.tracks[0]!.regions[0]!;
    rig.dispatch({ type: 'addNote', region: region.id, note: { start: 60, len: 360, key: 60, vel: 90, string: 0 } });
    rig.dispatch({ type: 'addNote', region: region.id, note: { start: 540, len: 360, key: 64, vel: 90, string: 0 } });
    const cleanJson = rig.session.projectJson();
    rig.dispatch({ type: 'loadProject', json: cleanJson });
    const beforeJson = rig.session.projectJson();
    expect(rig.session.view.canUndo).toBe(false);

    // Auditioning playback mid-preview and then cancelling leaves zero undo steps and exact pre-preview state.
    const initial = rig.session.view.project.tracks[0]!.regions[0]!.quantize;
    const preview: Quantize = { grid: 480, strength: 0.5, swing: 0.5 };
    rig.dispatch({ type: 'quantizeRegion', region: region.id, quantize: preview });
    rig.dispatch({ type: 'playStop' });
    rig.dispatch({ type: 'playStop' });
    rig.dispatch({ type: 'seek', tick: 480 });
    rig.dispatch({ type: 'quantizeRegion', region: region.id, quantize: initial });
    rig.dispatch({ type: 'endGesture' });
    expect(rig.session.view.canUndo).toBe(false);
    expect(rig.session.projectJson()).toBe(beforeJson);

    // Auditioning playback mid-preview and then applying collapses into one undo step.
    rig.dispatch({ type: 'quantizeRegion', region: region.id, quantize: preview });
    rig.dispatch({ type: 'playStop' });
    rig.dispatch({ type: 'seek', tick: 240 });
    rig.dispatch({ type: 'playStop' });
    const apply = buildMidiRhythmApply(track, rig.session.view.project.tracks[0]!.regions[0]!, preview)!;
    rig.dispatch(apply);
    rig.dispatch({ type: 'endGesture' });
    expect(rig.session.view.project.tracks[0]!.regions[0]!.notes.map((n) => n.start)).toEqual([30, 550]);

    rig.dispatch({ type: 'undo' });
    expect(rig.session.view.canUndo).toBe(false);
    expect(rig.session.view.project.tracks[0]!.regions[0]!.quantize).toEqual(initial);
    expect(rig.session.view.project.tracks[0]!.regions[0]!.notes.map((n) => n.start)).toEqual([60, 540]);
  });
});

describe('ActionBar and TidyPanel React lifecycle regressions', () => {
  let restoreDom: (() => void) | null = null;
  let root: ReturnType<typeof createRoot> | null = null;

  afterEach(async () => {
    if (root) {
      await act(async () => {
        root!.unmount();
      });
      root = null;
    }
    restoreDom?.();
    restoreDom = null;
  });

  /** Create two MIDI regions on track 1 and clear the initial undo history. */
  const setupTwoRegions = () => {
    const rig = new TestRig();
    const track = rig.session.view.project.tracks[0]!.id;
    rig.dispatch({ type: 'addRegion', track, start: 0, len: 3840 });
    rig.dispatch({ type: 'addRegion', track, start: 3840, len: 3840 });
    const [rA, rB] = rig.session.view.project.tracks[0]!.regions;
    rig.dispatch({ type: 'addNote', region: rA!.id, note: { start: 60, len: 360, key: 60, vel: 90, string: 0 } });
    rig.dispatch({ type: 'addNote', region: rB!.id, note: { start: 540, len: 360, key: 64, vel: 90, string: 0 } });
    rig.dispatch({ type: 'loadProject', json: rig.session.projectJson() });
    return { rig, ...makeRigStudio(rig) };
  };

  /** Find a rendered button by visible text. */
  const buttonWithText = (container: ShimElement, label: string) =>
    container.querySelectorAll('button').find((btn) => btn.textContent.trim() === label);

  /** Subscribe to SessionView just like ArrangeView/EditorPanel so prop updates re-render children. */
  function LiveActionBar({ index }: { index: number }) {
    const project = useView((view) => view.project);
    const track = project.tracks[0]!;
    return createElement(ActionBar, { place: { track, region: track.regions[index]! }, onEdit: () => {} });
  }

  /** Subscribe to SessionView for direct TidyPanel tests without a key prop. */
  function LiveTidyPanel({ index, onDone }: { index: number; onDone: () => void }) {
    const project = useView((view) => view.project);
    const track = project.tracks[0]!;
    return createElement(TidyPanel, { trackId: track.id, region: track.regions[index]!, onDone });
  }

  describe('Transpose', () => {
    /** Open for the first region, which was four semitones up already. */
    const open = async () => {
      restoreDom = installDomShim();
      const { rig, studio } = setupTwoRegions();
      const region = () => rig.session.view.project.tracks[0]!.regions[0]!;
      rig.dispatch({ type: 'transposeRegion', region: region().id, semitones: 4 });
      rig.dispatch({ type: 'loadProject', json: rig.session.projectJson() });
      const onDone = vi.fn();
      function LiveTransposePanel() {
        const now = useView((view) => view.project.tracks[0]!.regions[0]!);
        return createElement(TransposePanel, { region: now, onDone });
      }
      const container = document.createElement('div') as unknown as ShimElement;
      document.body.appendChild(container as unknown as Node);
      root = createRoot(container as unknown as Element);
      await act(async () => root!.render(createElement(StudioProvider, { studio, children: createElement(LiveTransposePanel) })));
      const press = (label: string) => act(async () => buttonWithText(container, label)!.click());
      const escape = () =>
        act(async () => void document.body.dispatchEvent(new ShimEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }) as unknown as Event));
      return { rig, press, escape, onDone, transpose: () => region().transpose };
    };

    it.each(['Cancel', 'Escape'])('goes back to where the block was with %s, and then there is nothing to undo', async (way) => {
      const { rig, press, escape, onDone, transpose } = await open();
      await press('Octave up');
      await press('Octave up');
      expect(transpose()).toBe(28);
      await (way === 'Escape' ? escape() : press(way));
      expect(transpose()).toBe(4);
      expect(onDone).toHaveBeenCalledTimes(1);
      expect(rig.session.view.canUndo).toBe(false);
    });
    it('is one step to undo after Done', async () => {
      const { rig, press, onDone, transpose } = await open();
      await press('Octave down');
      await press('Octave down');
      await press('Done');
      expect(onDone).toHaveBeenCalledTimes(1);
      expect(transpose()).toBe(-20);
      rig.dispatch({ type: 'undo' });
      expect(transpose()).toBe(4);
      expect(rig.session.view.canUndo).toBe(false);
    });
  });

  it('reverts uncommitted preview on Region A when switching directly to Region B', async () => {
    restoreDom = installDomShim();
    const { rig, studio } = setupTwoRegions();
    const regionAt = (index: number) => rig.session.view.project.tracks[0]!.regions[index]!;

    const container = document.createElement('div') as unknown as ShimElement;
    document.body.appendChild(container as unknown as Node);
    root = createRoot(container as unknown as Element);

    await act(async () => {
      root!.render(createElement(StudioProvider, { studio, children: createElement(LiveActionBar, { index: 0 }) }));
    });
    // It stands behind More, and the menu lies over the page and not in the bar.
    await act(async () => {
      buttonWithText(container, 'More')!.click();
    });
    await act(async () => {
      buttonWithText(document.body as unknown as ShimElement, 'Tidy timing')!.click();
    });
    await act(async () => {
      buttonWithText(container, '1/8')!.click();
    });
    expect(regionAt(0).quantize.grid).toBe(480);

    // Switching selected region while TidyPanel is open must revert Region A and leave no undo step.
    await act(async () => {
      root!.render(createElement(StudioProvider, { studio, children: createElement(LiveActionBar, { index: 1 }) }));
    });
    expect(regionAt(0).quantize.grid).toBe(0);
    expect(rig.session.view.canUndo).toBe(false);
    expect(buttonWithText(container, 'More')).toBeDefined();
  });

  it('isolates region refs even when TidyPanel switches region.id without a key prop', async () => {
    restoreDom = installDomShim();
    const { rig, studio } = setupTwoRegions();
    const regionAt = (index: number) => rig.session.view.project.tracks[0]!.regions[index]!;

    const container = document.createElement('div') as unknown as ShimElement;
    document.body.appendChild(container as unknown as Node);
    root = createRoot(container as unknown as Element);

    await act(async () => {
      root!.render(createElement(StudioProvider, { studio, children: createElement(LiveTidyPanel, { index: 0, onDone: () => {} }) }));
    });
    await act(async () => {
      buttonWithText(container, '1/8')!.click();
    });
    expect(regionAt(0).quantize.grid).toBe(480);

    await act(async () => {
      root!.render(createElement(StudioProvider, { studio, children: createElement(LiveTidyPanel, { index: 1, onDone: () => {} }) }));
    });
    expect(regionAt(0).quantize.grid).toBe(0);
    expect(rig.session.view.canUndo).toBe(false);
  });

  it('captures Escape before bubbling listeners, yields to .sheet/.popover, and cleans up on unmount', async () => {
    restoreDom = installDomShim();
    const { rig, studio } = setupTwoRegions();
    const regionAt = (index: number) => rig.session.view.project.tracks[0]!.regions[index]!;
    const bubbleEscape = vi.fn();
    window.addEventListener('keydown', bubbleEscape as unknown as EventListener);

    const container = document.createElement('div') as unknown as ShimElement;
    document.body.appendChild(container as unknown as Node);
    root = createRoot(container as unknown as Element);
    const onDone = vi.fn();

    await act(async () => {
      root!.render(createElement(StudioProvider, { studio, children: createElement(LiveTidyPanel, { index: 0, onDone }) }));
    });
    await act(async () => {
      buttonWithText(container, '1/8')!.click();
    });
    expect(regionAt(0).quantize.grid).toBe(480);

    // An open .sheet or .popover must take Escape precedence over TidyPanel.
    const sheet = document.createElement('div') as unknown as ShimElement;
    sheet.className = 'sheet';
    document.body.appendChild(sheet as unknown as Node);
    await act(async () => {
      document.body.dispatchEvent(new ShimEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }) as unknown as Event);
    });
    expect(onDone).not.toHaveBeenCalled();
    expect(regionAt(0).quantize.grid).toBe(480);
    expect(bubbleEscape).toHaveBeenCalledTimes(1);

    // Removing the sheet lets TidyPanel capture Escape, revert preview, and stop bubbling.
    document.body.removeChild(sheet as unknown as Node);
    await act(async () => {
      document.body.dispatchEvent(new ShimEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }) as unknown as Event);
    });
    expect(onDone).toHaveBeenCalledTimes(1);
    expect(regionAt(0).quantize.grid).toBe(0);
    expect(rig.session.view.canUndo).toBe(false);
    expect(bubbleEscape).toHaveBeenCalledTimes(1);

    // Unmounting removes the window capture listener cleanly.
    await act(async () => {
      root!.unmount();
    });
    root = null;
    await act(async () => {
      document.body.dispatchEvent(new ShimEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }) as unknown as Event);
    });
    expect(bubbleEscape).toHaveBeenCalledTimes(2);
    window.removeEventListener('keydown', bubbleEscape as unknown as EventListener);
  });

  it('guards rapid synchronous double-click on Apply and Cancel', async () => {
    restoreDom = installDomShim();
    const { rig, studio, dispatched } = setupTwoRegions();
    const regionAt = (index: number) => rig.session.view.project.tracks[0]!.regions[index]!;

    const container = document.createElement('div') as unknown as ShimElement;
    document.body.appendChild(container as unknown as Node);
    root = createRoot(container as unknown as Element);
    const onDone = vi.fn();

    await act(async () => {
      root!.render(createElement(StudioProvider, { studio, children: createElement(LiveTidyPanel, { index: 0, onDone }) }));
    });
    await act(async () => {
      buttonWithText(container, '1/8')!.click();
    });
    const applyBtn = buttonWithText(container, 'Apply')!;
    await act(async () => {
      applyBtn.click();
      applyBtn.click();
    });
    expect(onDone).toHaveBeenCalledTimes(1);
    expect(dispatched.filter((action) => action.type === 'tidyTrack')).toHaveLength(1);
    expect(regionAt(0).quantize.grid).toBe(0);

    // Rapid synchronous double-click on Cancel also reverts and invokes onDone once.
    const onCancelDone = vi.fn();
    await act(async () => {
      root!.render(createElement(StudioProvider, { studio, children: createElement(LiveTidyPanel, { index: 1, onDone: onCancelDone }) }));
    });
    await act(async () => {
      buttonWithText(container, '1/8')!.click();
    });
    const beforeCancelCount = dispatched.length;
    const cancelBtn = buttonWithText(container, 'Cancel')!;
    await act(async () => {
      cancelBtn.click();
      cancelBtn.click();
    });
    expect(onCancelDone).toHaveBeenCalledTimes(1);
    expect(dispatched.slice(beforeCancelCount).filter((action) => action.type === 'quantizeRegion')).toHaveLength(1);
    expect(regionAt(1).quantize.grid).toBe(0);
  });
});
