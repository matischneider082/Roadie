import { PEDALS } from '../board/pedals';
import { GAUGES, StringDot } from '../controls';
import { commandName, FRET_COMMANDS } from './commands';

/** One fret of the drawing. It goes on to both sides, so that six of them make a neck of any width. */
const SPACING = 18;
const HIGH = 6 * SPACING;
const yOf = (string: number) => (string - 0.5) * SPACING;
const A = 5;
const LOW_E = 6;

/** What each fret at the top of the neck does on the two lowest strings. */
export function FretRemote({ on }: { on: boolean }) {
  return (
    <ol className="fret-remote" data-off={!on || undefined}>
      {FRET_COMMANDS.map(({ fret, lowE, a }) => (
        <li key={fret}>
          <span className="fret-number" role="img" aria-label={`Fret ${fret}`}>
            {fret}
          </span>
          <svg viewBox={`-50 0 100 ${HIGH}`} height={HIGH} aria-hidden="true">
            {fret % 2 === 1 && <circle cy={HIGH * 0.36} r="3.5" fill="var(--engraved)" />}
            {[1, 2, 3, 4, 5, 6].map((string) => (
              <rect
                key={string}
                x="-500"
                y={yOf(string) - 1}
                width="1000"
                height={GAUGES[string]}
                fill={`var(--string-${string})`}
                opacity={string >= A ? 1 : 0.4}
              />
            ))}
            {[A, LOW_E].map((string) => (
              <circle key={string} cy={yOf(string)} r="7" fill={`var(--string-${string})`} />
            ))}
          </svg>
          {/* The footswitches are called what they are called on the board. */}
          <Does string={A} name={PEDALS.find(({ command }) => command === a)!.name} />
          <Does string={LOW_E} name={commandName(lowE)} />
        </li>
      ))}
    </ol>
  );
}

function Does({ string, name }: { string: number; name: string }) {
  return (
    <span className="fret-command">
      <StringDot string={string} size={18} numbered />
      <span>{name}</span>
    </span>
  );
}
