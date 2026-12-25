/**
 * Pictures of regions and names, kept on the graphics card. Drawing thousands of notes and dozens of texts
 * anew for every frame of a scroll is too slow on a 4K laptop screen; copying their pictures is not.
 */
import type { Region } from '../../core/model';
import { whenFontsChange } from './canvas';

type Picture = HTMLCanvasElement;

const ratioNow = (): number => window.devicePixelRatio || 1;

function picture(width: number, height: number, draw: (ctx: CanvasRenderingContext2D) => void): Picture {
  const ratio = ratioNow();
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.ceil(width * ratio));
  canvas.height = Math.max(1, Math.ceil(height * ratio));
  const ctx = canvas.getContext('2d')!;
  ctx.scale(ratio, ratio);
  draw(ctx);
  return canvas;
}

interface Card {
  image: Picture;
  region: Region;
  drums: boolean;
  zoom: number;
  height: number;
  ratio: number;
  /** Frame in which it was last needed. */
  used: number;
}

/** Wider regions are drawn directly; so few of them fit on the screen that this is fast. */
export const MAX_CARD_PX = 1800;
/** About 80 MB of pictures. */
const MAX_PIXELS = 20e6;
const BUDGET_MS = 6;

export class RegionCards {
  #cards = new Map<number, Card>();
  #pixels = 0;
  #frame = 0;
  #deadline = 0;
  /** Some pictures are stretched and should be drawn again in the next frame. */
  unfinished = false;

  begin(): void {
    this.#frame++;
    this.#deadline = performance.now() + BUDGET_MS;
    this.unfinished = false;
  }

  /**
   * The picture of a region at this zoom. When time is short it is one made for another zoom, to be
   * stretched to size, or null when there is none yet; `unfinished` then asks for another frame.
   */
  get(region: Region, drums: boolean, zoom: number, height: number, paint: (ctx: CanvasRenderingContext2D) => void): Picture | null {
    const old = this.#cards.get(region.id);
    const fits = old && old.region === region && old.drums === drums && old.height === height && old.ratio === ratioNow();
    if (fits) old.used = this.#frame;
    if (fits && old.zoom === zoom) return old.image;
    if (performance.now() > this.#deadline) {
      this.unfinished = true;
      return fits ? old.image : null;
    }
    const image = picture(region.len * zoom, height, paint);
    if (old) this.#pixels -= old.image.width * old.image.height;
    this.#pixels += image.width * image.height;
    this.#cards.delete(region.id);
    this.#cards.set(region.id, { image, region, drums, zoom, height, ratio: ratioNow(), used: this.#frame });
    return image;
  }

  /** Forget what has not been on the screen for longest. */
  end(): void {
    if (this.#pixels < MAX_PIXELS && this.#cards.size < 600) return;
    const oldest = [...this.#cards].filter(([, card]) => card.used < this.#frame).sort((a, b) => a[1].used - b[1].used);
    for (const [id, card] of oldest) {
      if (this.#pixels < MAX_PIXELS * 0.7 && this.#cards.size < 400) return;
      this.#pixels -= card.image.width * card.image.height;
      this.#cards.delete(id);
    }
  }
}

const MAX_STAMPS = 600;
const stamps = new Map<string, Picture>();
const LABEL_H = 26;
whenFontsChange(() => stamps.clear());

/** Draw something small and often repeated from a picture of it, made the first time it is needed. */
function stamp(
  ctx: CanvasRenderingContext2D,
  key: string,
  x: number,
  y: number,
  size: () => { width: number; height: number },
  draw: (ctx: CanvasRenderingContext2D) => void,
): void {
  const ratio = ratioNow();
  const full = `${ratio}|${key}`;
  let image = stamps.get(full);
  if (!image) {
    const { width, height } = size();
    image = picture(width, height, draw);
    if (stamps.size > MAX_STAMPS) stamps.clear();
    stamps.set(full, image);
  }
  // On whole pixels, or it would be blurred.
  ctx.drawImage(image, Math.round(x * ratio) / ratio, Math.round(y * ratio) / ratio, image.width / ratio, image.height / ratio);
}

/** Text with its middle at `y`, as `fillText` would draw it. */
export function drawLabel(ctx: CanvasRenderingContext2D, text: string, font: string, color: string, x: number, y: number): void {
  const size = () => {
    ctx.font = font;
    return { width: Math.ceil(ctx.measureText(text).width) + 2, height: LABEL_H };
  };
  stamp(ctx, `${font}|${color}|${text}`, x, y - LABEL_H / 2, size, (inner) => {
    inner.font = font;
    inner.fillStyle = color;
    inner.textBaseline = 'middle';
    inner.fillText(text, 0, LABEL_H / 2);
  });
}
