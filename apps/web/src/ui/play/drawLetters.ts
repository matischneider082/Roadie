import { HAND, palette } from '../controls';
import type { TypedLetters } from './typedKeys';

/** Over the instrument, at both ends: the two letters that move the others by an octave. */
export function drawOctaveLetters(g: CanvasRenderingContext2D, { down, up }: TypedLetters, left: number, right: number, y: number): void {
  const pair = (letter: string, words: string, x: number, align: 'left' | 'right') => {
    g.textAlign = align;
    g.fillStyle = palette.ivory;
    g.font = `600 15px ${HAND}`;
    const wide = g.measureText(letter).width + 7;
    g.fillText(letter, x, y);
    g.fillStyle = palette.quiet;
    g.font = `500 15px ${HAND}`;
    g.fillText(words, align === 'left' ? x + wide : x - wide, y);
  };
  pair(down, 'an octave down', left, 'left');
  pair(up, 'an octave up', right, 'right');
}

/** There too, in the middle: what else a finger can do. */
export function drawTip(g: CanvasRenderingContext2D, words: string, x: number, y: number): void {
  g.textAlign = 'center';
  g.fillStyle = palette.quiet;
  g.font = `500 15px ${HAND}`;
  g.fillText(words, x, y);
}
