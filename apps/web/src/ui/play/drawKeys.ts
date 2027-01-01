import { keyName } from '../../core/music';
import { fromPalette, HAND, mix, palette } from '../controls';
import { drawOctaveLetters, drawTip } from './drawLetters';
import type { Due } from './drawNeck';
import type { PianoKey } from './keyShape';
import type { TypedLetters } from './typedKeys';

export interface KeysPicture {
  keys: readonly PianoKey[];
  width: number;
  height: number;
  /** Colour of every key that sounds. */
  lit: ReadonlyMap<number, string>;
  /** Keys under a finger; their names go above the keyboard. */
  touched: ReadonlySet<number>;
  /** Of the computer's keyboard, while they play. */
  letters: TypedLetters | null;
  /** The key that Enter would play. */
  marked: number | null;
  /** Said over the keys while nobody touches them. */
  tip?: string;
  /** What a song asks for next. */
  due?: readonly Due[];
}

const shade = fromPalette(() => ({ white: mix(palette.ground, palette.ivory, 0.13), black: palette.low }));

/** Cut into the enamel like everything else: the white keys a shade lighter, the black ones a shade darker. */
export function drawKeys(g: CanvasRenderingContext2D, { keys, width, height, lit, touched, letters, marked, tip, due }: KeysPicture): void {
  g.clearRect(0, 0, width, height);
  g.textAlign = 'center';
  g.textBaseline = 'alphabetic';
  for (const k of keys) {
    const light = lit.get(k.key);
    const next = light ? undefined : due?.find(({ key }) => key === k.key);
    g.fillStyle = light ?? (k.black ? shade.black : shade.white);
    g.beginPath();
    g.roundRect(k.x + (k.black ? 0 : 1), k.y, k.width - (k.black ? 0 : 2), k.height, [0, 0, 3, 3]);
    g.fill();
    if (k.black && !light) {
      g.strokeStyle = palette.hair;
      g.lineWidth = 1;
      g.stroke();
    }
    if (next) {
      // It fills from the front edge, where a finger comes down.
      const high = (k.height - 4) * next.near;
      g.fillStyle = g.strokeStyle = palette.choice;
      g.fillRect(k.x + 2, k.y + k.height - 2 - high, k.width - 4, high);
      g.lineWidth = 2;
      g.strokeRect(k.x + 2, k.y + 1, k.width - 4, k.height - 3);
    }
    if (k.key === marked) {
      g.strokeStyle = palette.ivory;
      g.lineWidth = 2;
      g.strokeRect(k.x + 3, k.y + 2, k.width - 6, k.height - 5);
    }
    const letter = letters?.byKey.get(k.key);
    if (letter) {
      g.fillStyle = light ? palette.low : palette.ivory;
      g.font = `600 17px ${HAND}`;
      g.fillText(letter, k.x + k.width / 2, k.y + k.height - 38);
    }
    // Every C says where on the keyboard it is, and what sounds says its name, as on the neck.
    const isC = !k.black && k.key % 12 === 0;
    if (!isC && !light && !next) continue;
    g.fillStyle = light || (next && next.near > 0.3) ? palette.low : next ? palette.ivory : palette.quiet;
    g.font = `${light || next ? 600 : 500} 17px ${HAND}`;
    g.fillText(isC ? keyName(k.key) : keyName(k.key).replace(/-?\d+$/, ''), k.x + k.width / 2, k.y + k.height - 14);
  }
  const above = (keys[0]?.y ?? 0) - 7;
  if (letters) drawOctaveLetters(g, letters, 12, width - 12, above);
  if (tip && touched.size === 0) drawTip(g, tip, width / 2, above);
  g.textAlign = 'center';
  g.fillStyle = palette.ivory;
  g.font = `600 22px ${HAND}`;
  let free = 0;
  for (const k of keys.filter((key) => touched.has(key.key)).sort((a, b) => a.x - b.x)) {
    const text = keyName(k.key);
    const half = g.measureText(text).width / 2;
    const x = Math.min(width - half - 4, Math.max(k.x + k.width / 2, free + half));
    g.fillText(text, x, above);
    free = x + half + 12;
  }
}
