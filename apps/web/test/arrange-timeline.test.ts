/** Fingers on the timeline and the note editor, with the real document behind them. */
import { beforeEach, describe, expect, it } from 'vitest';
import type { Action, Region } from '../src/core/model';
import { SessionCore } from '../src/core/session';
import { emptyStatus } from '../src/core/status';
import { xOf } from '../src/ui/arrange/axis';
import { duplicateRegion, findRegion, nudgeRegion, roomAt, splitAt } from '../src/ui/arrange/commands';
import { CYCLE_H, LINE_H, ROW_H, rowHeight, TOP_H } from '../src/ui/arrange/drawTimeline';
import { Gestures, type GestureHandlers, type PointerKind } from '../src/ui/arrange/gestures';
import { Timeline } from '../src/ui/arrange/timeline';
import { PIANO_W, RULER_H } from '../src/ui/editor/drawEditor';
import { NoteEditor } from '../src/ui/editor/noteEditor';
import { Sounder } from '../src/ui/editor/sounder';
import { getSelection, setSelection } from '../src/ui/selection';
import { coreModule } from './support/core';

const BAR = 3840;

/** A document with four tracks of eight bars, and a finger to touch things with. */
class Desk {
  readonly session = new SessionCore(coreModule);
  readonly actions: Action[] = [];
  readonly seeks: number[] = [];
  readonly heard: number[] = [];
  opened = 0;
  now = 0;

  constructor() {
    this.session.dispatch({ type: 'newProject', template: 'slowSoul' });
    setSelection({ region: null, notes: [], editor: null });
  }
  readonly host = (() => {
    const desk = this;
    return {
      get view() {
        return desk.session.view;
      },
      song: 'test',
      dispatch(action: Action) {
        desk.actions.push(action);
        desk.session.dispatch(action);
      },
      seek: (tick: number) => void this.seeks.push(tick),
      openEditor: (region: number) => void (this.opened = region),
    };
  })();

  get tracks() {
    return this.session.view.project.tracks;
  }
  region(track: number, index = 0): Region {
    return this.tracks[track]!.regions[index]!;
  }
  /** Every region as `track:start+length` in bars. */
  get layout(): string {
    const show = (t: number) => (r: Region) => `${t}:${r.start / BAR}+${r.len / BAR}`;
    return this.tracks.flatMap((t, i) => t.regions.map(show(i))).join(' ');
  }
  /** One Undo must bring back everything the finger did. */
  undoGives(layout: string): void {
    expect(this.layout).not.toBe(layout);
    this.session.dispatch({ type: 'undo' });
    expect(this.layout).toBe(layout);
  }
  drag(on: GestureHandlers, from: [number, number], to: [number, number], kind: PointerKind = 'touch', cancel = false): void {
    const machine = new Gestures(on);
    machine.down({ id: 1, x: from[0], y: from[1], kind, shift: false, ctrl: false }, (this.now += 500));
    for (let i = 1; i <= 10; i++) {
      machine.move(1, from[0] + ((to[0] - from[0]) * i) / 10, from[1] + ((to[1] - from[1]) * i) / 10, (this.now += 16));
    }
    machine.up(1, (this.now += 200), cancel);
  }
  tap(on: GestureHandlers, at: [number, number], kind: PointerKind = 'touch'): void {
    const machine = new Gestures(on);
    machine.down({ id: 1, x: at[0], y: at[1], kind, shift: false, ctrl: false }, (this.now += 500));
    machine.up(1, (this.now += 40));
  }
}

const START = '1:0+8 2:0+8 3:0+8';

describe('timeline', () => {
  let desk: Desk;
  let timeline: Timeline;
  const at = (bar: number, track: number): [number, number] => [
    xOf(timeline.axis, bar * BAR),
    TOP_H + (track + 0.6) * timeline.rowH - timeline.scrollY,
  ];
  beforeEach(() => {
    desk = new Desk();
    timeline = new Timeline(desk.host);
    timeline.resize(1306, 648);
  });

  it('opens with the whole song in view', () => {
    expect(at(0, 0)[0]).toBeGreaterThan(20);
    expect(at(8, 0)[0]).toBeLessThan(1306);
    expect(at(8, 0)[0]).toBeGreaterThan(1000);
  });
  it('tracks share the height, and scroll once they would get too low for a finger', () => {
    expect([1, 4, 5, 12].map((count) => rowHeight(560, count, true))).toEqual([138, 138, 112, ROW_H]);
    expect(rowHeight(560, 4, false)).toBe(120);
    expect(timeline.rowH).toBe(138);
    for (let i = 0; i < 8; i++) desk.session.dispatch({ type: 'addTrack', preset: desk.session.catalog().patches[0]!.id });
    timeline.resize(1306, 648);
    expect(timeline.rowH).toBe(ROW_H);
    timeline.scrollBy(0, 5000);
    expect(timeline.scrollY).toBe(12 * ROW_H - (648 - TOP_H));
  });
  it('while notes are edited every track is one line, and the same ones stay in sight', () => {
    timeline.resize(1306, TOP_H + 2 * ROW_H);
    timeline.scrollBy(0, ROW_H);
    timeline.inLines = true;
    // Scrolled as far as it goes, with the last track at the lower edge.
    expect([timeline.rowH, timeline.scrollY]).toEqual([LINE_H, 4 * LINE_H - 2 * ROW_H]);
    timeline.inLines = false;
    expect(timeline.rowH).toBe(ROW_H);
  });
  it('a finger scrolls over regions that are not selected', () => {
    const before = timeline.axis.scroll;
    timeline.zoomBy(3, 600);
    desk.drag(timeline, at(4, 1), at(3, 1));
    expect(desk.layout).toBe(START);
    expect(timeline.axis.scroll).not.toBe(before);
  });
  it('tap selects; then dragging moves in one undo step', () => {
    desk.tap(timeline, at(3, 1));
    expect(getSelection().region).toBe(desk.region(1).id);
    desk.drag(timeline, at(3, 1), at(5, 1));
    expect(desk.layout).toBe('1:2+8 2:0+8 3:0+8');
    desk.undoGives(START);
  });
  it('moves between tracks, and gives back what it passed over', () => {
    desk.tap(timeline, at(3, 1));
    desk.drag(timeline, at(3, 1), at(3, 3));
    expect(desk.layout).toBe('2:0+8 3:0+8');
    desk.undoGives(START);
    desk.drag(timeline, at(3, 1), at(3, 0));
    expect(desk.layout).toBe('0:0+8 2:0+8 3:0+8');
    desk.undoGives(START);
  });
  it('a mouse needs no selection first, and finds the edges', () => {
    desk.drag(timeline, at(4, 2), at(5, 2), 'mouse');
    expect(desk.layout).toBe('1:0+8 2:1+8 3:0+8');
    desk.undoGives(START);
    setSelection({ region: null });
    const [x, y] = at(8, 2);
    desk.drag(timeline, [x - 5, y], at(6, 2), 'mouse');
    expect(desk.layout).toBe('1:0+8 2:0+6 3:0+8');
    desk.undoGives(START);
  });
  it('the right handle loops past the content and hides before it', () => {
    timeline.zoomBy(0.4, 0);
    desk.tap(timeline, at(3, 1));
    const [x, y] = at(8, 1);
    desk.drag(timeline, [x + 14, y], [at(16, 1)[0] + 14, y]);
    expect(desk.region(1)).toMatchObject({ len: 16 * BAR, contentLen: 8 * BAR });
    desk.undoGives(START);
  });
  it('the left handle trims', () => {
    desk.tap(timeline, at(3, 1));
    const [x, y] = at(0, 1);
    desk.drag(timeline, [x - 6, y], [at(2, 1)[0] - 6, y]);
    expect(desk.layout).toBe('1:2+6 2:0+8 3:0+8');
    desk.undoGives(START);
  });
  it('a drag that is taken away leaves no trace', () => {
    desk.tap(timeline, at(3, 1));
    desk.drag(timeline, at(3, 1), at(6, 0), 'touch', true);
    expect(desk.layout).toBe(START);
    expect(desk.session.view.canUndo).toBe(false);
  });
  it('sends an action only when something changes', () => {
    desk.tap(timeline, at(3, 1));
    desk.actions.length = 0;
    desk.drag(timeline, at(3, 1), [at(3, 1)[0] + 12, at(3, 1)[1]]);
    expect(desk.actions.map((a) => a.type)).toEqual(['endGesture']);
  });

  describe('cycle strip and ruler', () => {
    const strip = CYCLE_H / 2;
    const cycle = () => {
      const { on, start, end } = desk.session.view.project.cycle;
      return `${on ? 'on' : 'off'} ${start / BAR}-${end / BAR}`;
    };
    it('tap switches, the ends and the body move', () => {
      desk.tap(timeline, [at(4, 0)[0], strip]);
      expect(cycle()).toBe('off 0-8');
      desk.tap(timeline, [at(4, 0)[0], strip]);
      desk.drag(timeline, [at(8, 0)[0], strip], [at(4, 0)[0], strip]);
      expect(cycle()).toBe('on 0-4');
      desk.drag(timeline, [at(2, 0)[0], strip], [at(5, 0)[0], strip]);
      expect(cycle()).toBe('on 3-7');
    });
    it('the ends move from anywhere between the top and the first track, 24 px to each side', () => {
      desk.drag(timeline, [at(8, 0)[0] + 23, TOP_H - 3], [at(6, 0)[0] + 23, TOP_H - 3]);
      expect(cycle()).toBe('on 0-6');
      desk.session.dispatch({ type: 'setCycle', cycle: { on: true, start: BAR, end: 6 * BAR } });
      desk.drag(timeline, [at(1, 0)[0] - 20, TOP_H - 3], [at(2, 0)[0] - 20, TOP_H - 3]);
      expect(cycle()).toBe('on 2-6');
      expect(desk.seeks).toEqual([]);
    });
    it('in the lower line the playhead moves between the ends, and goes before one that it stands on', () => {
      desk.drag(timeline, [at(3, 0)[0], TOP_H - 3], [at(5, 0)[0], TOP_H - 3]);
      expect(desk.seeks.at(-1)).toBe(5 * BAR);
      // At bar 1 stand both.
      desk.drag(timeline, [at(0, 0)[0] + 4, TOP_H - 3], [at(2, 0)[0] + 4, TOP_H - 3]);
      expect(desk.seeks.at(-1)).toBe(2 * BAR);
      expect(cycle()).toBe('on 0-8');
    });
    it('a sweep over the empty strip sets it, and turning it on that way is one step', () => {
      desk.session.dispatch({ type: 'setCycle', cycle: { on: false, start: 0, end: 2 * BAR } });
      desk.drag(timeline, [at(4, 0)[0] + 2, strip], [at(6, 0)[0] - 2, strip]);
      expect(cycle()).toBe('on 4-6');
      desk.session.dispatch({ type: 'undo' });
      expect(cycle()).toBe('off 0-2');
    });
    it('a tap on the ruler goes to the nearest line', () => {
      desk.tap(timeline, [at(3, 0)[0] + 4, TOP_H - 20]);
      expect(desk.seeks).toEqual([3 * BAR]);
    });
  });

  it('offers an empty region, puts it there on the second tap and opens it', () => {
    desk.tap(timeline, at(2.4, 0));
    expect(desk.layout).toBe(START);
    desk.tap(timeline, at(3, 0));
    expect(desk.layout).toBe(`0:2+4 ${START}`);
    expect(desk.opened).toBe(desk.region(0).id);
    desk.undoGives(START);
  });
  it('does not follow the finger beyond the song', () => {
    timeline.scrollBy(-5000, -500);
    expect(at(0, 0)[0]).toBeCloseTo(28);
    expect(timeline.scrollY).toBe(0);
    timeline.scrollBy(1e7, 0);
    expect(at(8, 0)[0]).toBeGreaterThan(300);
  });
});

describe('commands', () => {
  it('duplicating again goes on from the copy', () => {
    const desk = new Desk();
    duplicateRegion(desk.host, findRegion(desk.session.view.project, desk.region(1).id)!);
    duplicateRegion(desk.host, findRegion(desk.session.view.project, getSelection().region)!);
    expect(desk.layout).toBe('1:0+8 1:8+8 1:16+8 2:0+8 3:0+8');
  });
  it('nudging lands on lines, from anywhere', () => {
    const desk = new Desk();
    const place = () => findRegion(desk.session.view.project, desk.region(1).id)!;
    desk.session.dispatch({ type: 'moveRegion', region: desk.region(1).id, toTrack: desk.tracks[1]!.id, start: 1000 });
    nudgeRegion(desk.host, place(), 1, 960);
    expect(desk.region(1).start).toBe(1920);
    nudgeRegion(desk.host, place(), -1, 960);
    expect(desk.region(1).start).toBe(960);
  });
  it('finds the room between two regions', () => {
    const desk = new Desk();
    const track = { ...desk.tracks[0]!, regions: [{ ...desk.region(1), start: 0, len: 1000 }, { ...desk.region(1), start: 3 * BAR }] };
    expect(roomAt(track, 500, desk.session.view.project)).toBeNull();
    expect(roomAt(track, 2000, desk.session.view.project)).toEqual({ start: 1000, len: 3 * BAR - 1000 });
  });
  it('cuts exactly at a resting playhead and on the beat at a moving one', () => {
    const { view } = new Desk().session;
    expect(splitAt(1001, false, view)).toBe(1001);
    expect(splitAt(1001, true, view)).toBe(960);
  });
});

describe('note editor', () => {
  let desk: Desk;
  let editor: NoteEditor;
  const open = (track: number) => {
    const region = desk.region(track);
    const status = emptyStatus();
    const sound = { status, touchOn: (_: number, key: number) => void desk.heard.push(key), touchOff: () => {} };
    editor = new NoteEditor(desk.host, new Sounder(sound, () => {}), region, false);
    editor.tool = 'draw';
    editor.grid = 240;
    editor.resize(1536, 420);
  };
  const place = (tick: number, key: number): [number, number] => [
    xOf(editor.time.axis, tick) + PIANO_W,
    RULER_H + (editor.rows.rowOf(key) + 0.5) * editor.rowH - editor.scrollY,
  ];
  /** The first note: bar 1, the open D of the bass line. */
  const first = () => editor.region.notes[0]!;
  const on = (into = 60): [number, number] => place(editor.region.start + first().start + into, first().key + editor.region.transpose);
  const notes = () => JSON.stringify(desk.region(1).notes);
  beforeEach(() => {
    desk = new Desk();
    open(1);
  });

  it('opens with every note in view', () => {
    for (const note of editor.region.notes) {
      const [x, y] = place(note.start, note.key);
      expect(x).toBeGreaterThanOrEqual(PIANO_W);
      expect(x).toBeLessThan(1536);
      expect(y).toBeGreaterThan(RULER_H);
      expect(y).toBeLessThan(420 - 80);
    }
  });
  it('tap selects and plays; dragging moves in time and pitch, in one step', () => {
    const before = notes();
    const { start, key, id } = first();
    desk.tap(editor, on());
    expect(getSelection().notes).toEqual([id]);
    expect(desk.heard).toEqual([key]);
    const [x, y] = on();
    desk.drag(editor, [x, y], [x + 960 * editor.time.axis.zoom, y - 2 * editor.rowH]);
    const moved = desk.region(1).notes.find((n) => n.id === id)!;
    expect(moved.key).toBe(key + 2);
    expect(moved.start).toBe(Math.round((start + 960) / 240) * 240);
    expect(desk.heard.at(-1)).toBe(key + 2);
    desk.session.dispatch({ type: 'undo' });
    expect(notes()).toBe(before);
    expect(desk.session.view.canUndo).toBe(false);
  });
  it('a finger scrolls over notes that are not selected', () => {
    const before = notes();
    desk.drag(editor, on(), place(4000, 60));
    expect(notes()).toBe(before);
  });
  it('the right edge of a selected note changes its length, and new notes get the same', () => {
    const { id, start, len } = first();
    desk.tap(editor, on());
    const [x, y] = on(len);
    desk.drag(editor, [x + 8, y], [x + 8 + 480 * editor.time.axis.zoom, y]);
    const { len: longer } = desk.region(1).notes.find((n) => n.id === id)!;
    expect((start + longer) % 240).toBe(0);
    expect(longer).toBeGreaterThan(len + 300);
    desk.tap(editor, place(2 * BAR + 100, 47));
    const added = desk.region(1).notes.find((n) => n.id === getSelection().notes[0])!;
    expect(added).toMatchObject({ start: 2 * BAR, key: 47, len: longer, string: 0 });
  });
  it('writes the key that is seen when the region is transposed', () => {
    desk.session.dispatch({ type: 'transposeRegion', region: desk.region(1).id, semitones: 12 });
    open(1);
    desk.tap(editor, place(BAR + 1500, 52));
    const added = desk.region(1).notes.find((n) => n.id === getSelection().notes[0])!;
    expect(added.key).toBe(40);
    expect(desk.heard.at(-1)).toBe(52);
  });
  it('a box selects, and all of it moves together or not at all', () => {
    editor.tool = 'select';
    desk.drag(editor, [PIANO_W + 2, RULER_H + 2], [place(BAR - 100, 40)[0], 338]);
    const inFirstBar = desk.region(1).notes.filter((n) => n.start < BAR - 100).map((n) => n.id);
    expect([...getSelection().notes].sort()).toEqual(inFirstBar.sort());
    const gaps = () => desk.region(1).notes.filter((n) => inFirstBar.includes(n.id)).map((n) => n.key - first().key);
    const before = gaps();
    const [x, y] = on();
    desk.drag(editor, [x, y], [x - 900, y]);
    expect(first().start).toBe(0);
    expect(gaps()).toEqual(before);
  });
  it('loudness changes by the same amount for all that is selected', () => {
    editor.selectAll();
    const before = desk.region(1).notes.map((n) => n.vel);
    const [x] = place(first().start, 40);
    desk.drag(editor, [x + 3, 400], [x + 3, 410]);
    const after = desk.region(1).notes.map((n) => n.vel);
    expect(after[0]).toBeLessThan(before[0]!);
    expect(new Set(after.map((v, i) => v - before[i]!)).size).toBe(1);
    desk.session.dispatch({ type: 'undo' });
    expect(desk.region(1).notes.map((n) => n.vel)).toEqual(before);
  });
  it('a tidied note moves by whole steps and ends up on a line', () => {
    desk.session.dispatch({ type: 'quantizeRegion', region: desk.region(1).id, quantize: { grid: 480, strength: 1, swing: 0 } });
    open(1);
    const { id, start } = first();
    desk.tap(editor, on(100));
    const [x, y] = on(100);
    desk.drag(editor, [x, y], [x + 500 * editor.time.axis.zoom, y]);
    expect(desk.region(1).notes.find((n) => n.id === id)!.start).toBe(start + 480);
  });
  it('deleting and moving by octaves', () => {
    const count = desk.region(1).notes.length;
    desk.tap(editor, on());
    const { key, id } = first();
    editor.transpose(12);
    expect(desk.region(1).notes.find((n) => n.id === id)!.key).toBe(key + 12);
    editor.delete();
    expect(desk.region(1).notes.length).toBe(count - 1);
    expect(getSelection().notes).toEqual([]);
  });
});
