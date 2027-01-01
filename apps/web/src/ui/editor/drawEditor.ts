/** Draws the note editor: keys, notes, bends and loudness. Reads a scene, changes nothing. */
import type { Region, TimeSig } from '../../core/model';
import { gridLines, tickAt, xOf, type TimeAxis } from '../arrange/axis';
import { crisp, drawBubble, drawMarquee, fitText, labelFont, type Marquee } from '../arrange/canvas';
import { eachHeard, type HeardNote } from '../arrange/heard';
import { fromPalette, mix, palette, RECORDED, STRING_COLORS } from '../controls/palette';
import { drawLabel } from '../arrange/sprites';
import { bendLine } from './noteEdits';
import type { Rows } from './rows';

export const RULER_H = 34;
export const LOUDNESS_H = 80;
export const PIANO_W = 60;
export const DRUM_W = 104;

const shade = fromPalette(() => ({
  /** Lines between rows, and in time: the finer the fainter. */
  octave: palette.engraved,
  rowLine: palette.hair,
  bar: palette.hair,
  beat: mix(palette.hair, palette.ground, 0.45),
  step: mix(palette.hair, palette.ground, 0.76),
  /** Beyond the region. */
  outside: 'rgb(12 15 15 / 0.55)',
  black: mix(palette.hair, palette.ground, 0.15),
}));

export interface EditorScene {
  axis: TimeAxis;
  scrollY: number;
  rowH: number;
  width: number;
  height: number;
  /** 0 while the loudness lane is hidden. */
  loudnessH: number;
  gutter: number;
  region: Region;
  rows: Rows;
  sig: TimeSig;
  grid: number;
  selected: ReadonlySet<number>;
  /** Keys that sound right now. */
  sounding: ReadonlySet<number>;
  /** Rows whose name somebody needs to read: of what is chosen, and where the mouse is. */
  named: ReadonlySet<number>;
  marquee: Marquee | null;
  bubble: { text: string; x: number; y: number } | null;
}

export const noteX = (scene: { axis: TimeAxis; gutter: number }, tick: number): number => xOf(scene.axis, tick) + scene.gutter;

export function drawEditor(ctx: CanvasRenderingContext2D, scene: EditorScene): void {
  const { width, height, loudnessH, gutter } = scene;
  const bottom = height - loudnessH;
  // The enamel of the window shows through.
  ctx.clearRect(0, 0, width, height);

  clipped(ctx, gutter, RULER_H, width - gutter, bottom - RULER_H, () => {
    drawRows(ctx, scene, bottom);
    drawGrid(ctx, scene, RULER_H, bottom);
    drawNotes(ctx, scene, bottom);
    drawOutside(ctx, scene, RULER_H, bottom);
    if (scene.marquee) drawMarquee(ctx, scene.marquee);
  });
  if (loudnessH > 0) {
    clipped(ctx, gutter, bottom, width - gutter, loudnessH, () => {
      drawGrid(ctx, scene, bottom, height);
      drawLoudness(ctx, scene, bottom, height);
      drawOutside(ctx, scene, bottom, height);
    });
  }
  clipped(ctx, 0, RULER_H, gutter, bottom - RULER_H, () => drawKeys(ctx, scene, bottom));
  drawFrame(ctx, scene);
  if (scene.bubble) drawBubble(ctx, scene.bubble.text, scene.bubble.x, scene.bubble.y, width);
}

function clipped(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, draw: () => void): void {
  if (w <= 0 || h <= 0) return;
  ctx.save();
  ctx.beginPath();
  ctx.rect(x, y, w, h);
  ctx.clip();
  draw();
  ctx.restore();
}

function eachRow({ rows, rowH, scrollY }: EditorScene, bottom: number, draw: (row: number, y: number) => void): void {
  const first = Math.max(0, Math.floor(scrollY / rowH));
  for (let row = first; row < rows.count; row++) {
    const y = RULER_H + row * rowH - scrollY;
    if (y > bottom) return;
    draw(row, y);
  }
}

function drawRows(ctx: CanvasRenderingContext2D, scene: EditorScene, bottom: number): void {
  const { rows, rowH, gutter, width } = scene;
  eachRow(scene, bottom, (row, y) => {
    // Between B and C, and between E and F, no black key separates the white ones.
    const key = rows.keyAt(row) % 12;
    if (rows.drums || key === 0 || key === 5) {
      ctx.fillStyle = key === 0 && !rows.drums ? shade.octave : shade.rowLine;
      ctx.globalAlpha = key === 0 && !rows.drums ? 0.6 : 0.5;
      ctx.fillRect(gutter, crisp(y + rowH) - 1, width, 1);
      ctx.globalAlpha = 1;
    }
  });
}

function drawGrid(ctx: CanvasRenderingContext2D, { axis, gutter, width, sig, grid }: EditorScene, top: number, bottom: number): void {
  // Lines closer than this are a grey haze and help nobody to aim.
  const fine = grid * axis.zoom >= 13 ? grid : 0;
  for (const line of gridLines(axis, width - gutter, sig, fine)) {
    ctx.fillStyle = shade[line.kind];
    ctx.fillRect(crisp(xOf(axis, line.tick) + gutter), top, 1, bottom - top);
  }
}

/** Beyond the region, and where a loop starts over. */
function drawOutside(ctx: CanvasRenderingContext2D, scene: EditorScene, top: number, bottom: number): void {
  const { region, gutter, width } = scene;
  const left = noteX(scene, region.start);
  const right = noteX(scene, region.start + region.len);
  ctx.fillStyle = shade.outside;
  if (left > gutter) ctx.fillRect(gutter, top, left - gutter, bottom - top);
  if (right < width) ctx.fillRect(Math.max(gutter, right), top, width, bottom - top);
  ctx.fillStyle = palette.quiet;
  for (const at of [left, right]) if (at >= gutter && at <= width) ctx.fillRect(crisp(at) - 0.75, top, 1.5, bottom - top);
  const step = region.contentLen * scene.axis.zoom;
  if (region.len <= region.contentLen || step < 6) return;
  ctx.setLineDash([5, 5]);
  ctx.strokeStyle = palette.quiet;
  ctx.lineWidth = 1.5;
  ctx.beginPath();
  for (let x = left + step; x < Math.min(right - 2, width); x += step) {
    if (x < gutter) continue;
    ctx.moveTo(crisp(x), top);
    ctx.lineTo(crisp(x), bottom);
  }
  ctx.stroke();
  ctx.setLineDash([]);
}

const DRUM_TICK_W = 6;

function drawNotes(ctx: CanvasRenderingContext2D, scene: EditorScene, bottom: number): void {
  const { axis, region, rows, rowH, scrollY, gutter, width, selected } = scene;
  // Where rows are lower than a line of light can be, notes reach a little into the next.
  const h = Math.max(8, rowH - 2);
  const radius = Math.min(3, h / 3);
  const chosen: HeardNote[] = [];
  const bent: HeardNote[] = [];
  const font = labelFont(15, 500);
  ctx.font = font;

  const draw = (heard: HeardNote, isChosen: boolean) => {
    const { note, start, end, key, repeat } = heard;
    const row = rows.rowOf(key);
    const y = RULER_H + (row + 0.5) * rowH - scrollY - h / 2;
    if (y > bottom || y + h < RULER_H - rowH * 3) return;
    const x = xOf(axis, start) + gutter;
    // Drums are strokes, upright, as they are struck.
    const w = rows.drums ? DRUM_TICK_W : Math.max(4, (end - start) * axis.zoom - 1);
    // While something is chosen the rest steps back a little.
    const stepsBack = selected.size > 0 && !isChosen ? 0.88 : 1;
    ctx.globalAlpha = repeat > 0 ? 0.3 : isChosen ? 1 : (0.62 + (note.vel / 127) * 0.38) * stepsBack;
    const colors = isChosen ? STRING_COLORS : RECORDED;
    ctx.fillStyle = colors[note.string] ?? colors[0]!;
    ctx.beginPath();
    ctx.roundRect(x, y, w, h, Math.min(radius, w / 2));
    ctx.fill();
    ctx.globalAlpha = 1;
    if (isChosen) {
      // Around the note rather than on it, so that a thin one keeps its colour.
      ctx.beginPath();
      ctx.roundRect(x - 3, y - 3, w + 6, h + 6, 5);
      ctx.strokeStyle = palette.ivory;
      ctx.lineWidth = 1.5;
      ctx.stroke();
    }
    if (repeat === 0 && !rows.drums && rowH >= 18 && note.bends.length === 0 && w > 30) {
      const name = rows.name(row);
      if (fitText(ctx, name, w - 10) === name) drawLabel(ctx, name, font, palette.low, Math.max(x, gutter) + 6, y + h / 2 + 1);
    }
  };
  eachHeard(region, tickAt(axis, 0), tickAt(axis, width - gutter), (heard) => {
    const isChosen = heard.repeat === 0 && selected.has(heard.note.id);
    if (isChosen) chosen.push({ ...heard });
    else draw(heard, false);
    if (heard.note.bends.length > 0) bent.push({ ...heard });
  });
  // Selected notes and bends lie on top.
  for (const heard of chosen) draw(heard, true);
  for (const heard of bent) drawBend(ctx, scene, heard);
}

/** The pitch of the note over time: up a row is up a semitone. */
function drawBend(ctx: CanvasRenderingContext2D, scene: EditorScene, heard: HeardNote): void {
  const { rows, rowH, scrollY, axis } = scene;
  const x = noteX(scene, heard.start);
  const middle = RULER_H + (rows.rowOf(heard.key) + 0.5) * rowH - scrollY;
  ctx.beginPath();
  bendLine(heard.note.bends, heard.end - heard.start).forEach(({ at, value }, i) => {
    const point = [x + at * axis.zoom, middle - value * rowH] as const;
    if (i === 0) ctx.moveTo(...point);
    else ctx.lineTo(...point);
  });
  ctx.lineJoin = 'round';
  ctx.lineCap = 'round';
  ctx.globalAlpha = heard.repeat > 0 ? 0.35 : 1;
  // On the note a dark line, beyond it one in the colour of the string.
  ctx.strokeStyle = palette.low;
  ctx.lineWidth = 5;
  ctx.stroke();
  ctx.strokeStyle = STRING_COLORS[heard.note.string] ?? palette.quiet;
  ctx.lineWidth = 2;
  ctx.stroke();
  ctx.lineCap = 'butt';
  ctx.globalAlpha = 1;
}

/** Space above the tallest bar and below the shortest. */
export const loudnessY = (vel: number, top: number, bottom: number): number => bottom - 6 - (vel / 127) * (bottom - top - 20);

/** Between the bars of notes that were struck together. */
const BAR_STEP = 5;
/** But no bar stands further than this from its note. */
const MOST_SHIFT = 26;

/**
 * Every bar for loudness from `left` to `right` with its x, once and not for repeats. The notes of a chord stand beside
 * each other, or only the last of them could be seen and touched.
 */
export function eachLoudness(
  scene: { axis: TimeAxis; gutter: number; region: Region },
  left: number,
  right: number,
  emit: (heard: HeardNote, x: number) => void,
): void {
  const { axis, gutter, region } = scene;
  let last = -Infinity;
  // Begins earlier, so that a chord does not close up as it leaves.
  eachHeard(region, tickAt(axis, left - gutter - 80), tickAt(axis, right - gutter + 4), (heard) => {
    if (heard.repeat > 0) return;
    const at = noteX(scene, heard.start) + 3;
    const x = Math.min(at + MOST_SHIFT, Math.max(at, last + BAR_STEP));
    last = x;
    if (x >= left && x <= right) emit(heard, x);
  });
}

function drawLoudness(ctx: CanvasRenderingContext2D, scene: EditorScene, top: number, bottom: number): void {
  const { width, gutter, selected } = scene;
  eachLoudness(scene, gutter - 8, width + 8, (heard, x) => {
    const isChosen = selected.has(heard.note.id);
    const y = loudnessY(heard.note.vel, top, bottom);
    const colors = isChosen ? STRING_COLORS : RECORDED;
    ctx.globalAlpha = isChosen || selected.size === 0 ? 1 : 0.6;
    ctx.fillStyle = colors[heard.note.string] ?? colors[0]!;
    ctx.beginPath();
    ctx.roundRect(x - 1.5, y, 3, bottom - y, [1.5, 1.5, 0, 0]);
    ctx.fill();
    ctx.globalAlpha = 1;
    if (!isChosen) return;
    // What a finger takes hold of.
    ctx.fillStyle = palette.ivory;
    ctx.beginPath();
    ctx.roundRect(x - 5, y - 2, 10, 4, 2);
    ctx.fill();
  });
}

/** A name needs this much height for itself. */
const NAME_PX = 16;
/** Without room for all white keys these three are named, which are never closer than that. */
const LANDMARKS = [0, 4, 9];

/** The names that stand beside the rows from `first` to `last`. Two never touch, and those in `named` go first. */
export function namesBeside({ rows, rowH, named }: Pick<EditorScene, 'rows' | 'rowH' | 'named'>, first: number, last: number): Set<number> {
  const shown = new Set<number>();
  const reach = Math.ceil(NAME_PX / rowH) - 1;
  const add = (row: number) => {
    for (let near = row - reach; near <= row + reach; near++) if (shown.has(near)) return;
    shown.add(row);
  };
  for (const row of [...named].sort((a, b) => a - b)) if (row >= first && row <= last) add(row);
  for (let row = first; row <= last; row++) {
    if (rowH < 20 ? LANDMARKS.includes(rows.keyAt(row) % 12) : !rows.black(row)) add(row);
  }
  return shown;
}

function drawKeys(ctx: CanvasRenderingContext2D, scene: EditorScene, bottom: number): void {
  const { rows, rowH, scrollY, gutter, sounding, named } = scene;
  ctx.textBaseline = 'middle';
  if (rows.drums) {
    ctx.font = labelFont(Math.min(17, Math.max(15, rowH * 0.62)), 500);
    ctx.textAlign = 'right';
    eachRow(scene, bottom, (row, y) => {
      const on = sounding.has(rows.keyAt(row)) || named.has(row);
      ctx.fillStyle = on ? palette.ivory : palette.choice;
      ctx.fillText(fitText(ctx, rows.name(row), gutter - 16), gutter - 10, y + rowH / 2 + 1);
    });
    return;
  }
  // Only the black keys are drawn, and the names of the white ones: what is needed to find a note.
  const [from, to] = [gutter - 26, gutter - 6];
  const names = namesBeside(scene, Math.max(0, Math.floor(scrollY / rowH)), Math.min(rows.count - 1, Math.floor((scrollY + bottom - RULER_H) / rowH)));
  ctx.textAlign = 'right';
  eachRow(scene, bottom, (row, y) => {
    const key = rows.keyAt(row);
    const on = sounding.has(key);
    if (rows.black(row) || on) {
      ctx.fillStyle = on ? palette.ivory : shade.black;
      ctx.beginPath();
      ctx.roundRect(from, y + 1, to - from, Math.max(2, rowH - 2), 1);
      ctx.fill();
    }
    if (!names.has(row)) return;
    ctx.fillStyle = on || named.has(row) ? palette.ivory : palette.quiet;
    ctx.font = labelFont(15, 500);
    ctx.fillText(rows.name(row), from - 7, y + rowH / 2 + 1);
  });
}

const BAR_FONT = labelFont(16, 500);
const BEAT_FONT = labelFont(15, 500);

function drawFrame(ctx: CanvasRenderingContext2D, scene: EditorScene): void {
  const { axis, width, height, gutter, sig, loudnessH } = scene;
  clipped(ctx, gutter, 0, width - gutter, RULER_H, () => {
    for (const line of gridLines(axis, width - gutter + 40, sig)) {
      const x = crisp(xOf(axis, line.tick) + gutter);
      const bar = line.kind === 'bar';
      ctx.fillStyle = palette.hair;
      ctx.fillRect(x, bar ? RULER_H - 10 : RULER_H - 5, 1, 10);
      if (!line.label) continue;
      drawLabel(ctx, line.label, bar ? BAR_FONT : BEAT_FONT, bar ? palette.ivory : palette.quiet, x + 7, 16);
    }
  });
  if (loudnessH === 0) return;
  ctx.fillStyle = palette.hair;
  ctx.fillRect(gutter, crisp(height) - 1, width, 1);
}
