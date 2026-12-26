/** Regression tests for the selected-region MIDI rhythm-fix workflow and UI controls. */
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import type { Note, Quantize, Region } from '../src/core/model';
import { MidiRhythmBar } from '../src/ui/arrange/ActionBar';
import { buildMidiRhythmApply, clampGrid, clampUnit, DEFAULT_MIDI_ROLL, midiRhythmState } from '../src/ui/arrange/rhythm';
import { TestRig } from './support/core';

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

describe('MIDI rhythm state and bounds', () => {
  const off: Quantize = { grid: 0, strength: 0.85, swing: 0 };

  it('guards empty selection, empty regions, and muted regions clearly as MIDI', () => {
    const none = midiRhythmState(null, off);
    expect(none.canEdit).toBe(false);
    expect(none.canApply).toBe(false);
    expect(none.statusText).toContain('MIDI');

    const empty = midiRhythmState(makeRegion({ notes: [] }), off);
    expect(empty.canEdit).toBe(false);
    expect(empty.canApply).toBe(false);
    expect(empty.statusText).toBe('No MIDI notes in this region');
    expect(buildMidiRhythmApply(1, makeRegion({ notes: [] }), { grid: 480, strength: 1, swing: 0 })).toBeNull();

    const muted = midiRhythmState(makeRegion({ muted: true }), off);
    expect(muted.canEdit).toBe(false);
    expect(muted.canApply).toBe(false);
    expect(muted.statusText).toBe('Unmute region to fix MIDI rhythm');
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
    expect(emptyHtml).toContain('aria-label="MIDI rhythm fix"');
    expect(emptyHtml).toContain('aria-label="MIDI grid"');
    expect(emptyHtml).toContain('No MIDI notes in this region');
    expect(emptyHtml).not.toMatch(/\baudio\b/i);
    expect(emptyHtml).toContain('aria-label="Apply MIDI rhythm fix"');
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
    expect(previewHtml).toContain('aria-label="Apply MIDI rhythm fix" class="button answer"><span class="button-label">Apply</span></button>');
    expect(previewHtml).not.toContain('disabled=""');
  });
});

describe('end-to-end MIDI rhythm workflow on real WASM core', () => {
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
});
