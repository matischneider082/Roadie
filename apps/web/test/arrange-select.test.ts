/** Selecting several blocks on the timeline and what is done with them, with the real document behind it. */
import { beforeEach, describe, expect, it } from 'vitest';
import type { Action, Region } from '../src/core/model';
import { SessionCore } from '../src/core/session';
import { xOf } from '../src/ui/arrange/axis';
import {
  deleteRegions,
  drummerRow,
  duplicateRegions,
  findRegions,
  forgetGone,
  moveToNeighbour,
  muteRegions,
  nudgeRegions,
  reachRegion,
  regionBeside,
  whatGoes,
} from '../src/ui/arrange/commands';
import { TOP_H } from '../src/ui/arrange/drawTimeline';
import { Gestures, HOLD_MS, type PointerKind } from '../src/ui/arrange/gestures';
import { Timeline } from '../src/ui/arrange/timeline';
import { clearSelection, getSelection, setSelection } from '../src/ui/selection';
import { coreModule } from './support/core';

const BAR = 3840;
type Spot = [bar: number, track: number];
interface With {
  kind?: PointerKind;
  shift?: boolean;
  ctrl?: boolean;
}

/** A song whose bass is cut into four blocks of two bars, and its pads and drums into two of four; keys are empty. */
class Desk {
  readonly session = new SessionCore(coreModule);
  readonly actions: Action[] = [];
  opened = 0;
  now = 0;
  readonly timeline: Timeline;

  constructor(isGuest = false) {
    const { session, actions } = this;
    session.dispatch({ type: 'newProject', template: 'slowSoul' });
    for (const [track, bar] of [[1, 4], [1, 2], [1, 6], [2, 4], [3, 4]] as const) {
      const region = this.tracks[track]!.regions.find((r) => r.start < bar * BAR && r.start + r.len > bar * BAR)!;
      session.dispatch({ type: 'splitRegion', region: region.id, at: bar * BAR });
    }
    clearSelection();
    this.timeline = new Timeline({
      get view() {
        return session.view;
      },
      song: 'test',
      dispatch(action) {
        actions.push(action);
        session.dispatch(action);
      },
      seek: () => {},
      openEditor: (region) => void (this.opened = region),
      isGuest,
    });
    this.timeline.resize(1306, 648);
  }
  readonly host = (() => {
    const { session, actions } = this;
    return {
      get view() {
        return session.view;
      },
      dispatch(action: Action) {
        actions.push(action);
        session.dispatch(action);
      },
    };
  })();

  get tracks() {
    return this.session.view.project.tracks;
  }
  block(track: number, index: number): Region {
    return this.tracks[track]!.regions[index]!;
  }
  id = (track: number, index: number): number => this.block(track, index).id;
  get places() {
    return findRegions(this.session.view.project, getSelection().regions);
  }
  at([bar, track]: Spot): [number, number] {
    const { axis, rowH, scrollY } = this.timeline;
    return [xOf(axis, bar * BAR), TOP_H + (track + 0.6) * rowH - scrollY];
  }
  #down(machine: Gestures, spot: Spot, { kind = 'touch', shift = false, ctrl = false }: With): void {
    const [x, y] = this.at(spot);
    machine.down({ id: 1, x, y, kind, shift, ctrl }, (this.now += 500));
  }
  tap(spot: Spot, how: With = {}): void {
    const machine = new Gestures(this.timeline);
    this.#down(machine, spot, how);
    machine.up(1, (this.now += 40));
  }
  drag(from: Spot, to: Spot, how: With & { cancel?: boolean } = {}): void {
    const machine = new Gestures(this.timeline);
    this.#down(machine, from, how);
    const [[x0, y0], [x1, y1]] = [this.at(from), this.at(to)];
    for (let i = 1; i <= 10; i++) machine.move(1, x0 + ((x1 - x0) * i) / 10, y0 + ((y1 - y0) * i) / 10, (this.now += 16));
    machine.up(1, (this.now += 200), how.cancel);
  }
  get moves() {
    return this.actions.flatMap((action) => (action.type === 'moveRegions' ? [action] : []));
  }
}

let desk: Desk;
beforeEach(() => {
  desk = new Desk();
});
const chosen = () => getSelection().regions;

describe('with Select on', () => {
  beforeEach(() => setSelection({ selecting: true }));

  it('a tap adds a block or takes it away, and one on an empty place lets go of all', () => {
    desk.tap([1, 1]);
    desk.tap([5, 2]);
    desk.tap([3, 1]);
    expect(chosen()).toEqual([desk.id(1, 0), desk.id(2, 1), desk.id(1, 1)]);
    desk.tap([5, 2]);
    expect(chosen()).toEqual([desk.id(1, 0), desk.id(1, 1)]);
    desk.tap([3, 0]);
    expect(chosen()).toEqual([]);
    expect(getSelection().selecting).toBe(true);
    expect(desk.actions).toEqual([]);
  });
  it('two quick taps on a block open nothing', () => {
    desk.tap([1, 1]);
    desk.tap([1, 1]);
    desk.tap([1, 1]);
    expect(desk.opened).toBe(0);
    expect(chosen()).toEqual([desk.id(1, 0)]);
  });
  it('a block right beside a selected one can be tapped, because nothing sticks out of that', () => {
    desk.tap([1, 1]);
    const [x, y] = desk.at([2, 1]);
    const machine = new Gestures(desk.timeline);
    machine.down({ id: 1, x: x + 6, y, kind: 'touch', shift: false, ctrl: false }, 0);
    machine.up(1, 40);
    expect(chosen()).toEqual([desk.id(1, 0), desk.id(1, 1)]);
  });
  it('a finger held on a block picks nothing up, so that a slow tap is still a tap', () => {
    expect(HOLD_MS).toBeGreaterThan(0);
    const [x, y] = desk.at([1, 1]);
    expect(desk.timeline.hold({ id: 1, x, y, kind: 'touch', shift: false, ctrl: false })).toBe(false);
  });
  it('a drag from an empty place draws a box, which selects what it touches and scrolls nothing', () => {
    const { scroll } = desk.timeline.axis;
    desk.drag([2.5, 0], [4.5, 2]);
    expect(chosen()).toEqual([desk.id(1, 1), desk.id(1, 2), desk.id(2, 0), desk.id(2, 1)]);
    expect(desk.timeline.axis.scroll).toBe(scroll);
    expect(desk.actions).toEqual([]);
  });
  it('a box adds to what is selected, from any corner, and also when it begins on a block that is not', () => {
    desk.tap([1, 1]);
    desk.drag([6.5, 3], [5.5, 2]);
    expect(chosen()).toEqual([desk.id(1, 0), desk.id(2, 1), desk.id(3, 1)]);
  });
  it('a box that the system takes away, or Escape, leaves what was selected', () => {
    desk.tap([1, 1]);
    desk.drag([2.5, 0], [4.5, 2], { cancel: true });
    expect(chosen()).toEqual([desk.id(1, 0)]);
  });
  it('a drag on a selected block moves all of them, in one action and one gesture', () => {
    desk.tap([1, 1]);
    desk.tap([1, 2]);
    desk.drag([1, 2], [3, 2]);
    const regions = [desk.id(1, 0), desk.id(2, 0)];
    expect(desk.moves.at(-1)).toEqual({ type: 'moveRegions', regions, lead: regions[1], toTrack: desk.tracks[2]!.id, start: 2 * BAR });
    expect(desk.actions.map(({ type }) => type)).toEqual(['endGesture', 'moveRegions']);
  });
  it('one selected block still moves the way it always did', () => {
    desk.tap([1, 1]);
    desk.drag([1, 1], [1, 0]);
    expect(desk.actions.map(({ type }) => type)).toEqual(['endGesture', 'moveRegion']);
  });
  it('two fingers scroll and zoom, and select nothing', () => {
    const machine = new Gestures(desk.timeline);
    const [[x, y], { zoom }] = [desk.at([3, 0]), desk.timeline.axis];
    machine.down({ id: 1, x, y, kind: 'touch', shift: false, ctrl: false }, 0);
    machine.down({ id: 2, x: x + 100, y, kind: 'touch', shift: false, ctrl: false }, 20);
    for (let i = 1; i <= 10; i++) machine.move(2, x + 100 + 10 * i, y + 10 * i, 20 + 16 * i);
    machine.up(2, 200);
    machine.up(1, 220);
    expect(chosen()).toEqual([]);
    expect(desk.timeline.axis.zoom).toBeGreaterThan(zoom * 1.5);
  });
});

describe('several selected blocks', () => {
  const some = (...ids: number[]) => setSelection({ regions: ids });

  it('of several tracks stay on them, however far down the finger goes', () => {
    some(desk.id(1, 0), desk.id(2, 0));
    desk.drag([1, 1], [3, 3]);
    expect(desk.moves.length).toBeGreaterThan(0);
    expect(desk.moves.every(({ toTrack }) => toTrack === desk.tracks[1]!.id)).toBe(true);
  });
  it('are all picked up by a finger that is held on one of them, and one that is not selected goes alone', () => {
    some(desk.id(1, 0), desk.id(2, 0));
    const hold = (spot: Spot) => {
      const [x, y] = desk.at(spot);
      expect(desk.timeline.hold({ id: 1, x, y, kind: 'touch', shift: false, ctrl: false })).toBe(true);
      const [there] = desk.at([spot[0] + 2, spot[1]]);
      desk.timeline.drag({ x: there, y });
      desk.timeline.dragEnd({ x: 0, y: 0 }, false);
    };
    hold([1, 1]);
    expect(desk.moves.at(-1)).toMatchObject({ regions: [desk.id(1, 0), desk.id(2, 0)], start: 2 * BAR });
    const alone = desk.id(3, 1);
    hold([5, 3]);
    expect(chosen()).toEqual([alone]);
    expect(desk.actions.at(-1)).toMatchObject({ type: 'moveRegion', region: alone });
  });
  it('of one track can go to another', () => {
    some(desk.id(1, 0), desk.id(1, 1));
    desk.drag([1, 1], [1, 0]);
    expect(desk.moves.at(-1)).toMatchObject({ toTrack: desk.tracks[0]!.id, start: 0 });
  });
  it('stop together at bar 1, whichever of them is held', () => {
    const [first, last] = [desk.id(1, 1), desk.id(1, 3)];
    some(first, last);
    desk.drag([7, 1], [0.2, 1]);
    expect(desk.moves.at(-1)).toMatchObject({ lead: last, start: 4 * BAR });
    // What lay in the first two bars has made way.
    expect(desk.tracks[1]!.regions.map(({ id, start }) => [id, start / BAR])).toEqual([[first, 0], [last, 4]]);
  });
  it('stay where they are when the drag is taken away', () => {
    some(desk.id(1, 0), desk.id(2, 0));
    desk.drag([1, 1], [3, 1], { cancel: true });
    expect(desk.moves).toEqual([]);
    expect([desk.block(1, 0).start, desk.block(2, 0).start]).toEqual([0, 0]);
  });
  it('are not cut shorter by a mouse at the edge of one', () => {
    some(desk.id(1, 0), desk.id(2, 0));
    desk.drag([1.98, 1], [3, 1], { kind: 'mouse' });
    expect(desk.actions.map(({ type }) => type)).toEqual(['endGesture', 'moveRegions']);
  });
  it('are left for one by a plain tap on it, which does not open its notes', () => {
    some(desk.id(1, 0), desk.id(2, 0));
    desk.tap([1, 1]);
    expect(chosen()).toEqual([desk.id(1, 0)]);
    expect(desk.opened).toBe(0);
  });
  it('are let go by a tap on an empty place, which offers nothing then', () => {
    some(desk.id(1, 0), desk.id(2, 0));
    desk.tap([3, 0]);
    desk.tap([3, 0]);
    expect(chosen()).toEqual([]);
    expect(desk.actions).toEqual([]);
  });
  it('without Select a finger scrolls over the others', () => {
    some(desk.id(1, 0), desk.id(2, 0));
    desk.timeline.zoomBy(3, 600);
    desk.drag([5, 3], [4, 3]);
    expect(desk.actions).toEqual([]);
    expect(chosen()).toHaveLength(2);
  });
});

describe('a mouse, without Select', () => {
  const mouse = { kind: 'mouse' } as const;
  it.each([['Shift', { shift: true }], ['Ctrl or Command', { ctrl: true }]])('adds and takes away with %s', (_, held) => {
    desk.tap([1, 1], mouse);
    desk.tap([5, 2], { ...mouse, ...held });
    expect(chosen()).toEqual([desk.id(1, 0), desk.id(2, 1)]);
    desk.tap([1, 1], { ...mouse, ...held });
    expect(chosen()).toEqual([desk.id(2, 1)]);
    // Next to a block it hits nothing, and then nothing is lost.
    desk.tap([3, 0], { ...mouse, ...held });
    expect(chosen()).toEqual([desk.id(2, 1)]);
  });
  it('draws a box with Shift, also from a block that is not selected', () => {
    desk.drag([1, 1], [2.5, 2], { ...mouse, shift: true });
    expect(chosen()).toEqual([desk.id(1, 0), desk.id(1, 1), desk.id(2, 0)]);
    expect(desk.actions).toEqual([]);
  });
  it('moves with Ctrl as it does without', () => {
    desk.drag([1, 1], [1, 0], { ...mouse, ctrl: true });
    expect(desk.actions.at(-1)).toMatchObject({ type: 'moveRegion', region: desk.id(0, 0) });
  });
  it('does nothing of this while notes are being edited', () => {
    setSelection({ region: desk.id(1, 0), editor: desk.id(1, 0) });
    desk.tap([5, 2], { ...mouse, shift: true });
    expect(getSelection()).toMatchObject({ regions: [desk.id(2, 1)], editor: desk.id(2, 1) });
  });
});

it('a guest selects one block at a time, whatever is held or switched on', () => {
  desk = new Desk(true);
  setSelection({ selecting: true });
  desk.tap([1, 1], { kind: 'mouse' });
  for (const held of [{ shift: true }, { ctrl: true }]) desk.tap([5, 2], { kind: 'mouse', ...held });
  expect(chosen()).toEqual([desk.id(2, 1)]);
  const before = desk.timeline.axis.scroll;
  desk.timeline.zoomBy(3, 600);
  desk.drag([3, 0], [2, 0], { shift: true });
  expect(chosen()).toEqual([desk.id(2, 1)]);
  expect(desk.timeline.axis.scroll).not.toBe(before);
});

describe('what is done with several', () => {
  const both = () => [desk.id(1, 1), desk.id(2, 0)];
  beforeEach(() => setSelection({ regions: both() }));
  const sent = () => desk.actions[0];

  it('is one action each', () => {
    const ids = both();
    muteRegions(desk.host, desk.places);
    expect(sent()).toEqual({ type: 'muteRegions', regions: ids, muted: true });
    desk.actions.length = 0;
    duplicateRegions(desk.host, desk.places);
    expect(sent()).toEqual({ type: 'duplicate', what: { type: 'regions', ids } });
    desk.actions.length = 0;
    setSelection({ regions: ids });
    deleteRegions(desk.host, desk.places);
    expect(sent()).toEqual({ type: 'delete', what: { type: 'regions', ids } });
  });
  it('is what it always was with one', () => {
    setSelection({ region: desk.id(1, 1) });
    muteRegions(desk.host, desk.places);
    expect(sent()).toEqual({ type: 'muteRegion', region: desk.id(1, 1), muted: true });
    muteRegions(desk.host, desk.places);
    expect(desk.block(1, 1).muted).toBe(false);
    desk.actions.length = 0;
    duplicateRegions(desk.host, desk.places);
    expect(sent()!.type).toBe('duplicateRegion');
    deleteRegions(desk.host, desk.places);
    expect(chosen()).toEqual([]);
  });
  it('unmutes only when all are muted', () => {
    desk.session.dispatch({ type: 'muteRegion', region: desk.id(1, 1), muted: true });
    muteRegions(desk.host, desk.places);
    expect(sent()).toMatchObject({ muted: true });
    desk.session.dispatch({ type: 'muteRegion', region: desk.id(2, 0), muted: true });
    desk.actions.length = 0;
    muteRegions(desk.host, desk.places);
    expect(sent()).toMatchObject({ muted: false });
  });
  it('the arrows move all by one line, and to another track only from a single one', () => {
    nudgeRegions(desk.host, desk.places, 1, 960);
    // The first of them is the pad, which begins the song.
    expect(sent()).toMatchObject({ type: 'moveRegions', lead: desk.id(2, 0), start: 960 });
    desk.actions.length = 0;
    moveToNeighbour(desk.host, desk.places, -1);
    expect(desk.actions).toEqual([]);
    setSelection({ regions: [desk.id(1, 0), desk.id(1, 1)] });
    moveToNeighbour(desk.host, desk.places, -1);
    expect(sent()).toMatchObject({ type: 'moveRegions', toTrack: desk.tracks[0]!.id });
  });
  it('a block that Undo takes away is no longer selected, and the rest is', () => {
    desk.session.dispatch({ type: 'duplicateRegion', region: desk.id(1, 3) });
    const copy = desk.id(1, 4);
    setSelection({ regions: [...both(), copy] });
    desk.session.dispatch({ type: 'undo' });
    forgetGone(desk.session.view);
    expect(chosen()).toEqual(both());
  });
});

describe('reaching a block with the keyboard', () => {
  it('begins at the one nearest to the playhead on a track, and goes on from the one just let go', () => {
    const bass = desk.tracks[1]!;
    const reach = (playhead: number, last: number | null, way: -1 | 1) => bass.regions.findIndex((r) => r === reachRegion(bass, playhead, last, way));
    expect([0, 2.5, 5, 30].map((bar) => reach(bar * BAR, null, 1))).toEqual([0, 1, 2, 3]);
    expect(reach(0, desk.id(1, 0), 1)).toBe(1);
    expect(reach(0, desk.id(1, 2), -1)).toBe(1);
    // At the ends it stays.
    expect(reach(0, desk.id(1, 3), 1)).toBe(3);
    expect(reach(0, desk.id(1, 0), -1)).toBe(0);
    // One of another track says nothing about this one.
    expect(reach(5 * BAR, desk.id(2, 0), 1)).toBe(2);
    expect(reachRegion(desk.tracks[0], 0, null, 1)).toBeNull();
    expect(reachRegion(undefined, 0, null, 1)).toBeNull();
  });
  it('adds the next one that way, past those that are selected and over empty tracks', () => {
    const { project } = desk.session.view;
    const beside = (selected: number[], way: Parameters<typeof regionBeside>[2]) => regionBeside(project, selected, way)?.id ?? null;
    expect(beside([desk.id(1, 1)], 'right')).toBe(desk.id(1, 2));
    expect(beside([desk.id(1, 1)], 'left')).toBe(desk.id(1, 0));
    expect(beside([desk.id(1, 1), desk.id(1, 2)], 'left')).toBe(desk.id(1, 0));
    expect(beside([desk.id(1, 3)], 'right')).toBeNull();
    expect(beside([desk.id(1, 3)], 'down')).toBe(desk.id(2, 1));
    expect(beside([desk.id(2, 0)], 'up')).toBe(desk.id(1, 0));
    // The keys above have none.
    expect(beside([desk.id(1, 0)], 'up')).toBeNull();
    expect(beside([], 'right')).toBeNull();
  });
});

describe('a new drummer', () => {
  /** Adds one, and gives the words from before, the track they were about, the one it went to and what the core said. */
  const add = (start: number, bars: number) => {
    const { session } = desk;
    const row = drummerRow(session.view);
    const said = whatGoes(desk.tracks, [{ row, start: start * BAR, len: bars * BAR }], new Set());
    const before = new Set(desk.tracks.flatMap(({ regions }) => regions.map(({ id }) => id)));
    session.dispatch({ type: 'addGroove', groove: session.catalog().grooves[0]!.id, start: start * BAR, bars });
    const at = desk.tracks.findIndex(({ regions }) => regions.some(({ id, name }) => !before.has(id) && name === session.catalog().grooves[0]!.name));
    return { row, said, at, notice: session.view.notice };
  };
  const arm = (track: number) => desk.session.dispatch({ type: 'armTrack', track: desk.tracks[track]!.id });

  it('goes where the sheet says: to the drums that are played, or else to the first ones', () => {
    arm(0);
    expect(add(8, 2)).toMatchObject({ row: 3, at: 3, said: '' });
    const { patch } = desk.tracks[3]!;
    desk.session.dispatch({ type: 'addTrack', preset: patch.id });
    arm(4);
    expect(add(0, 2)).toMatchObject({ row: 4, at: 4, said: '' });
    arm(1);
    expect(add(20, 2)).toMatchObject({ row: 3, at: 3, said: '' });
  });
  it('names what it takes the place of, and the app says so afterwards as well', () => {
    const { name } = desk.block(3, 0);
    expect(add(0, 2)).toMatchObject({ said: `replaces part of ${name}`, notice: expect.stringContaining('Undo brings it back') });
    desk.session.dispatch({ type: 'undo' });
    expect(add(0, 4)).toMatchObject({ said: `replaces ${name}` });
    desk.session.dispatch({ type: 'undo' });
    expect(add(0, 8)).toMatchObject({ said: 'replaces 2 blocks' });
    desk.session.dispatch({ type: 'undo' });
    expect(add(8, 4)).toMatchObject({ said: '', notice: null });
  });
  it('gets a track of its own in a song without drums', () => {
    desk.session.dispatch({ type: 'deleteTrack', track: desk.tracks[3]!.id });
    expect(add(0, 4)).toMatchObject({ row: -1, at: 3, said: '' });
  });
});
