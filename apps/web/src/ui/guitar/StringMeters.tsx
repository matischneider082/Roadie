import { useRef, type CSSProperties, type ReactNode } from 'react';
import { useFrame, useView } from '../../core/react';
import { keyName } from '../../core/music';
import type { StringLive } from '../../core/model';
import { AT_REST, GAUGES, stringColor } from '../controls';
import { Needle } from '../frame/meter';

/** On the neck string 1 lies on top. */
const STRINGS = [1, 2, 3, 4, 5, 6];
const HIGH = 24;
/** The drawn outline of a swinging string, held at both ends, for a box of 100 by 2 around its middle. */
const SWING = 'M0 0Q50 -2 100 0Q50 2 0 0Z';

const letterOf = (key: number): string => keyName(key).replace(/-?\d+$/, '');
const peakOf = (live: StringLive): number => (live.on ? (live.vel / 127) * live.level : 0);

/** The six strings as on the neck. Each opens as far as it swings, to see that all of them arrive. */
export function StringMeters() {
  const tuning = useView((view) => view.input.tuning);
  const box = useRef<HTMLDivElement>(null);
  const needles = useRef(STRINGS.map(() => new Needle()));
  useFrame((status, _, now) => {
    status.strings.forEach((live, i) => {
      swing(box.current!.children[i] as HTMLElement, needles.current[i]!.update(peakOf(live), now), live.on ? keyName(live.key) : '');
    });
  });
  return (
    <div className="string-meters" ref={box} role="img" aria-label="Level of each string">
      {STRINGS.map((string) => (
        <Line key={string} style={{ color: stringColor(string) }} gauge={GAUGES[string]!} rest={AT_REST[string]!}>
          <span className="string-letter">{letterOf(tuning[string - 1]!)}</span>
        </Line>
      ))}
    </div>
  );
}

/** One line for all that arrives, until it is known what sends it. */
export function PlainMeter() {
  const box = useRef<HTMLDivElement>(null);
  const needle = useRef(new Needle());
  useFrame((status, _, now) => {
    const latest = status.strings.reduce((one, other) => (peakOf(other) > peakOf(one) ? other : one));
    swing(box.current!.firstElementChild as HTMLElement, needle.current.update(peakOf(latest), now), latest.on ? keyName(latest.key) : '');
  });
  return (
    <div className="plain-meter" ref={box} role="img" aria-label="Level">
      <Line gauge={GAUGES[0]} rest="var(--engraved)" />
    </div>
  );
}

function Line({ style, gauge, rest, children }: { style?: CSSProperties; gauge: number; rest: string; children?: ReactNode }) {
  return (
    <div className="string-meter" style={style}>
      {children}
      <svg viewBox={`0 ${-HIGH / 2} 100 ${HIGH}`} preserveAspectRatio="none" aria-hidden="true">
        <path className="string-swing" d={SWING} />
        <path className="string-line" d="M0 0H100" style={{ strokeWidth: gauge, stroke: rest }} />
      </svg>
      <span className="string-note" />
    </div>
  );
}

function swing(line: HTMLElement, position: number, note: string): void {
  line.querySelector<SVGElement>('.string-swing')!.style.scale = `1 ${(position * HIGH * 0.42).toFixed(2)}`;
  line.toggleAttribute('data-sounds', position > 0.01);
  const name = line.lastElementChild!;
  if (name.textContent !== note) name.textContent = note;
}
