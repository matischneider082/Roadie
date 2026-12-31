/**
 * The names of the sections above the timeline, as one row of words that scrolls sideways when it is too long. They do
 * not stand over their bars: on a phone four bars are not even as wide as a finger.
 */
import { useEffect, useRef, type WheelEvent } from 'react';
import type { SectionSpan } from '../../core/model';
import { useView } from '../../core/react';
import { useSelection } from '../selection';
import { barsFrom } from './ActionBar';
import { namedSections, sameSections } from './commands';

export function SectionRow({ onChoose }: { onChoose: (span: SectionSpan) => void }) {
  const spans = useView(namedSections, sameSections);
  const sig = useView((view) => view.project.timeSig);
  const chosen = useSelection((s) => s.section);
  const row = useRef<HTMLDivElement>(null);
  // What Paste and Duplicate have made may stand beyond the edge.
  useEffect(() => {
    row.current?.querySelector('[aria-pressed=true]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }, [chosen, spans]);
  // A plain wheel turns only up and down.
  const onWheel = (event: WheelEvent) => {
    if (event.deltaX === 0) row.current!.scrollLeft += event.deltaY;
  };
  return (
    <div ref={row} className="section-row chooser" role="group" aria-label="Sections" onWheel={onWheel}>
      {spans.map((span) => (
        <button
          key={span.id}
          type="button"
          aria-label={`${span.name}, ${barsFrom(span.start, span.end, sig).toLowerCase()}`}
          aria-pressed={span.id === chosen}
          // A double click means the same as one.
          onClick={(event) => event.detail > 1 || onChoose(span)}
        >
          <span>{span.name}</span>
        </button>
      ))}
    </div>
  );
}
