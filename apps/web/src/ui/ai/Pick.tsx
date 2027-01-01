/**
 * Roadie itself: a guitar pick with a window for its eyes.
 *
 *     Pick          the drawing, in one shape, one colour and with one face
 *     RoadiePick    the one that is Roadie: looks as somebody chose, and reacts to what goes on
 *     PickChooser   the shapes and colours to choose from
 */
import { useId, type CSSProperties } from 'react';
import { useView } from '../../core/react';
import { Button } from '../controls';
import { useStatus } from '../frame/useStatus';
import { COLOURS, faceFor, pickColour, pickHears, pickMood, pickShape, SHAPES, type Face, type PickColour, type PickShape } from './pickLook';
import './pick.css';
import { useAiState } from './useAiState';

interface PickProps {
  shape: PickShape;
  colour: PickColour;
  face?: Face;
  /** Its height in pixels. */
  size: number;
  /** How long one nod takes, in seconds. */
  nod?: number;
}

/** Only a picture: whoever shows it says in words what it is for. */
export function Pick({ shape, colour, face = 'rests', size, nod }: PickProps) {
  const id = useId().replace(/\W/g, '');
  const { outline } = SHAPES[shape];
  const style = { '--pick': `var(--pick-${colour})`, '--nod': nod && `${nod}s` } as CSSProperties;
  return (
    <svg className="pick" data-face={face} data-colour={colour} viewBox="-2 0 104 108" width={size} height={size} style={style} aria-hidden="true">
      <defs>
        <clipPath id={`${id}-cut`}>
          <path d={outline} />
        </clipPath>
        <linearGradient id={`${id}-light`} x1="0" y1="0" x2="0.35" y2="1">
          <stop className="pick-shine" offset="0" />
          <stop className="pick-clear" offset="0.42" />
          <stop className="pick-shade" offset="1" />
        </linearGradient>
      </defs>
      <g className="pick-body">
        <path className="pick-material" d={outline} />
        <g clipPath={`url(#${id}-cut)`}>
          <Grain colour={colour} />
          <path d={outline} fill={`url(#${id}-light)`} />
          {/* The edge is ground down, so it catches the light at the top and is dark below. */}
          <path className="pick-edge" d={outline} />
          <path className="pick-rim" d={outline} transform="translate(5.5 5) scale(0.89)" />
          <path className="pick-gloss" d="M15 32C15 21 24 15 40 13" />
        </g>
        <rect className="pick-window" x="19" y="26" width="62" height="35" rx="16.5" />
        <Eyes face={face} />
      </g>
    </svg>
  );
}

/** Tortoiseshell is dark with amber streaks; the plain ones have the swirl of old celluloid. */
function Grain({ colour }: { colour: PickColour }) {
  if (colour === 'tortoise') {
    return (
      <g className="pick-flecks">
        <path d="M-4 30C16 26 34 8 58 -4L40 -4C26 6 14 14 -4 18Z" />
        <path d="M52 22C68 18 84 6 104 4L104 14C88 16 74 26 56 25Z" />
        <path d="M2 66C28 70 46 60 70 62C84 63 92 58 104 50L104 58C90 70 78 70 64 69C44 69 28 80 8 76Z" />
        <path d="M26 92C42 92 56 78 80 80L74 87C58 86 46 98 30 100Z" />
      </g>
    );
  }
  return (
    <g className="pick-swirl">
      <path d="M-4 40C18 20 40 44 62 24C78 10 92 18 104 8" />
      <path d="M4 66C28 60 40 82 64 68C80 58 90 62 100 50" />
      <path d="M24 92C38 84 50 100 72 84" />
    </g>
  );
}

/** Open eyes blink and look around; what it feels is a line. */
function Eyes({ face }: { face: Face }) {
  if (face === 'glad') return <path className="pick-smile" d="M31 47C33 39 41 39 43 47M57 47C59 39 67 39 69 47" />;
  return (
    <g className="pick-eyes">
      <rect x="32" y="35" width="10" height="17" rx="5" />
      <rect x="58" y="35" width="10" height="17" rx="5" />
    </g>
  );
}

/** Roadie, as somebody chose it. Every one on the screen makes the same face. */
export function RoadiePick({ size }: { size: number }) {
  const playing = useStatus((status) => status.state) !== 'stopped';
  const tempo = useView((view) => view.project.tempo);
  const waits = useAiState().unseen === 'sounds';
  const face = faceFor({ mood: pickMood.use(), typing: pickHears.use(), playing, waits });
  // One nod in two beats, so that it stays calm in a fast song.
  return <Pick shape={pickShape.use()} colour={pickColour.use()} face={face} size={size} nod={120 / tempo} />;
}

export function PickChooser({ onDone }: { onDone: () => void }) {
  const shape = pickShape.use();
  const colour = pickColour.use();
  return (
    <div className="pick-chooser">
      <Choices<PickShape> legend="Shape" of={SHAPES} value={shape} onChange={pickShape.set}
        picture={(one) => <Pick shape={one} colour={colour} size={34} />} />
      <Choices<PickColour> legend="Colour" of={COLOURS} value={colour} onChange={pickColour.set}
        picture={(one) => <Pick shape={shape} colour={one} size={34} />} />
      <Button edge="start" onClick={onDone}>Done</Button>
    </div>
  );
}

interface ChoicesProps<T extends string> {
  legend: string;
  of: Record<T, { label: string }>;
  value: T;
  onChange: (value: T) => void;
  picture: (value: T) => React.ReactNode;
}

/** One of several pictures. The browser's own radio buttons lie over them, so arrow keys and screen readers work. */
export function Choices<T extends string>({ legend, of, value, onChange, picture }: ChoicesProps<T>) {
  const name = useId();
  return (
    <fieldset className="pick-choices">
      <legend>{legend}</legend>
      {(Object.keys(of) as T[]).map((one) => (
        <span className="pick-choice" key={one}>
          <input type="radio" name={name} checked={one === value} aria-label={of[one].label} title={of[one].label} onChange={() => onChange(one)} />
          {picture(one)}
        </span>
      ))}
    </fieldset>
  );
}
