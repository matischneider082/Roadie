import { useEffect, useMemo } from 'react';
import { keyName } from '../../core/music';
import { useStudio, useView } from '../../core/react';
import type { PracticeChart, SongPractice } from '../../core/songPractice';
import { useCanvas, useReducedMotion } from '../controls';
import { HAND, palette, stringColor } from '../controls/palette';
import { surface } from '../frame/state';

interface Mark {
  time: number;
  key: number | undefined;
}

export function SongHighway({ chart, practice, beats, rhythm }: {
  chart: PracticeChart;
  practice: SongPractice;
  beats: number;
  rhythm: boolean;
}) {
  const studio = useStudio();
  const input = useView((view) => view.input);
  const useKeys = surface.use() === 'keys';
  const calm = useReducedMotion();
  const marks = useMemo(() => chart.cues.flatMap<Mark>(({ time, keys }) => rhythm || !keys.length
    ? [{ time, key: undefined }]
    : keys.map((key) => ({ time, key }))), [chart, rhythm]);
  const placement = useMemo(() => {
    const result = new Map<number, ReturnType<typeof studio.placeOnNeck>>();
    for (const mark of marks) {
      if (mark.key !== undefined && !result.has(mark.key)) result.set(mark.key, studio.placeOnNeck(mark.key));
    }
    return result;
  }, [marks, studio, input]);
  const range = useMemo(() => {
    const keys = [...placement.keys()];
    return { bottom: Math.min(...keys, 127), top: Math.max(...keys, 0) };
  }, [placement]);
  const { ref, size } = useCanvas();

  useEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext('2d');
    if (!ctx) return;
    let frame = 0;
    const beat = chart.bar / Math.max(1, beats);
    const draw = () => {
      frame = requestAnimationFrame(draw);
      const { width, height } = size.current;
      if (width <= 0 || height <= 0) return;
      const left = width < 500 ? 29 : 50;
      const right = width - 1;
      const top = 22;
      const bottom = height - 9;
      const playhead = left + (right - left) * (width < 500 ? 0.31 : 0.21);
      const pxPerBeat = (right - left) / (width < 500 ? 6.4 : 16);
      const scale = pxPerBeat / Math.max(0.08, beat);
      const elapsed = practice.time();
      const time = calm ? Math.floor(elapsed / beat) * beat : elapsed;
      const xAt = (t: number) => playhead + (t - time) * scale;
      const from = time + (left - playhead) / scale;
      const to = time + (right - playhead) / scale;
      const firstBeat = Math.floor((from - chart.countIn) / beat);
      const lastBeat = Math.ceil((to - chart.countIn) / beat);
      const laneHeight = Math.max(1, bottom - top) / 6;
      const stringY = (string: number) => top + laneHeight * (string - 0.5);
      ctx.clearRect(0, 0, width, height);
      ctx.lineWidth = 1;
      for (let i = firstBeat; i <= lastBeat; i++) {
        const x = Math.round(xAt(chart.countIn + i * beat)) + 0.5;
        if (x < left || x > right) continue;
        ctx.strokeStyle = i % beats === 0 ? palette.engraved : palette.hair;
        ctx.beginPath();
        ctx.moveTo(x, top);
        ctx.lineTo(x, bottom);
        ctx.stroke();
      }
      ctx.font = `600 ${width < 500 ? 16 : 21}px ${HAND}`;
      ctx.textAlign = 'left';
      ctx.textBaseline = 'middle';
      for (let string = 1; string <= 6; string++) {
        if (rhythm && string !== 3) continue;
        const y = stringY(string);
        const colour = useKeys || rhythm ? palette.engraved : stringColor(string);
        ctx.strokeStyle = colour;
        ctx.fillStyle = colour;
        ctx.beginPath();
        ctx.moveTo(left, y);
        ctx.lineTo(right, y);
        ctx.stroke();
        if (!rhythm && !useKeys) {
          ctx.fillText(keyName(input.tuning[string - 1]! + input.transpose).replace(/-?\d+$/, ''), 6, y);
        }
      }
      ctx.strokeStyle = palette.ivory;
      ctx.fillStyle = palette.ivory;
      ctx.lineWidth = 2.5;
      ctx.beginPath();
      ctx.moveTo(playhead, top - 3);
      ctx.lineTo(playhead, bottom + 4);
      ctx.stroke();
      ctx.beginPath();
      ctx.moveTo(playhead - 8, 5);
      ctx.lineTo(playhead + 8, 5);
      ctx.lineTo(playhead, 15);
      ctx.closePath();
      ctx.fill();

      const first = firstAt(marks, from);
      for (let index = first; index < marks.length; index++) {
        const mark = marks[index]!;
        if (mark.time > to) break;
        const note = mark.key === undefined ? null : placement.get(mark.key);
        const pitchY = range.top > range.bottom && mark.key !== undefined
          ? top + laneHeight / 2 + (range.top - mark.key) / (range.top - range.bottom) * laneHeight * 5
          : stringY(3);
        const y = useKeys ? pitchY : stringY(note?.string ?? 3);
        const x = xAt(mark.time);
        const active = Math.abs(mark.time - elapsed) <= Math.min(0.14, beat * 0.45);
        const colour = rhythm ? palette.ivory : useKeys || !note ? palette.choice : stringColor(note.string);
        const label = mark.key === undefined ? '•' : useKeys || !note ? keyName(mark.key) : String(note.fret);
        const markWidth = Math.min(width < 500 ? 42 : 59, pxPerBeat * 0.9);
        const markHeight = Math.max(12, Math.min(width < 500 ? 23 : 31, laneHeight * 0.75));
        ctx.globalAlpha = mark.time < elapsed && !active ? 0.42 : 1;
        ctx.fillStyle = colour;
        ctx.beginPath();
        ctx.roundRect(x - markWidth / 2, y - markHeight / 2, markWidth, markHeight, markHeight / 2);
        ctx.fill();
        if (active) {
          ctx.strokeStyle = palette.ivory;
          ctx.lineWidth = 2;
          ctx.beginPath();
          ctx.roundRect(x - markWidth / 2 - 3, y - markHeight / 2 - 3, markWidth + 6, markHeight + 6, markHeight);
          ctx.stroke();
        }
        ctx.textAlign = 'center';
        ctx.fillStyle = palette.low;
        ctx.font = `600 ${Math.min(24, markHeight * 0.83)}px ${HAND}`;
        ctx.fillText(label, x, y, markWidth - 3);
        ctx.globalAlpha = 1;
      }
    };
    draw();
    return () => cancelAnimationFrame(frame);
  }, [beats, calm, chart, input, marks, placement, practice, range, ref, rhythm, size, useKeys]);

  return <canvas ref={ref} role="img" aria-label="Upcoming notes moving towards the play line" />;
}

function firstAt(marks: Mark[], time: number): number {
  let low = 0;
  let high = marks.length;
  while (low < high) {
    const mid = (low + high) >>> 1;
    if (marks[mid]!.time < time) low = mid + 1;
    else high = mid;
  }
  return low;
}
