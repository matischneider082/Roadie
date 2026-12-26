import { keyName } from '../../core/music';
import { fromPalette, HAND, mix, palette } from '../controls';
import type { PianoKey } from './keyShape';

export interface KeysPicture {
  keys: readonly PianoKey[];
  width: number;
  height: number;
  /** Colour of every key that sounds. */
  lit: ReadonlyMap<number, string>;
  /** Keys under a finger; their names go above the keyboard. */
  touched: ReadonlySet<number>;
}

const shade = fromPalette(() => ({ white: mix(palette.ground, palette.ivory, 0.13), black: palette.low }));

/** Cut into the enamel like everything else: the white keys a shade lighter, the black ones a shade darker. */
export function drawKeys(g: CanvasRenderingContext2D, { keys, width, height, lit, touched }: KeysPicture): void {
  g.clearRect(0, 0, width, height);
  g.textAlign = 'center';
  g.textBaseline = 'alphabetic';
  for (const k of keys) {
    const light = lit.get(k.key);
    g.fillStyle = light ?? (k.black ? shade.black : shade.white);
    g.beginPath();
    g.roundRect(k.x + (k.black ? 0 : 1), k.y, k.width - (k.black ? 0 : 2), k.height, [0, 0, 3, 3]);
    g.fill();
    if (k.black && !light) {
      g.strokeStyle = palette.hair;
      g.lineWidth = 1;
      g.stroke();
    }
    // Every C says where on the keyboard it is, and what sounds says its name, as on the neck.
    const isC = !k.black && k.key % 12 === 0;
    if (!isC && !light) continue;
    g.fillStyle = light ? palette.low : palette.quiet;
    g.font = `${light ? 600 : 500} 17px ${HAND}`;
    g.fillText(isC ? keyName(k.key) : keyName(k.key).replace(/-?\d+$/, ''), k.x + k.width / 2, k.y + k.height - 14);
  }
  g.fillStyle = palette.ivory;
  g.font = `600 22px ${HAND}`;
  let free = 0;
  for (const k of keys.filter((key) => touched.has(key.key)).sort((a, b) => a.x - b.x)) {
    const text = keyName(k.key);
    const half = g.measureText(text).width / 2;
    const x = Math.min(width - half - 4, Math.max(k.x + k.width / 2, free + half));
    g.fillText(text, x, (keys[0]?.y ?? 0) - 7);
    free = x + half + 12;
  }
}
