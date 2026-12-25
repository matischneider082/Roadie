import { PEDALS } from '../board/pedals';
import { GAUGES } from '../controls';
import { commandName, FRET_COMMANDS } from './commands';

const WIDTH = 584;
const FRET = WIDTH / FRET_COMMANDS.length;
/** From the top down: the numbers of the frets, the neck, and what they do. */
const NECK = 28;
const NECK_HEIGHT = 108;
const SPACING = NECK_HEIGHT / 6;
const BELOW = NECK + NECK_HEIGHT;
const LINE = 18;

const yOf = (string: number) => NECK + (string - 0.5) * SPACING;
/** Two strings have buttons. The footswitches are called what they are called on the board. */
const A = { string: 5, name: (at: (typeof FRET_COMMANDS)[number]) => PEDALS.find(({ command }) => command === at.a)!.name, y: BELOW + 26 };
const LOW_E = { string: 6, name: (at: (typeof FRET_COMMANDS)[number]) => commandName(at.lowE), y: BELOW + 54 };

/** The top of the neck, with what each fret does on the two lowest strings, in the colours of the strings. */
export function FretRemote() {
  return (
    <svg className="fret-remote" viewBox={`0 0 ${WIDTH} ${BELOW + 54 + LINE + 8}`} role="img" aria-label={IN_WORDS}>
      <rect y={NECK} width={WIDTH} height={NECK_HEIGHT} fill="rgb(8 11 10 / 0.26)" />
      {FRET_COMMANDS.map(({ fret }, i) => (
        <g key={fret}>
          {i > 0 && <rect x={i * FRET - 0.5} y={NECK} width="1" height={NECK_HEIGHT} fill="var(--hair)" />}
          {(fret === 15 || fret === 17 || fret === 19) && <circle cx={(i + 0.5) * FRET} cy={NECK + NECK_HEIGHT * 0.36} r="3.5" fill="var(--engraved)" />}
          <text x={(i + 0.5) * FRET} y="18" className="fret-number">
            {fret}
          </text>
        </g>
      ))}
      {[1, 2, 3, 4, 5, 6].map((string) => (
        <rect
          key={string}
          y={yOf(string) - 1}
          width={WIDTH}
          height={GAUGES[string]}
          fill={`var(--string-${string})`}
          opacity={string >= A.string ? 1 : 0.4}
        />
      ))}
      {[A, LOW_E].map(({ string, name, y }) =>
        FRET_COMMANDS.map((at, i) => (
          <g key={`${string} ${at.fret}`} fill={`var(--string-${string})`}>
            <circle cx={(i + 0.5) * FRET} cy={yOf(string)} r="7" />
            {linesOf(name(at)).map((line, n) => (
              <text key={line} x={(i + 0.5) * FRET} y={y + n * LINE} className="fret-command">
                {line}
              </text>
            ))}
          </g>
        )),
      )}
    </svg>
  );
}

/** "Previous sound" and "Play or stop" are wider than a fret. */
function linesOf(name: string): string[] {
  const at = name.lastIndexOf(' ');
  return at < 0 || name.length < 9 ? [name] : [name.slice(0, at), name.slice(at + 1)];
}

const list = ({ name }: typeof A) => FRET_COMMANDS.map((at) => `${at.fret} ${name(at)}`).join(', ');
const IN_WORDS = `On the A string: ${list(A)}. On the low E: ${list(LOW_E)}.`;
