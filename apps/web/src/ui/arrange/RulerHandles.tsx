/**
 * The playhead and the two ends of the cycle for whoever has no pointer: sliders, which the Tab key reaches before the
 * blocks. Nothing of them is seen but the ring, around what the timeline draws there.
 */
import { useRef, type KeyboardEvent } from 'react';
import { barTicks, beatTicks } from '../../core/music';
import { useFrame, useJam, useStudio } from '../../core/react';
import { lineBeside, placeName, xOf } from './axis';
import { barAt, songEnd } from './commands';
import { dragCycle } from './regionHit';
import type { Timeline } from './timeline';

const NAMES = { playhead: 'Playhead', left: 'Start of the cycle', right: 'End of the cycle' } as const;

interface Props {
  timeline: Timeline;
  onSeek: (tick: number) => void;
}

export function RulerHandles(props: Props) {
  const jam = useJam();
  return (
    <div className="ruler-handles">
      {(jam?.granted.transport ?? true) && <Handle {...props} which="playhead" />}
      {(jam?.granted.song ?? true) && (
        <>
          <Handle {...props} which="left" />
          <Handle {...props} which="right" />
        </>
      )}
    </div>
  );
}

function Handle({ timeline, onSeek, which }: Props & { which: keyof typeof NAMES }) {
  const studio = useStudio();
  const handle = useRef<HTMLDivElement>(null);
  const said = useRef('');
  const hasMoved = useRef(false);
  const place = () => {
    const { cycle } = studio.view.project;
    return which === 'playhead' ? Math.round(studio.playheadTick()) : which === 'left' ? cycle.start : cycle.end;
  };

  useFrame(({ state }) => {
    const element = handle.current!;
    const { project } = studio.view;
    const tick = place();
    const x = xOf(timeline.axis, tick);
    element.style.translate = `${x}px 0`;
    element.style.opacity = x < 0 || x > timeline.width ? '0' : '';
    // Nobody wants every bar read out while the song plays.
    if (state === 'playing' || state === 'recording') return;
    const words = placeName(tick, project.timeSig);
    if (words === said.current) return;
    said.current = words;
    const bar = barAt(tick, project.timeSig);
    element.setAttribute('aria-valuenow', String(bar));
    element.setAttribute('aria-valuemax', String(Math.max(bar, barAt(songEnd(project), project.timeSig))));
    element.setAttribute('aria-valuetext', words);
  });

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    const { project } = studio.view;
    const bar = barTicks(project.timeSig);
    const beat = beatTicks(project.timeSig);
    const from = place();
    // By bars, and with Shift by the lines that a finger would find.
    const step = !event.shiftKey ? bar : which === 'playhead' ? timeline.grid : Math.max(timeline.grid, beat);
    const [less, more] = [lineBeside(from, step, -1), lineBeside(from, step, 1)];
    const places: Partial<Record<string, number>> = {
      ArrowLeft: less,
      ArrowDown: less,
      ArrowRight: more,
      ArrowUp: more,
      Home: 0,
      End: Math.ceil(songEnd(project) / bar) * bar,
    };
    const to = places[event.key];
    if (to === undefined) return;
    event.preventDefault();
    if (which === 'playhead') onSeek(to);
    else {
      studio.dispatch({ type: 'setCycle', cycle: dragCycle(project.cycle, which, to - from, beat) });
      hasMoved.current = true;
    }
    timeline.revealTick(which === 'playhead' ? to : place());
  };
  // As long as a key is held down it is one step for Undo.
  const end = () => {
    if (hasMoved.current) studio.dispatch({ type: 'endGesture' });
    hasMoved.current = false;
  };
  return (
    <div
      ref={handle}
      className="ruler-handle"
      data-which={which}
      role="slider"
      tabIndex={0}
      aria-label={NAMES[which]}
      aria-valuemin={1}
      onFocus={() => timeline.revealTick(place())}
      onKeyDown={onKeyDown}
      onKeyUp={end}
      onBlur={end}
    />
  );
}
