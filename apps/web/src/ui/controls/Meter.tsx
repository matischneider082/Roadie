import { useRef } from 'react';
import type { EngineStatus } from '../../core/model';
import { useFrame } from '../../core/react';
import { useCanvas } from './canvas';
import { dbPosition, FLOOR_DB, MeterLevel } from './level';
import { palette } from './palette';

/** From here on it is loud, and the bar warms up. */
const LOUD_DB = -6;
const BAR = 5;
const GAP = 4;

interface MeterProps {
  channels: 1 | 2;
  /** The linear peaks since the last frame. */
  read: (status: EngineStatus, channel: number) => number;
}

/**
 * How loud it is, quieter than the handle beside it: one bar of 5 px per channel, as high as its parent, on the scale
 * of a `Fader` with the look `level`. See `dbPosition` for lines beside it.
 */
export function Meter({ channels, read }: MeterProps) {
  const levels = useRef(Array.from({ length: channels }, () => new MeterLevel()));
  const last = useRef(0);
  const stale = useRef(true);
  const { ref, size } = useCanvas(() => (stale.current = true));
  useFrame((status, _, now) => {
    const dt = Math.min(0.1, (now - last.current) / 1000);
    last.current = now;
    // Not `some`: every level has to move on.
    const moved = levels.current.map((level, i) => level.update(read(status, i), dt)).includes(true);
    if ((!moved && !stale.current) || !ref.current) return;
    stale.current = false;
    draw(ref.current.getContext('2d')!, size.current.height, levels.current);
  });
  return <canvas ref={ref} className="meter" style={{ width: channels * BAR + (channels - 1) * GAP }} aria-hidden="true" />;
}

function draw(g: CanvasRenderingContext2D, height: number, levels: readonly MeterLevel[]): void {
  g.clearRect(0, 0, levels.length * (BAR + GAP), height);
  const y = (db: number) => (1 - dbPosition(db)) * height;
  levels.forEach((level, i) => {
    const x = i * (BAR + GAP);
    g.fillStyle = palette.body;
    g.fillRect(x, 0, BAR, height);
    const part = (from: number, to: number, color: string) => {
      if (level.db <= from) return;
      g.fillStyle = color;
      const top = y(Math.min(level.db, to));
      g.fillRect(x, top, BAR, (from === FLOOR_DB ? height : y(from)) - top);
    };
    part(FLOOR_DB, LOUD_DB, palette.quiet);
    part(LOUD_DB, 6, palette.lamp);
    if (level.peak <= FLOOR_DB + 1) return;
    g.fillStyle = palette.ivory;
    g.fillRect(x, y(level.peak) - 1, BAR, 2);
  });
}
