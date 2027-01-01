/** Fingers on the timeline and the note editor, with the real document behind them. */
import { beforeEach, describe, expect, it, vi } from 'vitest';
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
  /** All that the canvas says. */
  const written = (): string[] => {
    const said: string[] = [];
    const ctx = new Proxy({}, {
      get: (_, name) => (...args: unknown[]) => {
        if (name === 'fillText') said.push(String(args[0]));
        return { width: 10 };
      },
      set: () => true,
    });
    vi.stubGlobal('window', { devicePixelRatio: 1 });
    vi.stubGlobal('document', { createElement: () => ({ getContext: () => ctx }) });
    timeline.draw(ctx as never);
    vi.unstubAllGlobals();
    return said;
  };
  it('a drag says what it would replace, and changes nothing before the drop', () => {
    const machine = new Gestures(timeline);
    const to = (bar: number, track: number) => machine.move(1, ...at(bar, track), (desk.now += 16));
    const [x, y] = at(3, 1);
    machine.down({ id: 1, x, y, kind: 'mouse', shift: false, ctrl: false }, (desk.now += 500));
    const { name } = desk.region(3);
    to(5, 1);
    expect(written()).toContain('Bar 3');
    to(3, 3);
    expect(written()).toContain(`Bar 1, replaces ${name}`);
    to(7, 3);
    expect(written()).toContain(`Bar 5, replaces part of ${name}`);
    expect([desk.actions, desk.layout]).toEqual([[], START]);
    machine.up(1, (desk.now += 200));
    expect(desk.layout).toBe('2:0+8 3:0+4 3:4+8');
    // The move is the last thing that is done, or the end of the gesture would take back what the song says about it.
    expect(desk.actions.map(({ type }) => type)).toEqual(['endGesture', 'moveRegion']);
    expect(desk.session.view.notice).toBe('This replaced part of another block. Undo brings it back.');
    desk.undoGives(START);
  });
  it('every drop is a step of its own', () => {
    desk.drag(timeline, at(3, 1), at(4, 1), 'mouse');
    desk.drag(timeline, at(4, 1), at(6, 1), 'mouse');
    expect(desk.layout).toBe('1:3+8 2:0+8 3:0+8');
    desk.undoGives('1:1+8 2:0+8 3:0+8');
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
    it('beside the cycle, and just below its line, a tap is one on the ruler', () => {
      desk.session.dispatch({ type: 'setCycle', cycle: { on: true, start: 0, end: 4 * BAR } });
      desk.tap(timeline, [at(6, 0)[0], strip]);
      desk.tap(timeline, [at(2, 0)[0], CYCLE_H - 2]);
      expect(desk.seeks).toEqual([6 * BAR, 2 * BAR]);
      expect(cycle()).toBe('on 0-4');
      // The signs at its ends belong to it.
      desk.tap(timeline, [at(4, 0)[0] - 4, CYCLE_H / 2 + 10]);
      expect(cycle()).toBe('off 0-4');
    });
    it('what a guest may not do is sent all the same, and comes back with the reason', () => {
      const host = Object.create(desk.host, { allows: { value: () => false }, isGuest: { value: true } });
      timeline = new Timeline(host);
      timeline.resize(1306, 648);
      desk.tap(timeline, [at(4, 0)[0], strip]);
      desk.tap(timeline, [at(3, 0)[0], TOP_H - 20]);
      expect(desk.actions.map(({ type }) => type)).toEqual(['setCycle']);
      expect(desk.seeks).toEqual([3 * BAR]);
      // A drag would have to show something that does not happen.
      desk.drag(timeline, [at(8, 0)[0], strip], [at(4, 0)[0], strip]);
      expect(desk.actions).toHaveLength(1);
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
  it('leads to the notes at the playhead, or puts an empty block there', () => {
    const [keys, bass] = desk.tracks.map(({ id }) => id);
    timeline.frame(emptyStatus(), 2 * BAR + 10, 16);
    timeline.writeNotes(bass!);
    expect(desk.opened).toBe(desk.region(1).id);
    expect(desk.actions, 'they are there already').toEqual([]);
    timeline.writeNotes(keys!);
    expect(desk.layout).toBe(`0:2+4 ${START}`);
    expect(desk.opened).toBe(desk.region(0).id);
    desk.undoGives(START);
  });
  it('scrolls to a track only if there is one', () => {
    timeline.resize(1306, TOP_H + ROW_H);
    const settle = () => {
      const now = performance.now();
      for (let i = 0; i < 60; i++) timeline.frame(emptyStatus(), 0, now + i * 16);
      return timeline.scrollY;
    };
    timeline.revealTrack(desk.tracks[2]!.id);
    expect(settle()).toBe(2 * ROW_H);
    timeline.revealTrack(null);
    expect(settle()).toBe(2 * ROW_H);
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
  it('has its bars below those of the tracks, where it is as long as the song', () => {
    // Both are placed so that bar 1 stands at the same line, here that of a wide window.
    const [width, line] = [1536, 328];
    const timeline = new Timeline(desk.host);
    timeline.resize(width - line + 28, 648);
    editor.resize(width - line + editor.lead, 420);
    editor.fit();
    for (const bar of [0, 1, 4, 8]) {
      const above = xOf(timeline.axis, bar * BAR) - 28;
      expect(xOf(editor.time.axis, bar * BAR) + PIANO_W - editor.lead, `bar ${bar + 1}`).toBeCloseTo(above, 3);
    }
  });
  it.each([[390, 3], [320, 2.5]])('shows more than a bar or two on a phone %i px wide', (width, bars) => {
    const phone = new NoteEditor(desk.host, new Sounder({ status: emptyStatus(), touchOn: () => {}, touchOff: () => {} }, () => {}), desk.region(1), false);
    // The pedal it stands in is 16 px narrower than the window.
    phone.resize(width - 16, 320);
    const { zoom, scroll } = phone.time.axis;
    expect(scroll).toBeLessThan(0);
    expect((scroll + phone.time.width / zoom) / BAR).toBeGreaterThanOrEqual(bars);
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
  describe('without a pointer', () => {
    const key = (name: string, shiftKey = false) => editor.key({ key: name, shiftKey, ctrlKey: false, metaKey: false } as KeyboardEvent);
    const chosen = () => getSelection().notes;
    const note = (id = chosen()[0]) => desk.region(1).notes.find((n) => n.id === id)!;
    const playheadAt = (tick: number) => void editor.frame(emptyStatus(), tick, (desk.now += 16));

    it('Left and Right choose the note at the playhead, and go on from the one that was let go of', () => {
      const ids = editor.region.notes.map(({ id }) => id);
      playheadAt(0);
      expect(editor.words).toBe('');
      expect(key('ArrowRight')).toBe(true);
      expect(chosen()).toEqual([ids[0]]);
      expect(desk.heard).toEqual([first().key]);
      expect(editor.words).toBe('D2, bar 1, beat 1');
      for (const [way, next] of [['ArrowRight', 1], ['ArrowRight', 2], ['ArrowLeft', 1]] as const) {
        expect(key('Escape')).toBe(true);
        expect(chosen()).toEqual([]);
        key(way);
        expect(chosen()).toEqual([ids[next]]);
      }
      // The playhead is somewhere else now, and so is what somebody listens to.
      key('Escape');
      playheadAt(4 * BAR);
      key('ArrowLeft');
      expect(Math.abs(note().start - 4 * BAR)).toBeLessThan(960);
      expect(desk.actions, 'choosing changes nothing').toEqual([]);
    });
    it('stays at the last one, and has none to choose in an empty block', () => {
      const { id } = editor.region.notes.at(-1)!;
      playheadAt(8 * BAR - 1);
      key('ArrowRight');
      expect(chosen()).toEqual([id]);
      key('Escape');
      key('ArrowRight');
      expect(chosen()).toEqual([id]);
      desk.session.dispatch({ type: 'deleteNotes', region: editor.region.id, notes: editor.region.notes.map((n) => n.id) });
      editor.sync();
      expect(editor.words).toBe('');
      expect(key('ArrowRight')).toBe(false);
    });
    it('goes on from where a deleted note was', () => {
      const [, , third, fourth] = editor.region.notes.map(({ id }) => id);
      setSelection({ notes: [third!] });
      key('Delete');
      expect(chosen()).toEqual([]);
      key('ArrowRight');
      expect(chosen()).toEqual([fourth]);
    });
    it('Shift with the arrows changes the length to the next line of the grid, and says it', () => {
      const before = notes();
      const { id, start, len } = first();
      setSelection({ notes: [id] });
      key('ArrowRight', true);
      const line = (Math.floor((start + len) / 240) + 1) * 240;
      expect(note(id).start + note(id).len).toBe(line);
      expect(editor.words).toMatch(/^[\d.]+ beats?$/);
      for (let i = 0; i < 40; i++) key('ArrowLeft', true);
      expect(note(id).len, 'a note is never shorter than a step').toBe(240);
      expect(editor.words).toBe('0.25 beats');
      desk.session.dispatch({ type: 'endGesture' });
      desk.session.dispatch({ type: 'undo' });
      expect(notes(), 'one step back').toBe(before);
      editor.sync();
      expect(editor.words, 'what it said is no longer true').toBe('D2, bar 1, beat 1');
    });
    it('plus and minus change the loudness, which is heard and said', () => {
      const { id, vel, key: pitch } = first();
      setSelection({ notes: [id] });
      key('+');
      expect(note(id).vel).toBe(vel + 6);
      expect(editor.words).toBe(`Loudness ${Math.round(((vel + 6) / 127) * 100)} %`);
      expect(desk.heard.at(-1)).toBe(pitch);
      key('-');
      expect(note(id).vel).toBe(vel);
      setSelection({ notes: editor.region.notes.slice(0, 3).map((n) => n.id) });
      expect(editor.words).toBe('3 notes selected');
      setSelection({ notes: [] });
      expect(key('+'), 'of nothing there is no loudness').toBe(false);
    });
    it('Enter writes a note at the playhead, and the next one right behind it', () => {
      editor.grid = 480;
      playheadAt(2 * BAR + 500);
      editor.write();
      const one = note();
      expect(one.start).toBe(2 * BAR + 480);
      expect(editor.words).toMatch(/, bar 3, beat 1 \+ ½$/);
      key('ArrowUp');
      editor.write();
      expect(note()).toMatchObject({ start: one.start + one.len, key: one.key + 1, len: one.len });
      expect(chosen()).not.toEqual([one.id]);
      // At the end of the block there is no room for another.
      const count = desk.region(1).notes.length;
      setSelection({ notes: [editor.region.notes.at(-1)!.id] });
      for (let i = 0; i < 20; i++) editor.write();
      expect(editor.words).toBe('The block ends here');
      expect(desk.region(1).notes.length).toBeLessThan(count + 20);
      expect(Math.max(...desk.region(1).notes.map((n) => n.start))).toBeLessThan(8 * BAR);
    });
    it('nobody is led to what is silent behind the end of a shorter block', () => {
      desk.session.dispatch({ type: 'resizeRegion', region: editor.region.id, len: 2 * BAR });
      editor.sync();
      const heard = desk.region(1).notes.filter((n) => n.start < 2 * BAR);
      expect(heard.length).toBeLessThan(desk.region(1).notes.length);
      playheadAt(2 * BAR - 1);
      for (let i = 0; i < 2; i++) {
        key('ArrowRight');
        expect(chosen()).toEqual([heard.at(-1)!.id]);
        key('Escape');
      }
      for (let i = 0; i < 10; i++) editor.write();
      expect(editor.words).toBe('The block ends here');
      expect(note().start).toBeLessThan(2 * BAR);
    });
    it('a note that is chosen comes into sight', () => {
      editor.zoomBy(6, 700);
      playheadAt(0);
      key('ArrowRight');
      key('Escape');
      playheadAt(7 * BAR);
      key('ArrowRight');
      const now = performance.now();
      for (let i = 0; i < 60; i++) editor.frame(emptyStatus(), 7 * BAR, now + i * 16);
      const [x, y] = place(editor.region.start + note().start, note().key + editor.region.transpose);
      expect(x).toBeGreaterThan(PIANO_W);
      expect(x).toBeLessThan(1536);
      expect(y).toBeGreaterThan(RULER_H);
      expect(y).toBeLessThan(420 - 80);
    });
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
  it.each([[420, 80], [246, 72], [174, 48]])('at a height of %i px loudness has a lane of %i px', (height, lane) => {
    editor.resize(1536, height);
    desk.tap(editor, on());
    const was = first().vel;
    const [x] = place(first().start, 40);
    desk.drag(editor, [x + 3, height - lane + 4], [x + 3, height - lane + 14]);
    expect(first().vel).toBeLessThan(was);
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
