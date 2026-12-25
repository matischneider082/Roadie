import { useRef } from 'react';
import { barBeat } from '../../core/music';
import { useFrame, useStudio } from '../../core/react';

/** Bar and beat, to be read from the stool. There is room for 128.4, so that nothing beside it moves. */
export function Position() {
  const studio = useStudio();
  const text = useRef<HTMLSpanElement>(null);
  const shown = useRef('');
  useFrame((_, playhead) => {
    const { bar, beat } = barBeat(playhead, studio.view.project.timeSig);
    const now = `${bar}.${beat}`;
    if (now !== shown.current) text.current!.textContent = shown.current = now;
  });
  return <span ref={text} className="position" role="timer" aria-label="Bar and beat" />;
}
