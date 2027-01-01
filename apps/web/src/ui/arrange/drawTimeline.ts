/** Draws the timeline: ruler, cycle strip, lanes and regions with their notes. Reads a scene, changes nothing. */
import type { Cycle, RecordingPreview, Region, TimeSig, Track } from '../../core/model';
import { fromPalette, mix, palette, READ, RECORDED, STRING_COLORS } from '../controls/palette';
import { gridLines, xOf, type TimeAxis } from './axis';
import type { Landing } from './commands';
import { crisp, drawBubble, drawMarquee, fitText, labelFont, type Marquee } from './canvas';
import { eachHeard, keyRange, keyRanks } from './heard';
import { drawLabel, MAX_CARD_PX, RegionCards } from './sprites';

/** The cycle and below it the bar numbers: one zone, over all of which the ends of the cycle can be taken. */
export const CYCLE_H = 36;
export const RULER_H = 40;
export const TOP_H = CYCLE_H + RULER_H;

/** The least a track needs for its name and, below it, what one does with it. */
export const ROW_H = 96;
/** The same while notes are edited: one line. */
export const LINE_H = 52;
/** Tracks share the height there is, up to this. */
const MOST_H = { wide: 138, narrow: 120 };

/** How high every track is when `tracks` of them share `room`. */
export function rowHeight(room: number, tracks: number, wide: boolean): number {
  const share = Math.floor(room / Math.max(1, tracks));
  return Math.max(ROW_H, Math.min(wide ? MOST_H.wide : MOST_H.narrow, share));
}

/** Clear above and below a region. */
const padOf = (rowH: number): number => (rowH < ROW_H ? 4 : Math.round(rowH * 0.05));
const regionHeight = (rowH: number): number => rowH - 2 * padOf(rowH);

/** Where the name stands and no note goes. A track that is one line shows no name. */
const NAME_H = 26;
const CORNER = 3;

const shade = fromPalette(() => ({
  /** What a loop repeats is a little further back than what was played. */
  repeat: mix(palette.body, palette.ground, 0.45),
  /** And what belongs to somebody else is behind one's own. */
  other: mix(palette.body, palette.ground, 0.55),
  otherRepeat: mix(palette.body, palette.ground, 0.75),
}));

export interface Scene {
  axis: TimeAxis;
  scrollY: number;
  /** The height of a track. */
  rowH: number;
  width: number;
  height: number;
  tracks: readonly Track[];
  sig: TimeSig;
  cycle: Cycle;
  /** Without the signs at its ends, by which it is taken, for a guest who may not change it. */
  cycleHasEnds: boolean;
  /** The tracks that a guest may not change, beside one that they may. */
  others: ReadonlySet<number>;
  armed: number | null;
  selected: ReadonlySet<number>;
  /** The section that is selected: its bars are lit on every track. */
  section: { start: number; end: number } | null;
  /** Only one that can be changed alone gets grips. */
  hasGrips: boolean;
  /** The regions that are being dragged are drawn a second time, under the finger. */
  lifted: readonly Lifted[];
  /** Drawn to select what it touches, from one corner to the other. */
  box: Marquee | null;
  /** An empty place that was tapped, offering to put a region there. */
  offer: { track: number; start: number; len: number } | null;
  recording: RecordingPreview | null;
  playhead: number;
  bubble: { text: string; x: number; y: number } | null;
  /** A track that is being carried to another place by its header. */
  carried: Carried | null;
}

export interface Lifted {
  region: Region;
  drums: boolean;
  x: number;
  y: number;
  lands: Landing;
}

export interface Carried {
  from: number;
  to: number;
  dy: number;
}

/** How far a lane, or a track header, is out of its place while a track is being carried. */
export function carriedBy(index: number, { from, to, dy }: Carried, rowH: number): number {
  if (index === from) return dy;
  if (index > from && index <= to) return -rowH;
  if (index < from && index >= to) return rowH;
  return 0;
}

export const laneTop = (index: number, scrollY: number, rowH: number): number => TOP_H + index * rowH - scrollY;

/** The name of a region as it was drawn. What runs through it leaves it clear. */
export interface Patch {
  left: number;
  right: number;
  top: number;
  bottom: number;
}
export interface Drawn {
  /** Some of it is only roughly right and should be drawn again soon. */
  unfinished: boolean;
  names: Patch[];
}

const cards = new RegionCards();

export function drawTimeline(ctx: CanvasRenderingContext2D, scene: Scene): Drawn {
  const { width, height, axis, tracks, scrollY, rowH } = scene;
  const names: Patch[] = [];
  cards.begin();
  // The enamel of the window shows through.
  ctx.clearRect(0, 0, width, height);
  drawGrid(ctx, scene, height);
  // Regions that scroll up end below the ruler.
  ctx.save();
  ctx.beginPath();
  ctx.rect(0, TOP_H, width, height - TOP_H);
  ctx.clip();

  const anySolo = tracks.some((t) => t.mix.solo);
  const away = new Set(scene.lifted.map(({ region }) => region.id));
  const drawLane = (track: Track, index: number) => {
    const top = laneTop(index, scrollY, rowH) + (scene.carried ? carriedBy(index, scene.carried, rowH) : 0);
    if (top > height || top + rowH < TOP_H) return;
    const drums = track.patch.category === 'drums';
    const silent = track.mix.mute || (anySolo && !track.mix.solo);
    const other = scene.others.has(track.id);
    for (const region of track.regions) {
      if (xOf(axis, region.start) > width || xOf(axis, region.start + region.len) < 0) continue;
      if (away.has(region.id)) drawSlot(ctx, scene, region, top);
      else {
        const name = drawRegion(ctx, scene, region, xOf(axis, region.start), top, { drums, silent, other, selected: scene.selected.has(region.id) });
        if (name && name.bottom > TOP_H) names.push({ ...name, top: Math.max(TOP_H, name.top) });
      }
    }
    if (scene.recording?.track === track.id) drawTake(ctx, scene, scene.recording, top);
    if (scene.offer?.track === track.id) drawOffer(ctx, scene, scene.offer, top);
  };
  const carried = scene.carried?.from ?? -1;
  tracks.forEach((track, index) => index !== carried && drawLane(track, index));
  if (tracks[carried]) {
    drawLane(tracks[carried], carried);
  }
  if (scene.section) drawSection(ctx, scene, scene.section);
  for (const { lands } of scene.lifted) drawLanding(ctx, scene, lands, laneTop(lands.row, scrollY, rowH));
  ctx.globalAlpha = 0.9;
  for (const { region, drums, x, y } of scene.lifted) {
    // One under a finger stays in sight; of several, those above scroll away with their tracks.
    const top = scene.lifted.length === 1 ? Math.max(TOP_H - padOf(rowH), y) : y;
    drawRegion(ctx, scene, region, x, top, { drums, silent: false, other: false, selected: true });
  }
  ctx.globalAlpha = 1;
  if (scene.box) drawMarquee(ctx, scene.box);
  ctx.restore();

  drawTop(ctx, scene);
  if (scene.bubble) drawBubble(ctx, scene.bubble.text, scene.bubble.x, scene.bubble.y, width);
  cards.end();
  return { unfinished: cards.unfinished, names };
}

/** A slice of time, so a region that goes on past it is lit only as far as the section goes. */
function drawSection(ctx: CanvasRenderingContext2D, { axis, width, height }: Scene, { start, end }: { start: number; end: number }): void {
  const left = Math.max(-20, xOf(axis, start));
  const right = Math.min(width + 20, xOf(axis, end));
  if (right <= left) return;
  ctx.fillStyle = palette.ivory;
  // Weak enough for the notes to keep their colours.
  ctx.globalAlpha = 0.11;
  ctx.fillRect(left, TOP_H, right - left, height - TOP_H);
  ctx.globalAlpha = 1;
  for (const x of [left, right - 1.5]) ctx.fillRect(x, TOP_H, 1.5, height - TOP_H);
}

function drawGrid(ctx: CanvasRenderingContext2D, { axis, width, sig }: Scene, bottom: number): void {
  if (bottom <= TOP_H) return;
  ctx.fillStyle = palette.hair;
  for (const line of gridLines(axis, width, sig)) {
    if (line.kind !== 'bar') continue;
    ctx.globalAlpha = line.label === null ? 0.35 : 0.75;
    ctx.fillRect(crisp(xOf(axis, line.tick)), TOP_H, 1, bottom - TOP_H);
  }
  ctx.globalAlpha = 1;
}

/** Returns where its name stands, if it has one here. */
function drawRegion(
  ctx: CanvasRenderingContext2D,
  scene: Scene,
  region: Region,
  x: number,
  laneY: number,
  { drums, silent, other, selected }: { drums: boolean; silent: boolean; other: boolean; selected: boolean },
): Patch | null {
  const { axis, width, rowH } = scene;
  const { zoom } = axis;
  const y = crisp(laneY + padOf(rowH));
  const h = regionHeight(rowH);
  // A hair between neighbours, and the bar line beside it stays free.
  const left = crisp(x + 1);
  const w = Math.max(3, region.len * zoom - 2);
  if (left > width || left + w < 0) return null;
  const before = ctx.globalAlpha;
  ctx.globalAlpha = before * (silent || region.muted ? 0.38 : 1);

  const [body, repeat] = selected ? [palette.touch, palette.touch] : other ? [shade.other, shade.otherRepeat] : [palette.body, shade.repeat];
  drawBody(ctx, scene, region, left, y, w, h, body, repeat);
  if (region.len * zoom <= MAX_CARD_PX) {
    const full = region.len * zoom;
    const image = cards.get(region, drums, zoom, h, (inner) => paintRegion(inner, region, drums, zoom, 0, 0, h, 0, full));
    if (image) ctx.drawImage(image, left, y, Math.max(3, full), h);
    else paintRegion(ctx, region, null, zoom, left, y, h, -20, width + 20);
  } else {
    // Far beyond the edges the corners and the outline cannot be seen, and huge shapes are slow.
    paintRegion(ctx, region, drums, zoom, left, y, h, -20, width + 20);
  }
  if (h < NAMED_H) {
    ctx.globalAlpha = before;
    if (selected) drawSelection(ctx, width, left, y, w, h, scene.hasGrips);
    return null;
  }

  // The name stays in view while its region slides out to the left.
  const nameX = Math.max(left + 9, 9);
  const room = left + w - nameX - 8;
  const once = region.contentLen * zoom;
  const most = once < region.len * zoom ? Math.min(room, Math.max(once - 14, room / 3)) : room;
  ctx.font = NAME_FONT;
  const name = most > 14 ? fitText(ctx, region.muted ? `${region.name} (muted)` : region.name, most) : '';
  const wide = name ? ctx.measureText(name).width : 0;
  if (name) drawLabel(ctx, name, NAME_FONT, selected ? palette.ivory : palette.quiet, nameX, y + NAME_H / 2 + 1);
  ctx.globalAlpha = before;
  if (selected) drawSelection(ctx, width, left, y, w, h, scene.hasGrips);
  return name ? { left: nameX - 5, right: nameX + wide + 5, top: y + 3, bottom: y + NAME_H } : null;
}

const NAME_FONT = `400 15px ${READ}`;
/** A lower region has no room for a name. */
const NAMED_H = 60;

/** The only thing on the page with a body, because it is music. */
function drawBody(
  ctx: CanvasRenderingContext2D,
  { axis, width }: Scene,
  region: Region,
  x: number,
  y: number,
  w: number,
  h: number,
  body: string,
  repeat: string,
): void {
  // Far beyond the edges the corners cannot be seen, and huge shapes are slow.
  const left = Math.max(x, -20);
  const right = Math.min(x + w, width + 20);
  if (right <= left) return;
  const box = (from: number, corners: number | number[], color: string) => {
    ctx.beginPath();
    ctx.roundRect(from, y, right - from, h, corners);
    ctx.fillStyle = color;
    ctx.fill();
  };
  const corner = Math.min(CORNER, (right - left) / 2);
  box(left, corner, body);
  const repeats = Math.max(left, x + region.contentLen * axis.zoom);
  if (repeat !== body && region.len > region.contentLen && repeats < right) box(repeats, repeats === left ? corner : [0, corner, corner, 0], repeat);
}

function drawSelection(ctx: CanvasRenderingContext2D, width: number, x: number, y: number, w: number, h: number, grips: boolean): void {
  const left = Math.max(x, -20);
  const right = Math.min(x + w, width + 20);
  ctx.beginPath();
  ctx.roundRect(left + 0.75, y + 0.75, Math.max(2, right - left - 1.5), h - 1.5, CORNER);
  ctx.strokeStyle = palette.ivory;
  ctx.lineWidth = 1.5;
  ctx.stroke();
  if (!grips) return;
  ctx.fillStyle = palette.ivory;
  // Grips sit on the outline, so that they hide no notes.
  const tall = Math.max(14, Math.min(28, h - 24));
  for (const at of [x - 1.75, x + w - 3.25]) {
    if (at < -10 || at > width + 10) continue;
    ctx.beginPath();
    ctx.roundRect(at, y + (h - tall) / 2, 5, tall, 2.5);
    ctx.fill();
  }
}

/**
 * What is in a region, with its left edge at `x`; only what lies between `from` and `to`. `drums` tells how to draw the
 * notes; null leaves them out.
 */
function paintRegion(
  ctx: CanvasRenderingContext2D,
  region: Region,
  drums: boolean | null,
  zoom: number,
  x: number,
  y: number,
  h: number,
  from: number,
  to: number,
): void {
  const left = Math.max(x, from);
  const right = Math.min(x + Math.max(3, region.len * zoom - 2), to);
  if (right <= left) return;
  const once = region.contentLen * zoom;
  if (drums !== null) drawNotes(ctx, region, staffOf(region, drums, y, h), zoom, x, left, right);
  if (region.len > region.contentLen && once > 7) drawSeams(ctx, x, y, h, once, left, right);
}

/** Where a dragged region comes from. */
function drawSlot(ctx: CanvasRenderingContext2D, scene: Scene, region: Region, laneY: number): void {
  placeIn(ctx, scene, region, laneY, 0.5);
  ctx.strokeStyle = palette.hair;
  ctx.lineWidth = 1;
  ctx.stroke();
}

/** Where it will land. What lies there now fades, as it will be gone then. */
function drawLanding(ctx: CanvasRenderingContext2D, scene: Scene, lands: Landing, laneY: number): void {
  placeIn(ctx, scene, lands, laneY, 0.75);
  ctx.globalAlpha = 0.6;
  ctx.fillStyle = palette.ground;
  ctx.fill();
  ctx.globalAlpha = 1;
  ctx.strokeStyle = palette.quiet;
  ctx.lineWidth = 1.5;
  ctx.stroke();
}

/** The outline of a place on a lane, `inset` by half of the line that goes along it. */
function placeIn(ctx: CanvasRenderingContext2D, { axis, width, rowH }: Scene, at: { start: number; len: number }, laneY: number, inset: number): void {
  const left = Math.max(-20, xOf(axis, at.start)) + 1 + inset;
  const right = Math.min(width + 20, xOf(axis, at.start + at.len)) - 1 - inset;
  ctx.beginPath();
  ctx.roundRect(left, laneY + padOf(rowH) + inset, Math.max(3, right - left), regionHeight(rowH) - 2 * inset, CORNER);
}

/** Where a loop starts over: a cut through the region with a notch at both ends, like a paper strip. */
function drawSeams(ctx: CanvasRenderingContext2D, x: number, y: number, h: number, step: number, left: number, right: number) {
  const first = Math.max(1, Math.ceil((left - x) / step));
  ctx.fillStyle = palette.ground;
  for (let i = first; x + i * step < right - 2; i++) {
    const at = crisp(x + i * step);
    ctx.fillRect(at - 0.75, y, 1.5, h);
    ctx.beginPath();
    ctx.moveTo(at - 6, y);
    ctx.lineTo(at + 6, y);
    ctx.lineTo(at, y + 7);
    ctx.moveTo(at - 6, y + h);
    ctx.lineTo(at + 6, y + h);
    ctx.lineTo(at, y + h - 7);
    ctx.fill();
  }
}

/** The heights at which the notes of a region stand: a melody by its keys, drums on one line each. */
interface Staff {
  drums: boolean;
  /** The middle of a note, by its key. */
  y(key: number): number;
  /** How high a note is drawn. */
  tall: number;
}

/** Fewer keys than these are never shown, so that small steps do not look like large leaps. */
const LEAST_KEYS = 12;

function staffOf(region: Region, drums: boolean, y: number, h: number): Staff | null {
  const above = h < NAMED_H ? 5 : NAME_H + 3;
  const top = y + above;
  const room = h - above - 5 - h * 0.03;
  if (drums) {
    const ranks = keyRanks(region.notes);
    // Two drums need not stand at the ends of the region.
    const lines = Math.max(3, ranks.size);
    const step = room / lines;
    const first = (lines - ranks.size) / 2;
    return { drums, tall: Math.max(3, Math.min(8, step * 0.6)), y: (key) => top + room - (first + (ranks.get(key) ?? 0) + 0.5) * step };
  }
  const range = keyRange(region.notes);
  return range && melodyStaff(range, top, room);
}

function melodyStaff({ low, high }: { low: number; high: number }, top: number, room: number): Staff {
  const missing = Math.max(0, LEAST_KEYS - 1 - (high - low));
  const from = low - Math.floor(missing / 2);
  const step = room / (high - low + 1 + missing);
  // Neighbouring keys stay apart.
  return { drums: false, tall: Math.max(2.5, Math.min(5, step - 1)), y: (key) => top + room - (key - from + 0.5) * step };
}

/** Loudness is brightness, in this many steps. */
const STEPS = 4;
const brightness = (step: number): number => 0.62 + (0.38 * step) / (STEPS - 1);
/** Shapes by colour and brightness, so that these are set a few times and not once per note. */
const batches: number[][] = RECORDED.flatMap(() => Array.from({ length: STEPS + 1 }, () => []));
const batchOf = (string: number, step: number): number[] => batches[(RECORDED[string] ? string : 0) * (STEPS + 1) + step]!;
/** What a loop repeats, however loud. */
const REPEAT = STEPS;

/** A note with round ends, as far as one can see at this size. */
function pill(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number): void {
  ctx.roundRect(x, y, w, h, Math.min(2, h / 2, w / 2));
}

function flush(ctx: CanvasRenderingContext2D): void {
  const alpha = ctx.globalAlpha;
  batches.forEach((list, i) => {
    if (list.length === 0) return;
    const step = i % (STEPS + 1);
    ctx.globalAlpha = alpha * (step === REPEAT ? 0.45 : brightness(step));
    ctx.fillStyle = RECORDED[Math.floor(i / (STEPS + 1))]!;
    ctx.beginPath();
    for (let at = 0; at < list.length; at += 4) pill(ctx, list[at]!, list[at + 1]!, list[at + 2]!, list[at + 3]!);
    ctx.fill();
    list.length = 0;
  });
  ctx.globalAlpha = alpha;
}

/** Between the frame of a region and what is in it. */
const INSIDE = 2;
const TICK_W = 2.5;
/** A gap before the next note, so that repeated notes stay apart. */
const widthOf = (staff: Staff, px: number, room: number): number => (staff.drums ? TICK_W : Math.min(Math.max(2, px - 1.5), room));

function drawNotes(ctx: CanvasRenderingContext2D, region: Region, staff: Staff | null, zoom: number, x: number, left: number, right: number): void {
  if (!staff) return;
  const { tall } = staff;
  const end = right - INSIDE;
  const tickOf = (px: number) => region.start + (px - x) / zoom;
  eachHeard(region, tickOf(left), tickOf(right), ({ note, repeat, start, end: until }) => {
    const at = Math.min(end - TICK_W, Math.max(x + INSIDE, x + (start - region.start) * zoom));
    const w = widthOf(staff, x + (until - region.start) * zoom - at, end - at);
    const step = repeat ? REPEAT : Math.min(STEPS - 1, Math.floor((note.vel / 128) * STEPS));
    batchOf(note.string, step).push(at, staff.y(note.key) - tall / 2, w, tall);
  });
  flush(ctx);
}

/**
 * What sounds at this moment, in its pure colour, on a sheet of glass over the timeline. Returns a sign of what it
 * showed, so that the same is not drawn again.
 */
export function drawSounding(ctx: CanvasRenderingContext2D | null, scene: Pick<Scene, 'axis' | 'scrollY' | 'rowH' | 'tracks' | 'width' | 'height' | 'playhead'>): string {
  const { axis, scrollY, rowH, tracks, width, height, playhead } = scene;
  let sign = '';
  const anySolo = tracks.some((track) => track.mix.solo);
  if (ctx) {
    ctx.clearRect(0, 0, width, height);
    ctx.save();
    ctx.beginPath();
    ctx.rect(0, TOP_H, width, height - TOP_H);
    ctx.clip();
  }
  tracks.forEach((track, index) => {
    const lane = laneTop(index, scrollY, rowH);
    if (track.mix.mute || (anySolo && !track.mix.solo) || lane > height || lane + rowH < TOP_H) return;
    const region = track.regions.find((one) => !one.muted && playhead >= one.start && playhead < one.start + one.len);
    if (!region) return;
    const x = crisp(xOf(axis, region.start) + 1);
    const right = x + region.len * axis.zoom - 2 - INSIDE;
    const staff = staffOf(region, track.patch.category === 'drums', crisp(lane + padOf(rowH)), regionHeight(rowH));
    if (!staff) return;
    // A drum is over at once; its tick stays lit for as long as one can see.
    const past = staff.drums ? DRUM_GLOW : 0;
    eachHeard(region, playhead - past, playhead + 1, ({ note, start, end }) => {
      if (start > playhead || (!staff.drums && end <= playhead)) return;
      sign += `${note.id}:${start} `;
      if (!ctx) return;
      const at = Math.min(right - TICK_W, Math.max(x + INSIDE, x + (start - region.start) * axis.zoom));
      ctx.fillStyle = note.string ? STRING_COLORS[note.string]! : palette.ivory;
      ctx.beginPath();
      pill(ctx, at, staff.y(note.key) - staff.tall / 2, widthOf(staff, x + (end - region.start) * axis.zoom - at, right - at), staff.tall);
      ctx.fill();
    });
  });
  ctx?.restore();
  return sign;
}
/** Ticks. A sixteenth at any tempo. */
const DRUM_GLOW = 200;

/** The take in progress grows with the playhead. Only its outline is red, so that what is played keeps its colours. */
function drawTake(ctx: CanvasRenderingContext2D, { axis, playhead, width, rowH }: Scene, take: RecordingPreview, laneY: number): void {
  const y = crisp(laneY + padOf(rowH));
  const h = regionHeight(rowH);
  const start = crisp(xOf(axis, take.start) + 1);
  const left = Math.max(-20, start);
  const right = Math.min(width + 20, Math.max(start + 3, xOf(axis, playhead)));
  if (right <= left) return;
  ctx.save();
  ctx.beginPath();
  ctx.roundRect(left + 0.75, y + 0.75, Math.max(1, right - left - 1.5), h - 1.5, Math.min(CORNER, (right - left) / 2));
  ctx.fillStyle = palette.body;
  ctx.fill();
  ctx.strokeStyle = palette.record;
  ctx.lineWidth = 1.5;
  ctx.stroke();
  ctx.clip();
  const named = h >= NAMED_H;
  if (named && right - left > 90) drawLabel(ctx, 'Recording', NAME_FONT, palette.ivory, Math.max(start, 0) + 9, y + NAME_H / 2 + 1);
  const range = keyRange([...take.notes]);
  if (range) {
    const above = named ? NAME_H + 3 : 5;
    const staff = melodyStaff(range, y + above, h - above - 5 - h * 0.03);
    for (const note of take.notes) {
      ctx.fillStyle = RECORDED[note.string] ?? RECORDED[0]!;
      ctx.beginPath();
      pill(ctx, Math.max(xOf(axis, note.start), start + INSIDE), staff.y(note.key) - staff.tall / 2, Math.max(2, note.len * axis.zoom - 1.5), staff.tall);
      ctx.fill();
    }
  }
  ctx.restore();
}

function drawOffer(ctx: CanvasRenderingContext2D, { axis, rowH }: Scene, offer: { start: number; len: number }, laneY: number): void {
  const x = xOf(axis, offer.start);
  const w = Math.max(48, offer.len * axis.zoom - 1);
  const y = laneY + padOf(rowH);
  const h = regionHeight(rowH);
  ctx.beginPath();
  ctx.roundRect(x + 1, y + 1, w - 2, h - 2, CORNER);
  ctx.setLineDash([2, 5]);
  ctx.strokeStyle = palette.quiet;
  ctx.lineWidth = 1.5;
  ctx.stroke();
  ctx.setLineDash([]);
  const text = 'Add an empty block';
  ctx.font = labelFont(17, 500);
  const wide = w > ctx.measureText(text).width + 56;
  const cx = wide ? x + 28 : x + w / 2;
  const cy = y + h / 2;
  ctx.strokeStyle = palette.ivory;
  ctx.lineWidth = 1.5;
  ctx.lineCap = 'round';
  ctx.beginPath();
  ctx.moveTo(cx - 8, cy);
  ctx.lineTo(cx + 8, cy);
  ctx.moveTo(cx, cy - 8);
  ctx.lineTo(cx, cy + 8);
  ctx.stroke();
  ctx.lineCap = 'butt';
  if (wide) {
    ctx.fillStyle = palette.ivory;
    ctx.textBaseline = 'middle';
    ctx.textAlign = 'left';
    ctx.fillText(text, cx + 20, cy + 1);
  }
}

const BAR_FONT = labelFont(16, 500);
const BEAT_FONT = labelFont(15, 500);

function drawTop(ctx: CanvasRenderingContext2D, { axis, width, sig, cycle, cycleHasEnds }: Scene): void {
  // Cycle is a line between two repeat signs, as in sheet music.
  const left = crisp(xOf(axis, cycle.start));
  const right = crisp(xOf(axis, cycle.end));
  if (right > -20 && left < width + 20) {
    ctx.fillStyle = cycle.on ? palette.lamp : palette.engraved;
    ctx.fillRect(Math.max(-20, left + 3), CYCLE_H / 2 - 1, Math.min(width + 20, right - 3) - Math.max(-20, left + 3), cycle.on ? 2 : 1.5);
    if (cycleHasEnds) {
      drawRepeat(ctx, left, 1);
      drawRepeat(ctx, right, -1);
    }
  }

  for (const line of gridLines(axis, width + 40, sig)) {
    const x = crisp(xOf(axis, line.tick));
    const bar = line.kind === 'bar';
    ctx.fillStyle = palette.hair;
    if (bar && line.label !== null) ctx.fillRect(x, CYCLE_H + 4, 1, RULER_H - 4);
    else ctx.fillRect(x, TOP_H - 14, 1, 7);
    if (!line.label) continue;
    const isInside = line.tick >= cycle.start && line.tick < cycle.end;
    drawLabel(ctx, line.label, bar ? BAR_FONT : BEAT_FONT, bar && isInside ? palette.ivory : palette.quiet, x + 7, CYCLE_H + 15);
  }
}

/** A thick bar, a thin one and two dots, open to one side. */
function drawRepeat(ctx: CanvasRenderingContext2D, x: number, open: 1 | -1): void {
  const top = CYCLE_H / 2 - 12;
  ctx.fillRect(open > 0 ? x : x - 3.5, top, 3.5, 24);
  ctx.fillRect(open > 0 ? x + 6 : x - 7.5, top, 1.5, 24);
  for (const y of [top + 8, top + 16]) {
    ctx.beginPath();
    ctx.arc(x + open * 13, y, 2, 0, Math.PI * 2);
    ctx.fill();
  }
}
