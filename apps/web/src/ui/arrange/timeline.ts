/**
 * The timeline behind the canvas: where the view is, what a finger is doing, and which actions follow.
 * React mounts it and draws the buttons around it; nothing here depends on React or the DOM tree.
 */
import { barTicks, beatTicks } from '../../core/music';
import type { Cycle, EngineStatus, Project, Region, SessionView } from '../../core/model';
import { getSelection, setSelection, type Selection } from '../selection';
import { clamp, fitRange, gridAt, lengthName, placeName, snap, snapTo, tickAt, xOf, zoomAround, type TimeAxis } from './axis';
import type { Painter } from './canvas';
import { chosenIn, endOf, findRegion, findRegions, findSection, moveTo, onOneTrack, roomAt, songEnd, whatGoes, type Host, type Landing, type Place } from './commands';
import { CYCLE_H, drawSounding, drawTimeline, laneTop, LINE_H, ROW_H, rowHeight, TOP_H, type Carried, type Lifted, type Patch, type Scene } from './drawTimeline';
import type { GestureHandlers, Point2, PointerKind, Press } from './gestures';
import { Glide } from './glide';
import { cycleAt, dragCycle, HANDLE_PX, neighbourStarts, regionAt, sweepCycle, type Edge } from './regionHit';
import { TimeScroll, type Side } from './timeScroll';

/** Air left of the first bar, enough to grab a handle that stands on it. */
const MARGIN_PX = 28;
/** Dragging something this close to an edge scrolls. */
const EDGE_PX = 56;
const EDGE_SPEED = 900;
const MAGNET_PX = 12;
/** Bars are not blown up beyond this just because a song is short. */
const MAX_FIT_BAR_PX = 170;
const DOUBLE_TAP_MS = 380;
/** As far down as the signs at the ends of the cycle go. */
const CYCLE_TAP_H = CYCLE_H / 2 + 12;
/** From this width of the window on everything is a little larger, as in tokens.css. */
const WIDE_PX = 1400;

type Drag =
  | { kind: 'pan'; from: Point2; axis: TimeAxis; scrollY: number; lock: 'x' | 'y' | null }
  | { kind: 'move'; region: Region; group: Group; track: number; grabTick: number; grabY: number; start: number; to: number }
  | { kind: 'resize'; region: Region; grabTick: number; len: number }
  | { kind: 'trim'; region: Region; grabTick: number; start: number }
  | { kind: 'cycle'; edge: Edge; cycle: Cycle; grabTick: number; next: Cycle }
  | { kind: 'sweep'; from: number; cycle: Cycle; next: Cycle }
  | { kind: 'box'; from: { tick: number; y: number }; before: readonly number[] }
  | { kind: 'scrub'; tick: number };

/** What moves together. The region that is held is one of them. */
interface Group {
  places: readonly Place[];
  /** Only regions of one track can go to another. */
  isOneTrack: boolean;
  /** How far the first of them begins before the one that is held. */
  ahead: number;
}

export interface TimelineHost extends Host {
  /** Changes when another song is opened. */
  readonly song: string;
  seek(tick: number): void;
  openEditor(region: number): void;
  /**
   * What a guest in this song may change: a track, the song as a whole, or where it plays. Everything,
   * without it.
   */
  allows?(what: number | 'song' | 'transport'): boolean;
  /** In somebody else's song regions are selected one at a time. */
  readonly isGuest?: boolean;
}

/** What React shows around the canvas. */
export interface TimelineListener {
  /** `more`: tracks go on below what can be seen. */
  scrolled(scrollY: number, more: boolean): void;
  /** Tracks share the height, so it changes with their number. */
  rows(height: number): void;
  /** Where the playhead stands, and between which heights it leaves a name clear that it would cross. */
  playhead(x: number, recording: boolean, gaps: readonly Patch[]): void;
  /** The playhead left the view and the view does not follow: on which side it is. */
  lost(side: Side | null): void;
}

export class Timeline implements Painter, GestureHandlers {
  readonly time = new TimeScroll((axis, width) => ({
    min: -MARGIN_PX / axis.zoom,
    // The end of the song can go to the left third, so that there is always room to put things after it.
    max: this.#contentEnd() - (width * 0.35) / axis.zoom,
  }));
  scrollY = 0;
  /** The height of a track. */
  rowH = ROW_H;
  width = 0;
  height = 0;
  listener: TimelineListener | null = null;
  #carried: Carried | null = null;

  #drag: Drag | null = null;
  #finger: Point2 = { x: 0, y: 0 };
  #offer: Scene['offer'] = null;
  #bubble: Scene['bubble'] = null;
  #glideY = new Glide();
  #pinch: { axis: TimeAxis; span: number; middle: Point2; scrollY: number } | null = null;
  #lastFrame = 0;
  #playhead = 0;
  #lost: Side | null = null;
  #song: string;
  #lastTap = { region: -1, at: 0 };
  #stale = true;
  #drawn: Pick<Selection, 'regions' | 'section' | 'selecting'> & { view: SessionView | null } = { view: null, regions: [], section: null, selecting: false };
  #end = { project: null as Project | null, tick: 0 };
  #names: readonly Patch[] = [];
  #gaps: readonly Patch[] = [];
  #inLines = false;
  #more = false;
  #lit = { sign: '', axis: null as TimeAxis | null, scrollY: 0, rowH: 0, next: '' };

  constructor(private readonly host: TimelineHost) {
    this.#song = host.song;
  }

  get project(): Project {
    return this.host.view.project;
  }
  #allows(what: number | 'song' | 'transport' | undefined): boolean {
    return what !== undefined && (this.host.allows?.(what) ?? true);
  }
  get grid(): number {
    return gridAt(this.axis.zoom, this.project.timeSig);
  }
  get axis(): TimeAxis {
    return this.time.axis;
  }

  invalidate(): void {
    this.#stale = true;
  }
  /** While notes are edited every track is one line. */
  set inLines(on: boolean) {
    this.#inLines = on;
    this.#fitRows();
  }
  #fitRows(): void {
    if (this.height === 0) return;
    const isWide = (globalThis.innerWidth ?? WIDE_PX) >= WIDE_PX;
    const next = this.#inLines ? LINE_H : rowHeight(this.height - TOP_H, this.project.tracks.length, isWide);
    if (next === this.rowH) return;
    // The same tracks stay in sight.
    const scrollY = (this.scrollY / this.rowH) * next;
    this.rowH = next;
    this.listener?.rows(next);
    this.#setScrollY(scrollY);
    this.#stale = true;
  }
  /** A track header is being dragged; its lane goes with it. */
  carry(carried: Carried | null): void {
    this.#carried = carried;
    this.#stale = true;
  }

  // ------------------------------------------------------------------ where the view is

  resize(width: number, height: number): void {
    // Hidden behind a full-height editor: come back as it was.
    if (width === 0 || height === 0) return;
    this.width = this.time.width = width;
    this.height = height;
    this.#fitRows();
    if (this.axis.zoom === 0) this.showAll();
    this.time.limit();
    this.#setScrollY(this.scrollY);
    this.#showPlayhead(this.host.view.recording !== null);
    this.#stale = true;
  }

  showAll(): void {
    const bar = barTicks(this.project.timeSig);
    const end = Math.max(this.#contentEnd(), 8 * bar);
    const fitted = fitRange(0, end, this.width - MARGIN_PX, MARGIN_PX);
    const zoom = Math.min(fitted.zoom, MAX_FIT_BAR_PX / bar);
    this.time.stop();
    this.time.panTo({ zoom, scroll: -MARGIN_PX / zoom }, performance.now());
    this.#stale = true;
  }

  zoomBy(factor: number, x = this.width / 2): void {
    this.time.zoomBy(factor, x, performance.now());
    this.#stale = true;
  }
  scrollBy(dx: number, dy: number): void {
    this.time.scrollBy(dx, performance.now());
    this.#glideY.stop();
    this.#setScrollY(this.scrollY + dy);
    this.#stale = true;
  }
  throwY(pxPerSecond: number): void {
    this.#glideY.throw(pxPerSecond);
  }

  /** Scroll just far enough to see a region. */
  reveal(id: number): void {
    const place = findRegion(this.project, id);
    if (!place) return;
    this.revealTrack(place.track.id);
    const now = performance.now();
    const left = xOf(this.axis, place.region.start);
    const right = xOf(this.axis, endOf(place.region));
    if (right < EDGE_PX) this.time.easeBy(left - EDGE_PX, now);
    else if (left > this.width - EDGE_PX) this.time.easeBy(left - this.width / 3, now);
  }

  /** Up or down, until the track is in sight. */
  revealTrack(id: number | null): void {
    const row = this.project.tracks.findIndex((track) => track.id === id);
    if (row < 0) return;
    const top = row * this.rowH;
    const room = Math.max(this.rowH, this.height - TOP_H);
    const to = clamp(this.scrollY, top + this.rowH - room, top);
    if (to !== this.scrollY) this.#glideY.easeTo(this.scrollY, to, performance.now());
  }

  /** To the side, until a place in the song is in sight. */
  revealTick(tick: number): void {
    const x = xOf(this.axis, tick);
    if (x < 0 || x > this.width - EDGE_PX) this.time.easeBy(x - this.width / 3, performance.now());
  }

  /** The same for whatever is selected. Of a section the beginning matters more than the end. */
  revealSelected(): void {
    const { regions, section } = getSelection();
    const span = findSection(this.host.view, section);
    if (!span) return regions[0] === undefined ? undefined : this.reveal(regions[0]);
    const left = xOf(this.axis, span.start);
    const beyond = Math.max(0, xOf(this.axis, span.end) - (this.width - EDGE_PX));
    const by = left < 0 ? left - EDGE_PX : Math.max(0, Math.min(beyond, left - EDGE_PX));
    if (by !== 0) this.time.easeBy(by, performance.now());
  }

  catchPlayhead(): void {
    this.time.following = true;
    this.time.pageTo(this.#playhead, performance.now());
  }

  #contentEnd(): number {
    if (this.#end.project !== this.project) {
      this.#end = { project: this.project, tick: Math.max(songEnd(this.project), this.project.cycle.end) };
    }
    return Math.max(this.#end.tick, this.host.view.recording ? this.#playhead : 0);
  }

  #setScrollY(y: number): void {
    const deepest = Math.max(0, this.project.tracks.length * this.rowH - (this.height - TOP_H));
    const next = clamp(y, 0, deepest);
    if (next !== y) this.#glideY.stop();
    const more = next < deepest - 1;
    if (next === this.scrollY && more === this.#more) return;
    this.#more = more;
    this.scrollY = next;
    this.#stale = true;
    this.listener?.scrolled(next, more);
  }

  // ------------------------------------------------------------------ every frame

  frame(status: EngineStatus, playhead: number, now: number): boolean {
    const dt = Math.min(0.05, (now - this.#lastFrame) / 1000);
    this.#lastFrame = now;
    this.#playhead = this.#drag?.kind === 'scrub' ? this.#drag.tick : playhead;
    if (this.width === 0) return false;
    if (this.#song !== this.host.song) {
      this.#song = this.host.song;
      this.showAll();
    }

    const { view } = this.host;
    if (view.project !== this.#drawn.view?.project) {
      this.#fitRows();
      this.time.limit();
      this.#setScrollY(this.scrollY);
      this.#stale = true;
    }
    const rolling = status.state === 'playing' || status.state === 'recording';
    if (this.time.frame(this.#playhead, rolling, Boolean(this.#drag ?? this.#pinch), now, dt)) this.#stale = true;
    if (this.#glideY.active) this.#setScrollY(this.#glideY.step(this.scrollY, now, dt));
    if (this.#drag && this.#drag.kind !== 'pan') this.#scrollAtEdges(dt);
    const { regions, section, selecting } = getSelection();

    this.#showPlayhead(status.state === 'recording');
    this.#light(rolling);
    const lost = this.time.lost(this.#playhead);
    if (lost !== this.#lost) this.listener?.lost((this.#lost = lost));
    return (
      this.#stale ||
      view.recording !== null ||
      view.recording !== this.#drawn.view?.recording ||
      view.armed !== this.#drawn.view.armed ||
      regions !== this.#drawn.regions ||
      section !== this.#drawn.section ||
      selecting !== this.#drawn.selecting
    );
  }

  #showPlayhead(recording: boolean): void {
    const x = xOf(this.axis, this.#playhead);
    const gaps = this.#names.filter((name) => x > name.left && x < name.right);
    // Mostly none, and then always the same none.
    if (gaps.length > 0 || this.#gaps.length > 0) this.#gaps = gaps;
    this.listener?.playhead(x, recording, this.#gaps);
  }

  // ------------------------------------------------------------------ what sounds now

  /** The glass over the timeline, on which the notes that sound are lit. */
  readonly glass: Painter = {
    resize: () => (this.#lit.axis = null),
    frame: () => {
      const { sign, next, axis, scrollY, rowH } = this.#lit;
      if (sign === next && (sign === '' || (axis === this.axis && scrollY === this.scrollY && rowH === this.rowH))) return false;
      return this.width > 0;
    },
    draw: (ctx) => {
      const { next } = this.#lit;
      this.#lit = { sign: next, next, axis: this.axis, scrollY: this.scrollY, rowH: this.rowH };
      if (next === '') ctx.clearRect(0, 0, this.width, this.height);
      else drawSounding(ctx, this.#sounding());
    },
  };
  #sounding() {
    const { axis, scrollY, rowH, width, height } = this;
    return { axis, scrollY, rowH, width, height, tracks: this.project.tracks, playhead: this.#playhead };
  }
  #light(rolling: boolean): void {
    this.#lit.next = rolling && !this.#drag && !this.#carried ? drawSounding(null, this.#sounding()) : '';
  }

  #scrollAtEdges(dt: number): void {
    const { x, y } = this.#finger;
    const pull = (distance: number) => clamp(1 - distance / EDGE_PX, 0, 1) ** 1.5 * EDGE_SPEED * dt;
    const dx = pull(this.width - x) - pull(x);
    const drag = this.#drag;
    const goesDown = drag?.kind === 'box' || (drag?.kind === 'move' && drag.group.isOneTrack);
    const dy = goesDown ? pull(this.height - y) - pull(y - TOP_H) : 0;
    if (dx === 0 && dy === 0) return;
    const before = `${this.axis.scroll} ${this.scrollY}`;
    this.time.set({ ...this.axis, scroll: this.axis.scroll + dx / this.axis.zoom });
    this.#setScrollY(this.scrollY + dy);
    if (before === `${this.axis.scroll} ${this.scrollY}`) return;
    this.#stale = true;
    this.drag(this.#finger);
  }

  draw(ctx: CanvasRenderingContext2D): void {
    const { view } = this.host;
    const { project } = view;
    const { regions, section, selecting } = getSelection();
    this.#stale = false;
    this.#drawn = { view, regions, section, selecting };
    const drag = this.#drag;
    const alone = this.#alone();
    const cycling = drag?.kind === 'cycle' || drag?.kind === 'sweep' ? drag.next : null;
    const others = project.tracks.filter(({ id }) => !this.#allows(id));
    const { unfinished, names } = drawTimeline(ctx, {
      axis: this.axis,
      scrollY: this.scrollY,
      rowH: this.rowH,
      width: this.width,
      height: this.height,
      tracks: project.tracks,
      sig: project.timeSig,
      cycle: cycling ?? project.cycle,
      cycleHasEnds: this.#allows('song'),
      // For somebody who only listens there is nothing to tell apart.
      others: new Set(others.length < project.tracks.length ? others.map(({ id }) => id) : []),
      armed: view.armed,
      selected: new Set(regions),
      section: findSection(view, section),
      hasGrips: this.#allows(alone?.track.id),
      lifted: drag?.kind === 'move' ? this.#lifted(drag) : [],
      box: drag?.kind === 'box' ? { x0: xOf(this.axis, drag.from.tick), y0: drag.from.y - this.scrollY, x1: this.#finger.x, y1: this.#finger.y } : null,
      offer: this.#offer,
      recording: view.recording,
      playhead: this.#playhead,
      bubble: this.#bubble,
      carried: this.#carried,
    });
    this.#stale = unfinished;
    this.#names = names;
  }
  /** Regions of one track go with the finger, those of several stay on their own. */
  #lifted(drag: Extract<Drag, { kind: 'move' }>): Lifted[] {
    const { group, grabTick, grabY } = drag;
    const landings = this.#landings(drag);
    return group.places.map(({ region }, i) => {
      const lands = landings[i]!;
      return {
        region,
        lands,
        drums: this.project.tracks[lands.row]?.patch.category === 'drums',
        x: this.#finger.x - (grabTick - region.start) * this.axis.zoom,
        y: group.isOneTrack ? this.#finger.y - grabY : laneTop(lands.row, this.scrollY, this.rowH),
      };
    });
  }
  /** Where each of them comes down if the finger is lifted now. */
  #landings({ group, region: held, start, to }: Extract<Drag, { kind: 'move' }>): Landing[] {
    return group.places.map(({ track, region }) => ({
      row: group.isOneTrack ? to : this.project.tracks.findIndex(({ id }) => id === track.id),
      start: region.start + start - held.start,
      len: region.len,
    }));
  }

  // ------------------------------------------------------------------ gestures

  #trackAt(y: number): number {
    return Math.floor((y - TOP_H + this.scrollY) / this.rowH);
  }
  /**
   * The part of the cycle that a drag from here takes. Its ends reach down over the bar numbers, so that they are easy
   * to hit; only the playhead, when it stands right there, goes first. The desktop app has the same rule.
   */
  #cycleAt(at: Point2, kind: PointerKind): Edge | null {
    if (at.y >= TOP_H || !this.#allows('song')) return null;
    const { cycle } = this.project;
    const edge = cycleAt(cycle, this.axis, at.x, kind);
    if (at.y < CYCLE_H) return edge;
    const isTaken = edge !== 'body' && cycle.on && Math.abs(xOf(this.axis, this.#playhead) - at.x) > HANDLE_PX / 2;
    return isTaken ? edge : null;
  }
  /** On its line or its signs. What is beside them, or just below, counts as the ruler. */
  #isOnCycle({ x, y }: Point2, kind: PointerKind): boolean {
    return y < CYCLE_TAP_H && cycleAt(this.project.cycle, this.axis, x, kind) !== null;
  }
  /** `plain`: only where it is, for a tap that adds it or takes it away. Handles that stick out would cover its neighbours. */
  #regionAt(at: Point2, kind: PointerKind, plain = false) {
    if (at.y < TOP_H) return null;
    const track = this.project.tracks[this.#trackAt(at.y)];
    const alone = plain ? null : this.#alone();
    const hit = regionAt(track, this.axis, at.x, kind, alone?.region.id ?? null);
    if (!hit) return null;
    // Several are moved, and not made longer or shorter.
    const { regions } = getSelection();
    const isOneOfMany = !alone && regions.length > 1 && regions.includes(hit.region.id);
    return plain || isOneOfMany ? { ...hit, edge: 'body' as const } : hit;
  }

  // Selecting several belongs to one's own song, and to the time when no notes are open.
  get #maySelect(): boolean {
    return !this.host.isGuest && getSelection().editor === null;
  }
  get #isSelecting(): boolean {
    return this.#maySelect && getSelection().selecting;
  }
  /** A tap there adds a region or takes it away, and leaves the others selected. */
  #isAdding(at: Press): boolean {
    return this.#maySelect && (getSelection().selecting || at.shift || at.ctrl);
  }
  /** The region that is selected on its own, and so has handles. */
  #alone(): Place | null {
    if (this.#isSelecting) return null;
    const places = findRegions(this.project, getSelection().regions);
    return places.length === 1 ? places[0]! : null;
  }

  cursorAt(at: Point2): string {
    const { regions } = getSelection();
    if (this.#drag && this.#drag.kind !== 'pan') {
      return this.#drag.kind === 'move' ? 'grabbing' : this.#drag.kind === 'box' ? 'crosshair' : 'ew-resize';
    }
    if (at.y < TOP_H) {
      const edge = this.#cycleAt(at, 'mouse');
      if (edge) return edge === 'body' ? 'grab' : 'ew-resize';
      return this.#allows('transport') && !this.#isOnCycle(at, 'mouse') ? 'pointer' : 'default';
    }
    const hit = this.#regionAt(at, 'mouse', this.#isSelecting);
    if (this.#isSelecting) return !hit ? 'crosshair' : regions.includes(hit.region.id) ? 'grab' : 'pointer';
    if (hit && !this.#allows(this.project.tracks[this.#trackAt(at.y)]?.id)) return 'pointer';
    return hit ? (hit.edge === 'body' ? 'grab' : 'ew-resize') : 'default';
  }

  press(): void {
    this.time.stop();
    this.#glideY.stop();
  }

  tap(at: Press): void {
    if (at.y < TOP_H) {
      // A guest who may not is told so in return.
      const { cycle } = this.project;
      if (this.#isOnCycle(at, at.kind)) this.host.dispatch({ type: 'setCycle', cycle: { ...cycle, on: !cycle.on } });
      else this.host.seek(Math.max(0, snap(tickAt(this.axis, at.x), this.grid)));
      return;
    }
    if (this.#isAdding(at)) return this.#tapToAdd(at);
    const hit = this.#regionAt(at, at.kind);
    if (hit) {
      this.#setOffer(null);
      const now = performance.now();
      const again = this.#lastTap.region === hit.region.id && now - this.#lastTap.at < DOUBLE_TAP_MS;
      this.#lastTap = { region: hit.region.id, at: now };
      this.#select(hit.region.id);
      if (again && this.#allows(this.project.tracks[this.#trackAt(at.y)]?.id)) this.host.openEditor(hit.region.id);
      else this.reveal(hit.region.id);
      return;
    }
    this.#tapEmpty(at);
  }

  #tapToAdd(at: Press): void {
    this.#setOffer(null);
    // Two of these are no double tap.
    this.#lastTap = { region: -1, at: 0 };
    const hit = this.#regionAt(at, at.kind, true);
    const { regions } = getSelection();
    if (hit) {
      const { id } = hit.region;
      setSelection({ regions: regions.includes(id) ? regions.filter((one) => one !== id) : [...regions, id], notes: [] });
    } else if (!at.shift && !at.ctrl) this.#select(null);
  }

  #tapEmpty(at: Press): void {
    const track = this.project.tracks[this.#trackAt(at.y)];
    const tick = tickAt(this.axis, at.x);
    const offer = this.#offer;
    if (offer && track?.id === offer.track && tick >= offer.start && at.x <= xOf(this.axis, offer.start) + Math.max(48, offer.len * this.axis.zoom)) {
      this.#setOffer(null);
      this.addRegion(offer.track, offer.start, offer.len);
      return;
    }
    const hadSome = chosenIn(this.host.view, getSelection()) !== null;
    this.#select(null);
    const isFree = track && this.#allows(track.id) && tick >= 0 && !hadSome && !this.host.view.recording;
    const room = isFree ? roomAt(track, tick, this.project) : null;
    this.#setOffer(room && !offer ? { track: track!.id, ...room } : null);
  }

  /** Open what a track has at the playhead, or an empty region if there is room for one. */
  writeNotes(id: number): void {
    const track = this.project.tracks.find((one) => one.id === id);
    if (!track) return;
    const tick = this.#playhead;
    const here = track.regions.find((region) => tick >= region.start && tick < endOf(region));
    if (here) {
      this.#select(here.id);
      return this.host.openEditor(here.id);
    }
    const room = roomAt(track, tick, this.project);
    if (room) this.addRegion(id, room.start, room.len);
  }

  /** Put an empty region somewhere and open it, for writing notes by hand. */
  addRegion(track: number, start: number, len: number): void {
    const ids = new Set(this.project.tracks.flatMap((t) => t.regions.map((r) => r.id)));
    this.host.dispatch({ type: 'addRegion', track, start, len });
    const added = this.project.tracks.flatMap((t) => t.regions).find((r) => !ids.has(r.id));
    if (!added) return;
    this.#select(added.id);
    this.host.openEditor(added.id);
  }

  #setOffer(offer: Scene['offer']): void {
    if (offer === this.#offer) return;
    this.#offer = offer;
    this.#stale = true;
  }

  #select(region: number | null): void {
    const { regions, section, editor } = getSelection();
    if (region === null ? regions.length === 0 && section === null : regions.length === 1 && regions[0] === region) return;
    // An open editor shows whatever region is chosen next.
    setSelection({ region, notes: [], ...(editor !== null && region !== null && { editor: region }) });
  }

  hold(at: Press): boolean {
    // A slow tap is still a tap that adds; only a drag moves then.
    if (this.#isAdding(at)) return false;
    const hit = this.#regionAt(at, at.kind);
    if (!hit || !this.#allows(this.project.tracks[this.#trackAt(at.y)]?.id)) return false;
    this.#startMove(at, hit);
    this.drag(at);
    return true;
  }

  dragStart(at: Press, to: Point2): 'object' | 'pan' {
    this.#finger = to;
    this.#setOffer(null);
    const { cycle } = this.project;
    const grabTick = tickAt(this.axis, at.x);
    if (at.y < TOP_H) {
      const edge = this.#cycleAt(at, at.kind);
      if (edge) this.#drag = { kind: 'cycle', edge, cycle, grabTick, next: cycle };
      else if (at.y < CYCLE_H && this.#allows('song')) this.#drag = { kind: 'sweep', from: grabTick, cycle, next: cycle };
      else if (at.y >= CYCLE_H && this.#allows('transport')) this.#drag = { kind: 'scrub', tick: this.#playhead };
      else return this.#startPan(at, to);
      return 'object';
    }
    const isBoxing = this.#maySelect && (getSelection().selecting || at.shift);
    const hit = this.#regionAt(at, at.kind, isBoxing);
    const isSelected = hit !== null && getSelection().regions.includes(hit.region.id);
    if (isBoxing && !isSelected) {
      this.#drag = { kind: 'box', from: { tick: grabTick, y: at.y + this.scrollY }, before: getSelection().regions };
      return 'object';
    }
    // With a finger only what is selected moves, so that scrolling never drags things along.
    const isFixed = !this.#allows(this.project.tracks[this.#trackAt(at.y)]?.id);
    if (!hit || isFixed || (at.kind === 'touch' && !isSelected)) return this.#startPan(at, to);
    const { region } = hit;
    if (hit.edge === 'body') {
      this.#startMove(at, hit);
      return 'object';
    }
    this.#select(region.id);
    if (hit.edge === 'right') this.#drag = { kind: 'resize', region, grabTick, len: region.len };
    else this.#drag = { kind: 'trim', region, grabTick, start: region.start };
    return 'object';
  }

  /** One of several that are selected takes the others along; any other one is selected by it. */
  #startMove(at: Point2, { region }: Place): void {
    if (!getSelection().regions.includes(region.id)) this.#select(region.id);
    const places = findRegions(this.project, getSelection().regions);
    const ahead = region.start - Math.min(...places.map((one) => one.region.start));
    const group = { places, isOneTrack: onOneTrack(places), ahead };
    const track = this.#trackAt(at.y);
    const grabTick = tickAt(this.axis, at.x);
    const grabY = at.y - laneTop(track, this.scrollY, this.rowH);
    this.#drag = { kind: 'move', region, group, track, grabTick, grabY, start: region.start, to: track };
    this.#finger = { x: at.x, y: at.y };
    this.#stale = true;
  }

  #startPan(from: Point2, to: Point2): 'pan' {
    const dx = Math.abs(to.x - from.x);
    const dy = Math.abs(to.y - from.y);
    const lock = dx > 2 * dy ? 'x' : dy > 2 * dx ? 'y' : null;
    // From where the finger is now, so that the slop does not show as a jump.
    this.#drag = { kind: 'pan', from: { ...to }, axis: this.axis, scrollY: this.scrollY, lock };
    return 'pan';
  }
  panStart(at: Point2): void {
    this.#drag = { kind: 'pan', from: { ...at }, axis: this.axis, scrollY: this.scrollY, lock: null };
  }

  drag(to: Point2): void {
    this.#finger = { x: to.x, y: to.y };
    const drag = this.#drag;
    if (!drag) return;
    this.#stale = true;
    const tick = tickAt(this.axis, to.x);
    const { grid } = this;
    const sig = this.project.timeSig;
    const reach = MAGNET_PX / this.axis.zoom;
    switch (drag.kind) {
      case 'pan': {
        const { axis, from, lock } = drag;
        if (lock !== 'y') {
          this.time.panTo({ ...axis, scroll: axis.scroll - (to.x - from.x) / axis.zoom }, performance.now());
        }
        if (lock !== 'x') this.#setScrollY(drag.scrollY - (to.y - from.y));
        return;
      }
      case 'move': {
        const { tracks } = this.project;
        const { places, isOneTrack, ahead } = drag.group;
        const over = clamp(this.#trackAt(to.y), 0, tracks.length - 1);
        // From one track to another is a change of the song.
        const row = isOneTrack && this.#allows('song') ? over : drag.track;
        const moving = new Set(places.map((one) => one.region.id));
        const magnets = [drag.region.start, ...neighbourStarts(tracks[row]!, drag.region, moving)];
        drag.start = Math.max(ahead, snapTo(drag.region.start + tick - drag.grabTick, grid, magnets, reach));
        drag.to = row;
        // The song stays as it is until the drop, and until then the bubble says what would go.
        const goes = whatGoes(tracks, this.#landings(drag), moving);
        this.#say(placeName(drag.start, sig) + (goes && `, ${goes}`), to);
        return;
      }
      case 'resize': {
        const { region } = drag;
        const wanted = endOf(region) + tick - drag.grabTick;
        const times = Math.max(1, Math.round((wanted - region.start) / region.contentLen));
        const magnets = [endOf(region), region.start + times * region.contentLen];
        const end = Math.max(region.start + Math.min(grid, region.len), snapTo(wanted, grid, magnets, reach));
        const len = end - region.start;
        if (len !== drag.len) this.host.dispatch({ type: 'resizeRegion', region: region.id, len });
        drag.len = len;
        const now = findRegion(this.project, region.id)?.region ?? region;
        const repeats = now.len / now.contentLen;
        const loops = repeats > 1.001 ? `, plays ${Math.round(repeats * 10) / 10} times` : '';
        this.#say(lengthName(now.len, sig) + loops, to);
        return;
      }
      case 'trim': {
        const { region } = drag;
        const start = Math.max(0, snapTo(region.start + tick - drag.grabTick, grid, [region.start], reach));
        if (start !== drag.start) this.host.dispatch({ type: 'trimRegionStart', region: region.id, start });
        drag.start = start;
        const now = findRegion(this.project, region.id)?.region ?? region;
        this.#say(`${placeName(now.start, sig)}, ${lengthName(now.len, sig)}`, to);
        return;
      }
      case 'box':
        return setSelection({ regions: [...drag.before, ...this.#regionsIn(drag.from, to)] });
      case 'cycle':
      case 'sweep': {
        const step = Math.max(grid, beatTicks(sig));
        const { kind } = drag;
        const range = kind === 'cycle' ? dragCycle(drag.cycle, drag.edge, tick - drag.grabTick, step) : sweepCycle(drag.from, tick, step);
        const next = { ...range, on: true };
        const moved = next.start !== drag.next.start || next.end !== drag.next.end;
        drag.next = next;
        // Switching it on is an undo step of its own, so a cycle that was off waits for the finger to lift.
        if (moved && this.project.cycle.on) this.host.dispatch({ type: 'setCycle', cycle: next });
        this.#say(`${placeName(next.start, sig)} to ${placeName(next.end, sig).toLowerCase()}`, { x: to.x, y: TOP_H - 46 });
        return;
      }
      case 'scrub': {
        const at = Math.max(0, snap(tick, grid));
        if (at !== drag.tick) this.host.seek(at);
        drag.tick = at;
        this.#say(placeName(at, sig), { x: to.x, y: TOP_H - 40 });
      }
    }
  }

  /** What a box touches, from where it began to the finger. */
  #regionsIn(from: { tick: number; y: number }, to: Point2): number[] {
    const [start, end] = [from.tick, tickAt(this.axis, to.x)].sort((a, b) => a - b) as [number, number];
    const [top, bottom] = [from.y, to.y + this.scrollY].sort((a, b) => a - b).map((y) => (y - TOP_H) / this.rowH) as [number, number];
    return this.project.tracks.flatMap((track, row) =>
      row + 1 <= top || row >= bottom ? [] : track.regions.filter((r) => endOf(r) > start && r.start < end).map((r) => r.id),
    );
  }

  /** Above the finger, where a hand does not hide it. */
  #say(text: string, at: Point2): void {
    this.#bubble = { text, x: at.x - 40, y: Math.max(TOP_H + 6, at.y - 92) };
  }

  dragEnd(velocity: Point2, cancelled: boolean): void {
    const drag = this.#drag;
    this.#drag = null;
    this.#bubble = null;
    this.#stale = true;
    if (!drag) return;
    if (drag.kind === 'pan') {
      if (drag.lock !== 'y') this.time.throw(-velocity.x);
      if (drag.lock !== 'x') this.#glideY.throw(-velocity.y);
      return;
    }
    if (drag.kind === 'box') {
      if (cancelled) setSelection({ regions: drag.before });
      return;
    }
    if (drag.kind === 'move') {
      // Last comes the move itself: the end of a gesture would take back what the song has to say about it.
      this.host.dispatch({ type: 'endGesture' });
      const track = this.project.tracks[drag.to];
      const isElsewhere = drag.start !== drag.region.start || drag.to !== drag.track;
      if (!cancelled && track && isElsewhere) this.host.dispatch(moveTo(drag.group.places, drag.region, track.id, drag.start));
      return;
    }
    if (cancelled) this.#putBack(drag);
    else if ((drag.kind === 'cycle' || drag.kind === 'sweep') && !this.project.cycle.on) {
      this.host.dispatch({ type: 'setCycle', cycle: drag.next });
    }
    if (drag.kind !== 'scrub') this.host.dispatch({ type: 'endGesture' });
  }

  /** The system took the finger away, or Escape was pressed: as if nothing had happened. */
  #putBack(drag: Drag): void {
    const { cycle } = this.project;
    if (drag.kind === 'resize' && drag.len !== drag.region.len) {
      this.host.dispatch({ type: 'resizeRegion', region: drag.region.id, len: drag.region.len });
    } else if (drag.kind === 'trim' && drag.start !== drag.region.start) {
      this.host.dispatch({ type: 'trimRegionStart', region: drag.region.id, start: drag.region.start });
    } else if ((drag.kind === 'cycle' || drag.kind === 'sweep') && cycle.on) {
      this.host.dispatch({ type: 'setCycle', cycle: drag.cycle });
    }
  }

  pinchStart(a: Point2, b: Point2): void {
    this.#drag = null;
    this.#pinch = {
      axis: this.axis,
      span: Math.max(40, Math.abs(a.x - b.x)),
      middle: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 },
      scrollY: this.scrollY,
    };
  }
  pinch(a: Point2, b: Point2): void {
    const from = this.#pinch;
    if (!from) return;
    const middle = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
    // Fingers above each other say nothing about time, so the span never counts as less than 40 px.
    const zoomed = zoomAround(from.axis, from.middle.x, Math.max(40, Math.abs(a.x - b.x)) / from.span);
    const scroll = zoomed.scroll - (middle.x - from.middle.x) / zoomed.zoom;
    this.time.panTo({ zoom: zoomed.zoom, scroll }, performance.now());
    this.#setScrollY(from.scrollY - (middle.y - from.middle.y));
    this.#stale = true;
  }
  pinchEnd(): void {
    this.#pinch = null;
  }
}
