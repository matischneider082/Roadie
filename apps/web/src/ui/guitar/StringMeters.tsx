import { useRef } from 'react';
import { useFrame, useView } from '../../core/react';
import { keyName } from '../../core/music';
import { AT_REST, GAUGES, stringColor } from '../controls';
import { Needle } from '../frame/meter';

/** On the neck string 1 lies on top. */
const STRINGS = [1, 2, 3, 4, 5, 6];
const HIGH = 24;
/** The drawn outline of a swinging string, held at both ends, for a box of 100 by 2 around its middle. */
const SWING = 'M0 0Q50 -2 100 0Q50 2 0 0Z';

const letterOf = (key: number): string => keyName(key).replace(/-?\d+$/, '');

/** The six strings as on the neck. Each opens as far as it swings, to see that all of them arrive. */
export function StringMeters() {
  const tuning = useView((view) => view.input.tuning);
  const box = useRef<HTMLDivElement>(null);
  const needles = useRef(STRINGS.map(() => new Needle()));
  useFrame((status, _, now) => {
    const rows = box.current!.children;
    status.strings.forEach((live, i) => {
      const row = rows[i] as HTMLElement;
      const position = needles.current[i]!.update(live.on ? (live.vel / 127) * live.level : 0, now);
      const swing = row.querySelector<SVGElement>('.string-swing')!;
      swing.style.scale = `1 ${(position * HIGH * 0.42).toFixed(2)}`;
      row.toggleAttribute('data-sounds', position > 0.01);
      const name = row.lastElementChild!;
      const text = live.on ? keyName(live.key) : '';
      if (name.textContent !== text) name.textContent = text;
    });
  });
  return (
    <div className="string-meters" ref={box} role="img" aria-label="Level of each string">
      {STRINGS.map((string) => (
        <div key={string} style={{ color: stringColor(string) }}>
          <span className="string-letter">{letterOf(tuning[string - 1]!)}</span>
          <svg viewBox={`0 ${-HIGH / 2} 100 ${HIGH}`} height={HIGH} preserveAspectRatio="none" aria-hidden="true">
            <path className="string-swing" d={SWING} />
            <path className="string-line" d="M0 0H100" style={{ strokeWidth: GAUGES[string], stroke: AT_REST[string] }} />
          </svg>
          <span className="string-note" />
        </div>
      ))}
    </div>
  );
}
