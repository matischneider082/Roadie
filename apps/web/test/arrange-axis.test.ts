import { describe, expect, it } from 'vitest';
import {
  fitRange, gridAt, gridLines, lengthName, lineBeside, MAX_ZOOM, MIN_ZOOM, placeName, snapTo, tickAt, xOf, zoomAround,
} from '../src/ui/arrange/axis';

const FOUR = { num: 4, den: 4 };
const SIX = { num: 6, den: 8 };
const BAR = 3840;

describe('time axis', () => {
  it('maps there and back', () => {
    const axis = { scroll: 1234, zoom: 0.05 };
    expect(tickAt(axis, xOf(axis, 9999))).toBeCloseTo(9999);
  });
  it('keeps the time under the fingers while zooming, also at the limits', () => {
    const axis = { scroll: 5000, zoom: 0.05 };
    for (const factor of [1.7, 0.3, 1000, 0.00001]) {
      const zoomed = zoomAround(axis, 420, factor);
      expect(tickAt(zoomed, 420)).toBeCloseTo(tickAt(axis, 420));
      expect(zoomed.zoom).toBeGreaterThanOrEqual(MIN_ZOOM);
      expect(zoomed.zoom).toBeLessThanOrEqual(MAX_ZOOM);
    }
  });
  it('fits a range with air on both sides', () => {
    const axis = fitRange(BAR, 5 * BAR, 1000, 20);
    expect(xOf(axis, BAR)).toBeCloseTo(20);
    expect(xOf(axis, 5 * BAR)).toBeCloseTo(980);
  });
});

describe('snapping', () => {
  it('goes from bars to sixteenths as one zooms in', () => {
    const at = (barPx: number) => gridAt(barPx / BAR, FOUR);
    expect(at(8)).toBe(BAR);
    expect(at(80)).toBe(BAR);
    expect(at(150)).toBe(960);
    expect(at(260)).toBe(480);
    expect(at(600)).toBe(240);
  });
  it('knows the beats and bars of six eighths', () => {
    expect(gridAt(60 / 2880, SIX)).toBe(2880);
    expect(gridAt(300 / 2880, SIX)).toBe(480);
  });
  it('prefers a magnet that is nearer than the grid, but only within reach', () => {
    expect(snapTo(1000, 960)).toBe(960);
    expect(snapTo(1000, 960, [1010], 50)).toBe(1010);
    expect(snapTo(1000, 960, [1100], 50)).toBe(960);
    expect(snapTo(1000, 0)).toBe(1000);
  });
  it('goes from line to line with the arrows, and from between two to the one on that side', () => {
    expect([lineBeside(BAR, BAR, 1), lineBeside(BAR, BAR, -1)]).toEqual([2 * BAR, 0]);
    expect([lineBeside(BAR + 100, BAR, 1), lineBeside(BAR + 100, BAR, -1)]).toEqual([2 * BAR, BAR]);
    expect(lineBeside(0, BAR, -1), 'nothing comes before the first bar').toBe(0);
  });
});

describe('ruler', () => {
  const labels = (barPx: number, step = 0) => gridLines({ scroll: 0, zoom: barPx / BAR }, 1000, FOUR, step);
  it('labels stay apart at any zoom', () => {
    for (const barPx of [1, 3, 9, 20, 40, 75, 200, 900]) {
      const zoom = barPx / BAR;
      const xs = labels(barPx).filter((l) => l.label && l.kind === 'bar').map((l) => l.tick * zoom);
      for (let i = 1; i < xs.length; i++) expect(xs[i]! - xs[i - 1]!).toBeGreaterThanOrEqual(52);
      expect(labels(barPx).length).toBeLessThan(400);
    }
  });
  it('counts bars and beats from one', () => {
    const lines = labels(600);
    expect(lines.slice(0, 5).map((l) => l.label)).toEqual(['1', '1.2', '1.3', '1.4', '2']);
  });
  it('starts at the first bar, never before it', () => {
    expect(gridLines({ scroll: -5000, zoom: 0.05 }, 1000, FOUR)[0]!.tick).toBe(0);
  });
  it('adds the steps of the editor between the beats', () => {
    const steps = labels(600, 240).filter((l) => l.kind === 'step' && l.tick < 960);
    expect(steps.map((l) => l.tick)).toEqual([240, 480, 720]);
  });
});

it('says where and how long in words', () => {
  expect(placeName(0, FOUR)).toBe('Bar 1');
  expect(placeName(BAR + 960, FOUR)).toBe('Bar 2, beat 2');
  expect(placeName(BAR + 1440, FOUR)).toBe('Bar 2, beat 2 + ½');
  expect(lengthName(BAR, FOUR)).toBe('1 bar');
  expect(lengthName(2 * BAR + 960, FOUR)).toBe('2 bars, 1 beat');
  expect(lengthName(1920, FOUR)).toBe('2 beats');
});
