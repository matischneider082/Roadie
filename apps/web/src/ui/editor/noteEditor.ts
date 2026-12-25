/**
 * The note editor behind its canvas: what is in view, what a finger is doing, and which actions follow.
 * Like `Timeline`, it depends on neither React nor the DOM tree.
 */
import { beatTicks, PPQ } from '../../core/music';
import type { EngineStatus, Note, Region } from '../../core/model';
import { clamp, fitRange, placeName, snapDown, snapTo, tickAt, xOf, zoomAround, type TimeAxis } from '../arrange/axis';
import type { Painter } from '../arrange/canvas';
import { findRegion, type Host } from '../arrange/commands';
import type { GestureHandlers, Point2, PointerKind, Press } from '../arrange/gestures';
import { Glide } from '../arrange/glide';
import { eachHeard, type HeardNote } from '../arrange/heard';
import { TimeScroll, type Side } from '../arrange/timeScroll';
import { getSelection, setSelection } from '../selection';
import { drawEditor, DRUM_W, eachLoudness, LOUDNESS_H, loudnessY, noteX, PIANO_W, RULER_H, type EditorScene } from './drawEditor';
import { hitNote, louder, moveNotes, resizeNotes, transposeNotes, type NoteEdge } from './noteEdits';
import { drumRows, pianoRows, type Rows } from './rows';
import type { Sounder } from './sounder';

const MARGIN_PX = 24;
const EDGE_PX = 48;
const EDGE_SPEED = 700;
const NEW_VELOCITY = 88;
/** Without the lane at least this much is left for notes. */
const MIN_NOTES_PX = 150;

export type Tool = 'draw' | 'select';

type Drag =
  | { kind: 'pan'; from: Point2; axis: TimeAxis; scrollY: number; lock: 'x' | 'y' | null }
  | { kind: 'move'; notes: Note[]; anchor: HeardNote; grabTick: number; grabRow: number; ticks: number; rows: number }
  | { kind: 'resize'; notes: Note[]; anchor: HeardNote; grabTick: number; ticks: number }
  | { kind: 'loudness'; notes: Note[]; anchor: Note; fromY: number; by: number }
  | { kind: 'marquee'; from: { tick: number; y: number }; keep: readonly number[] }
  | { kind: 'keys'; key: number }
  | { kind: 'scrub'; tick: number };

export interface EditorHost extends Host {
  seek(tick: number): void;
}

export interface EditorListener {
  playhead(x: number | null, recording: boolean): void;
  lost(side: Side | null): void;
}

/** Kept between regions, because a player settles on them. */
const habits = { grid: PPQ / 4, length: 0, tool: 'draw' as Tool, loudness: true };

export class NoteEditor implements Painter, GestureHandlers {
  readonly time = new TimeScroll((axis, width) => {
    const { start, len } = this.region;
    const end = start + len - (width * 0.4) / axis.zoom;
    return { min: start - MARGIN_PX / axis.zoom, max: end };
  });
  scrollY = 0;
  rowH = 22;
  width = 0;
  height = 0;
  region: Region;
  rows: Rows;
  listener: EditorListener | null = null;
  onHabits: (() => void) | null = null;

  #drag: Drag | null = null;
  #finger: Point2 = { x: 0, y: 0 };
  #pinch: { axis: TimeAxis; scrollY: number; rowH: number; spanX: number; spanY: number; middle: Point2 } | null = null;
  #glideY = new Glide();
  #bubble: EditorScene['bubble'] = null;
  #playhead = 0;
  #lastFrame = 0;
  #stale = true;
  #drawnNotes: readonly number[] | null = null;
  #lost: Side | null = null;
  /** The user has chosen what part of the keyboard to see; from then on it stays. */
  #ownRows = false;

  constructor(
    private readonly host: EditorHost,
    private readonly sounder: Sounder,
    region: Region,
    drums: boolean,
  ) {
    this.region = region;
    this.rows = drums ? drumRows(region.notes.map((n) => n.key + region.transpose)) : pianoRows;
  }

  // ------------------------------------------------------------------ settings

  get tool(): Tool {
    return habits.tool;
  }
  set tool(tool: Tool) {
    habits.tool = tool;
    this.#changedHabit();
  }
  get grid(): number {
    return habits.grid;
  }
  set grid(grid: number) {
    habits.grid = grid;
    habits.length = 0;
    this.#changedHabit();
  }
  get showsLoudness(): boolean {
    return habits.loudness;
  }
  set showsLoudness(on: boolean) {
    habits.loudness = on;
    this.#changedHabit();
  }
  #changedHabit(): void {
    this.#stale = true;
    this.onHabits?.();
  }

  get #gutter(): number {
    return this.rows.drums ? DRUM_W : PIANO_W;
  }
  /** How far left of the first bar its drawing begins, so that whoever places it can have that bar where it belongs. */
  get lead(): number {
    return this.#gutter + MARGIN_PX;
  }
  get #loudnessH(): number {
    return habits.loudness && this.height - RULER_H - LOUDNESS_H >= MIN_NOTES_PX ? LOUDNESS_H : 0;
  }
  get #notesH(): number {
    return Math.max(1, this.height - RULER_H - this.#loudnessH);
  }

  /** The region as it is now. False when it is gone. */
  sync(): boolean {
    const place = findRegion(this.host.view.project, this.region.id);
    if (!place) return false;
    if (place.region !== this.region) {
      this.region = place.region;
      if (this.rows.drums) this.#keepRows();
      this.time.limit();
      this.#stale = true;
    }
    return true;
  }
  /** Notes on a drum that had no row yet. */
  #keepRows(): void {
    const missing = this.region.notes.some((n) => {
      const key = n.key + this.region.transpose;
      return this.rows.keyAt(this.rows.rowOf(key)) !== key;
    });
    if (missing) this.rows = drumRows(this.region.notes.map((n) => n.key + this.region.transpose));
  }

  get selected(): Note[] {
    const ids = new Set(getSelection().notes);
    return ids.size === 0 ? [] : this.region.notes.filter((n) => ids.has(n.id));
  }

  // ------------------------------------------------------------------ view

  resize(width: number, height: number): void {
    if (width === 0 || height === 0) return;
    const first = this.width === 0;
    const middle = this.scrollY + this.#notesH / 2;
    this.width = width;
    this.height = height;
    this.time.width = width - this.#gutter;
    if (first) this.fit();
    else if (this.#ownRows) this.#setScrollY(middle - this.#notesH / 2);
    else this.#fitRows();
    this.time.limit();
    this.#stale = true;
  }

  /** Show the notes as large as they fit, but not larger than is pleasant to look at. */
  fit(): void {
    const { region } = this;
    const { width } = this.time;
    const once = Math.min(region.len, region.contentLen);
    const fitted = fitRange(region.start, region.start + once, width, MARGIN_PX);
    const beat = beatTicks(this.host.view.project.timeSig);
    const zoom = clamp(fitted.zoom, 30 / beat, 190 / beat);
    this.time.stop();
    this.time.set({ zoom, scroll: region.start - MARGIN_PX / zoom });
    this.#fitRows();
    this.#stale = true;
  }

  /** All rows with notes in view, and a little around them. */
  #fitRows(): void {
    const { region, rows } = this;
    const used = region.notes.map((n) => rows.rowOf(clamp(n.key + region.transpose, 0, 127)));
    const middle = rows.drums ? rows.count / 2 : rows.rowOf(57);
    const low = rows.drums ? 0 : Math.min(...used, middle - 7) - (used.length ? 2 : 0);
    const high = rows.drums ? rows.count - 1 : Math.max(...used, used.length ? -Infinity : middle + 7) + 2;
    const top = used.length && !rows.drums ? Math.min(...used) - 2 : low;
    this.rowH = clamp(this.#notesH / (high - top + 1), rows.drums ? 15 : used.length ? 7 : 22, rows.drums ? 40 : 30);
    this.#setScrollY(((top + high + 1) / 2) * this.rowH - this.#notesH / 2);
  }

  zoomBy(factor: number, x: number): void {
    this.time.zoomBy(factor, x - this.#gutter, performance.now());
    this.#stale = true;
  }
  scrollBy(dx: number, dy: number): void {
    this.time.scrollBy(dx, performance.now());
    this.#glideY.stop();
    if (dy !== 0) this.#ownRows = true;
    this.#setScrollY(this.scrollY + dy);
    this.#stale = true;
  }
  catchPlayhead(): void {
    this.time.following = true;
    this.time.pageTo(this.#playhead, performance.now());
  }

  #setScrollY(y: number): void {
    const spare = this.rows.count * this.rowH - this.#notesH;
    // Fewer rows than fit, as with drums on a tall screen, sit in the middle.
    const next = spare < 0 ? spare / 2 : clamp(y, 0, spare);
    if (next !== y) this.#glideY.stop();
    if (next !== this.scrollY) this.#stale = true;
    this.scrollY = next;
  }
  /** Rows change height; the one that was under `fromY` ends up under `toY`. */
  #scaleRows(rowH: number, scrollY: number, oldRowH: number, fromY: number, toY: number): void {
    this.#ownRows = true;
    const row = (fromY - RULER_H + scrollY) / oldRowH;
    this.rowH = clamp(rowH, 7, 56);
    this.#setScrollY(row * this.rowH - (toY - RULER_H));
  }

  // ------------------------------------------------------------------ every frame

  frame(status: EngineStatus, playhead: number, now: number): boolean {
    const dt = Math.min(0.05, (now - this.#lastFrame) / 1000);
    this.#lastFrame = now;
    if (this.width === 0) return false;
    this.#playhead = this.#drag?.kind === 'scrub' ? this.#drag.tick : playhead;
    const { start, len } = this.region;
    const rolling = status.state === 'playing' || status.state === 'recording';
    const inside = this.#playhead >= start && this.#playhead < start + len;
    const busy = Boolean(this.#drag ?? this.#pinch) || !inside;
    if (this.time.frame(this.#playhead, rolling, busy, now, dt)) this.#stale = true;
    if (this.#glideY.active) this.#setScrollY(this.#glideY.step(this.scrollY, now, dt));
    if (this.#drag && this.#drag.kind !== 'pan' && this.#drag.kind !== 'keys') this.#scrollAtEdges(dt);

    const x = xOf(this.time.axis, this.#playhead) + this.#gutter;
    this.listener?.playhead(x >= this.#gutter - 1 ? x : null, status.state === 'recording');
    const lost = inside ? this.time.lost(this.#playhead) : null;
    if (lost !== this.#lost) this.listener?.lost((this.#lost = lost));
    return this.#stale || getSelection().notes !== this.#drawnNotes;
  }
  invalidate(): void {
    this.#stale = true;
  }

  #scrollAtEdges(dt: number): void {
    const { x, y } = this.#finger;
    const pull = (distance: number) => clamp(1 - distance / EDGE_PX, 0, 1) ** 1.5 * EDGE_SPEED * dt;
    const { kind } = this.#drag!;
    const dx = kind === 'loudness' ? 0 : pull(this.width - x) - pull(x - this.#gutter);
    const vertical = kind === 'move' || kind === 'marquee';
    const dy = vertical ? pull(RULER_H + this.#notesH - y) - pull(y - RULER_H) : 0;
    if (dx === 0 && dy === 0) return;
    const { axis } = this.time;
    this.time.set({ ...axis, scroll: axis.scroll + dx / axis.zoom });
    this.#setScrollY(this.scrollY + dy);
    this.#stale = true;
    this.drag(this.#finger);
  }

  draw(ctx: CanvasRenderingContext2D): void {
    this.#stale = false;
    const { notes } = getSelection();
    this.#drawnNotes = notes;
    const drag = this.#drag;
    drawEditor(ctx, {
      axis: this.time.axis,
      scrollY: this.scrollY,
      rowH: this.rowH,
      width: this.width,
      height: this.height,
      loudnessH: this.#loudnessH,
      gutter: this.#gutter,
      region: this.region,
      rows: this.rows,
      sig: this.host.view.project.timeSig,
      // While notes are tidied, the lines are those they are pulled to.
      grid: this.region.quantize.grid || this.grid,
      selected: new Set(this.selected.map((n) => n.id)),
      sounding: this.sounder.keys,
      marquee:
        drag?.kind === 'marquee'
          ? { x0: noteX({ axis: this.time.axis, gutter: this.#gutter }, drag.from.tick), y0: drag.from.y - this.scrollY, x1: this.#finger.x, y1: this.#finger.y }
          : null,
      bubble: this.#bubble,
    });
  }

  // ------------------------------------------------------------------ what is where

  #tickAt(x: number): number {
    return tickAt(this.time.axis, x - this.#gutter);
  }
  #rowAt(y: number): number {
    return (y - RULER_H + this.scrollY) / this.rowH;
  }
  #zone(at: Point2): 'ruler' | 'keys' | 'loudness' | 'notes' {
    if (at.y < RULER_H) return 'ruler';
    if (at.y >= RULER_H + this.#notesH) return 'loudness';
    return at.x < this.#gutter ? 'keys' : 'notes';
  }

  /** The note under a pointer. Selected ones win, then the nearest, then the shortest. */
  #noteAt(at: Point2, kind: PointerKind): { heard: HeardNote; edge: NoteEdge } | null {
    const { axis } = this.time;
    const chosen = new Set(getSelection().notes);
    const slack = kind === 'touch' ? 12 : 2;
    let best: { heard: HeardNote; edge: NoteEdge } | null = null;
    let score = Infinity;
    const around = 60 / axis.zoom;
    const tick = this.#tickAt(at.x);
    eachHeard(this.region, tick - around, tick + around, (heard) => {
      const isChosen = chosen.has(heard.note.id) && heard.repeat === 0;
      const box = {
        x: xOf(axis, heard.start) + this.#gutter,
        y: RULER_H + this.rows.rowOf(heard.key) * this.rowH - this.scrollY,
        w: Math.max(this.rows.drums ? 14 : 4, (heard.end - heard.start) * axis.zoom),
        h: this.rowH,
      };
      const reach = isChosen ? (kind === 'touch' ? 34 : 6) : 0;
      const hit = hitNote(box, at.x, at.y, slack, reach);
      if (!hit) return;
      // The handle that sticks out of a selected note beats near misses, but not a note right under the finger.
      const handle = isChosen && hit.edge === 'right' && hit.miss > 0;
      const value = handle ? 800 : hit.miss * 1000 + (isChosen ? 0 : 400) + Math.min(300, box.w);
      if (value >= score) return;
      score = value;
      // Only the mouse grabs the edge of a note that is not selected yet; drums have no length to change.
      const edge = this.rows.drums || (!isChosen && kind === 'touch') ? 'body' : hit.edge;
      best = { heard: { ...heard }, edge };
    });
    return best;
  }

  #barAt(at: Point2): Note | null {
    const { axis } = this.time;
    const chosen = new Set(getSelection().notes);
    const top = RULER_H + this.#notesH;
    let best: Note | null = null;
    let score = Infinity;
    const scene = { axis, gutter: this.#gutter, region: this.region };
    eachLoudness(scene, at.x - 40, at.x + 40, ({ note }, x) => {
      const dx = Math.abs(x - at.x);
      if (dx > 24) return;
      const away = dx + Math.abs(loudnessY(note.vel, top, this.height) - at.y) * 0.3 - (chosen.has(note.id) ? 30 : 0);
      if (away < score) {
        score = away;
        best = note;
      }
    });
    return best;
  }

  cursorAt(at: Point2): string {
    if (this.#drag) return this.#drag.kind === 'resize' ? 'ew-resize' : this.#drag.kind === 'loudness' ? 'ns-resize' : 'grabbing';
    const zone = this.#zone(at);
    if (zone === 'loudness') return this.#barAt(at) ? 'ns-resize' : 'default';
    if (zone !== 'notes') return 'pointer';
    const hit = this.#noteAt(at, 'mouse');
    if (hit) return hit.edge === 'right' ? 'ew-resize' : 'grab';
    return this.tool === 'draw' ? 'copy' : 'crosshair';
  }

  // ------------------------------------------------------------------ gestures

  press(at: Press): void {
    this.time.stop();
    this.#glideY.stop();
    if (this.#zone(at) !== 'keys') return;
    const key = this.rows.keyAt(this.#rowAt(at.y));
    this.#drag = { kind: 'keys', key };
    this.sounder.press(key);
  }

  tap(at: Press): void {
    if (this.#drag?.kind === 'keys') {
      this.sounder.release(this.#drag.key);
      this.#drag = null;
      return;
    }
    const zone = this.#zone(at);
    if (zone === 'ruler') return this.host.seek(Math.max(0, snapTo(this.#tickAt(at.x), Math.max(this.grid, 1))));
    if (zone === 'loudness') {
      const note = this.#barAt(at);
      return this.#choose(note ? [note.id] : []);
    }
    const hit = this.#noteAt(at, at.kind);
    if (hit) {
      const { note, key } = hit.heard;
      const { notes } = getSelection();
      const toggles = this.tool === 'select' || at.shift || at.ctrl;
      if (toggles && notes.includes(note.id)) return this.#choose(notes.filter((id) => id !== note.id));
      this.#choose(toggles ? [...notes, note.id] : [note.id]);
      this.sounder.tap([{ key, vel: note.vel }]);
      return;
    }
    if (this.tool === 'select') return this.#choose([]);
    this.#addNote(at);
  }

  #addNote(at: Point2): void {
    const { region } = this;
    const grid = this.#step;
    const at0 = this.#tickAt(at.x);
    const tick = Math.max(region.start, snapDown(at0, grid));
    if (at0 < region.start || tick >= region.start + region.len) return this.#choose([]);
    const heardKey = this.rows.keyAt(this.#rowAt(at.y));
    const key = heardKey - region.transpose;
    if (key < 0 || key > 127) return;
    const len = habits.length || Math.max(grid, PPQ / 8);
    const known = new Set(region.notes.map((n) => n.id));
    this.host.dispatch({
      type: 'addNote',
      region: region.id,
      note: { start: tick - region.start, len, key, vel: NEW_VELOCITY, string: 0 },
    });
    this.sync();
    this.#choose(this.region.notes.filter((n) => !known.has(n.id)).map((n) => n.id));
    this.sounder.tap([{ key: heardKey, vel: NEW_VELOCITY }]);
  }

  /** Tidied notes are pulled to that grid, so nothing finer can be aimed at. */
  get #step(): number {
    return Math.max(this.grid, this.region.quantize.grid);
  }

  #choose(notes: readonly number[]): void {
    const now = getSelection().notes;
    if (now.length === notes.length && notes.every((id, i) => now[i] === id)) return;
    setSelection({ notes });
  }

  hold(at: Press): boolean {
    if (this.#zone(at) !== 'notes') return false;
    this.#finger = { x: at.x, y: at.y };
    const hit = this.#noteAt(at, at.kind);
    if (hit) this.#startMove(at, hit.heard);
    else this.#startMarquee(at, []);
    this.#stale = true;
    return true;
  }

  dragStart(at: Press, to: Point2): 'object' | 'pan' {
    this.#finger = to;
    if (this.#drag?.kind === 'keys') return 'object';
    const zone = this.#zone(at);
    if (zone === 'ruler') {
      this.#drag = { kind: 'scrub', tick: this.#playhead };
      return 'object';
    }
    if (zone === 'loudness') {
      const note = Math.abs(to.y - at.y) >= Math.abs(to.x - at.x) ? this.#barAt(at) : null;
      if (!note) return this.#startPan(at, to);
      if (!getSelection().notes.includes(note.id)) this.#choose([note.id]);
      this.#drag = { kind: 'loudness', notes: this.selected, anchor: note, fromY: at.y, by: 0 };
      return 'object';
    }
    const hit = this.#noteAt(at, at.kind);
    const isChosen = hit && hit.heard.repeat === 0 && getSelection().notes.includes(hit.heard.note.id);
    // As in the timeline, a finger moves only what is selected; otherwise it scrolls or selects.
    if (hit && (isChosen || at.kind !== 'touch')) {
      if (hit.edge === 'body') this.#startMove(at, hit.heard);
      else {
        if (!isChosen) this.#choose([hit.heard.note.id]);
        this.#drag = { kind: 'resize', notes: this.selected, anchor: hit.heard, grabTick: this.#tickAt(at.x), ticks: 0 };
      }
      return 'object';
    }
    if (this.tool === 'select' || at.shift) {
      this.#startMarquee(at, at.shift ? getSelection().notes : []);
      return 'object';
    }
    return this.#startPan(at, to);
  }

  #startMove(at: Point2, anchor: HeardNote): void {
    if (!getSelection().notes.includes(anchor.note.id)) {
      this.#choose([anchor.note.id]);
      this.sounder.tap([{ key: anchor.key, vel: anchor.note.vel }]);
    }
    this.#drag = {
      kind: 'move',
      notes: this.selected,
      anchor,
      grabTick: this.#tickAt(at.x),
      grabRow: Math.floor(this.#rowAt(at.y)),
      ticks: 0,
      rows: 0,
    };
  }
  #startMarquee(at: Point2, keep: readonly number[]): void {
    this.#drag = { kind: 'marquee', from: { tick: this.#tickAt(at.x), y: at.y + this.scrollY }, keep };
    this.#choose(keep);
  }
  #startPan(from: Point2, to: Point2): 'pan' {
    const dx = Math.abs(to.x - from.x);
    const dy = Math.abs(to.y - from.y);
    const lock = dx > 2.5 * dy ? 'x' : dy > 2.5 * dx ? 'y' : null;
    this.#drag = { kind: 'pan', from: { ...to }, axis: this.time.axis, scrollY: this.scrollY, lock };
    return 'pan';
  }
  panStart(at: Point2): void {
    this.#drag = { kind: 'pan', from: { ...at }, axis: this.time.axis, scrollY: this.scrollY, lock: null };
  }

  #update(notes: Note[]): void {
    this.host.dispatch({ type: 'updateNotes', region: this.region.id, notes });
    this.sync();
  }

  drag(to: Point2): void {
    this.#finger = { x: to.x, y: to.y };
    const drag = this.#drag;
    if (!drag) return;
    this.#stale = true;
    const tick = this.#tickAt(to.x);
    const sig = this.host.view.project.timeSig;
    const { region, rows } = this;
    switch (drag.kind) {
      case 'pan': {
        const { axis, from, lock } = drag;
        if (lock !== 'y') this.time.panTo({ ...axis, scroll: axis.scroll - (to.x - from.x) / axis.zoom }, performance.now());
        if (lock !== 'x') {
          this.#ownRows = true;
          this.#setScrollY(drag.scrollY - (to.y - from.y));
        }
        return;
      }
      case 'keys': {
        const key = rows.keyAt(this.#rowAt(to.y));
        if (key === drag.key) return;
        this.sounder.release(drag.key);
        this.sounder.press(key);
        drag.key = key;
        return;
      }
      case 'scrub': {
        const at = Math.max(0, snapTo(tick, Math.max(this.grid, 1)));
        if (at !== drag.tick) this.host.seek(at);
        drag.tick = at;
        return;
      }
      case 'move': {
        const { anchor } = drag;
        const wanted = tick - drag.grabTick;
        const step = this.#step;
        // A tidied note is already pulled to its line, so it moves by whole steps from there.
        const ticks =
          region.quantize.grid > 0
            ? Math.round(wanted / step) * step
            : snapTo(anchor.start + wanted, step, [anchor.start], step / 2) - anchor.start;
        const down = Math.floor(this.#rowAt(to.y)) - drag.grabRow;
        if (ticks !== drag.ticks || down !== drag.rows) {
          const moved = moveNotes(drag.notes, ticks, down, region, rows);
          this.#update(moved);
          if (down !== drag.rows) this.sounder.tap(moved.map((n) => ({ key: clamp(n.key + region.transpose, 0, 127), vel: n.vel })));
          drag.ticks = ticks;
          drag.rows = down;
        }
        const now = this.region.notes.find((n) => n.id === anchor.note.id);
        if (!now) return;
        const row = rows.rowOf(clamp(now.key + region.transpose, 0, 127));
        const heardAt = anchor.start + now.start - anchor.note.start;
        this.#say(`${rows.name(row)}, ${placeName(heardAt, sig).toLowerCase()}`, to);
        return;
      }
      case 'resize': {
        const end = drag.anchor.start + drag.anchor.note.len;
        const wanted = end + tick - drag.grabTick;
        const ticks = Math.max(snapTo(wanted, this.grid, [end], this.grid / 2), drag.anchor.start + Math.min(this.grid || 60, drag.anchor.note.len)) - end;
        if (ticks !== drag.ticks) this.#update(resizeNotes(drag.notes, ticks));
        drag.ticks = ticks;
        const beats = (drag.anchor.note.len + ticks) / beatTicks(sig);
        this.#say(`${Math.round(beats * 100) / 100} ${beats === 1 ? 'beat' : 'beats'}`, to);
        return;
      }
      case 'loudness': {
        const by = Math.round(((drag.fromY - to.y) / (this.#loudnessH - 20)) * 127);
        if (by !== drag.by) this.#update(louder(drag.notes, by));
        drag.by = by;
        const vel = clamp(drag.anchor.vel + by, 1, 127);
        this.#say(`Loudness ${Math.round((vel / 127) * 100)} %`, { x: to.x, y: RULER_H + this.#notesH + 50 });
        return;
      }
      case 'marquee':
        this.#choose([...new Set([...drag.keep, ...this.#notesIn(drag.from, to)])]);
    }
  }

  #notesIn(from: { tick: number; y: number }, to: Point2): number[] {
    const ticks = [from.tick, this.#tickAt(to.x)].sort((a, b) => a - b) as [number, number];
    const ys = [from.y, to.y + this.scrollY].sort((a, b) => a - b) as [number, number];
    const [top, bottom] = ys.map((y) => (y - RULER_H) / this.rowH) as [number, number];
    const found: number[] = [];
    eachHeard(this.region, ticks[0], ticks[1], ({ note, repeat, key }) => {
      const row = this.rows.rowOf(key);
      if (repeat === 0 && row + 1 > top && row < bottom) found.push(note.id);
    });
    return found;
  }

  #say(text: string, at: Point2): void {
    this.#bubble = { text, x: at.x - 40, y: Math.max(2, at.y - 88) };
  }

  dragEnd(velocity: Point2, cancelled: boolean): void {
    const drag = this.#drag;
    this.#drag = null;
    this.#bubble = null;
    this.#stale = true;
    if (!drag) return;
    switch (drag.kind) {
      case 'pan':
        if (drag.lock !== 'y') this.time.throw(-velocity.x);
        if (drag.lock !== 'x') this.#glideY.throw(-velocity.y);
        return;
      case 'keys':
        return this.sounder.release(drag.key);
      case 'marquee':
      case 'scrub':
        return;
      case 'resize':
        if (!cancelled && drag.ticks !== 0) habits.length = Math.max(60, drag.anchor.note.len + drag.ticks);
        break;
    }
    if (cancelled) this.#update(drag.notes);
    this.host.dispatch({ type: 'endGesture' });
  }

  pinchStart(a: Point2, b: Point2): void {
    if (this.#drag?.kind === 'keys') this.sounder.release(this.#drag.key);
    this.#drag = null;
    this.#pinch = {
      axis: this.time.axis,
      scrollY: this.scrollY,
      rowH: this.rowH,
      spanX: Math.abs(a.x - b.x),
      spanY: Math.abs(a.y - b.y),
      middle: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 },
    };
  }
  /** Each direction zooms by how far the fingers spread in it, unless they started almost level. */
  pinch(a: Point2, b: Point2): void {
    const from = this.#pinch;
    if (!from) return;
    const ratio = (now: number, then: number) => (then + 60) / 60 > 2 ? now / then : (now + 120) / (then + 120);
    const middle = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
    const level = from.spanY < from.spanX * 0.4;
    const upright = from.spanX < from.spanY * 0.4;
    const x = from.middle.x - this.#gutter;
    const zoomed = zoomAround(from.axis, x, upright ? 1 : ratio(Math.abs(a.x - b.x), from.spanX));
    const scroll = zoomed.scroll - (middle.x - from.middle.x) / zoomed.zoom;
    this.time.panTo({ zoom: zoomed.zoom, scroll }, performance.now());
    const rowH = level ? from.rowH : from.rowH * ratio(Math.abs(a.y - b.y), from.spanY);
    this.#scaleRows(rowH, from.scrollY, from.rowH, from.middle.y, middle.y);
    this.#stale = true;
  }
  pinchEnd(): void {
    this.#pinch = null;
  }

  // ------------------------------------------------------------------ buttons and keys

  selectAll(): void {
    this.#choose(this.region.notes.filter((n) => n.start < this.region.contentLen).map((n) => n.id));
  }
  delete(): void {
    const notes = this.selected.map((n) => n.id);
    if (notes.length > 0) this.host.dispatch({ type: 'deleteNotes', region: this.region.id, notes });
    this.#choose([]);
  }
  transpose(semitones: number): void {
    const moved = transposeNotes(this.selected, semitones);
    if (!moved || moved.length === 0) return;
    this.#update(moved);
    this.sounder.tap(moved.map((n) => ({ key: clamp(n.key + this.region.transpose, 0, 127), vel: n.vel })));
  }
  nudge(steps: number): void {
    const { selected } = this;
    if (selected.length === 0) return;
    this.#update(moveNotes(selected, steps * (this.#step || PPQ / 16), 0, this.region, this.rows));
  }

  /** Returns whether the key meant something here. */
  key(event: KeyboardEvent): boolean {
    const command = event.ctrlKey || event.metaKey;
    if (command) {
      if (event.key.toLowerCase() !== 'a') return false;
      this.selectAll();
      return true;
    }
    if (getSelection().notes.length === 0 || this.selected.length === 0) return false;
    switch (event.key) {
      case 'Delete':
      case 'Backspace':
        this.delete();
        return true;
      case 'Escape':
        this.#choose([]);
        return true;
      case 'ArrowLeft':
        this.nudge(-1);
        return true;
      case 'ArrowRight':
        this.nudge(1);
        return true;
      case 'ArrowUp':
      case 'ArrowDown': {
        const up = event.key === 'ArrowUp' ? 1 : -1;
        if (this.rows.drums) this.#update(moveNotes(this.selected, 0, -up, this.region, this.rows));
        else this.transpose(event.shiftKey ? up * 12 : up);
        return true;
      }
    }
    return false;
  }
}
