/** One roadie with an instrument: a pick or a blob with a window for its eyes. Only a picture, moved by band.css. */
import { useId, type CSSProperties } from 'react';
import { handsOn } from './Hands';
import { INSTRUMENTS, type InstrumentName } from './instruments';
import type { FaceName, Look } from './looks';
import { bodyOf, hairOf, MOUSTACHE, type HairPart } from './shapes';
import './band.css';

const colours = ({ skin, dye }: Look) => ({ '--skin': `var(--band-${skin})`, '--dye': `var(--dye-${dye})` }) as CSSProperties;

/** From back to front: hair, body, the hands' far halves, the instrument, fingers. */
export function Figure({ look, instrument, asleep }: { look: Look; instrument: InstrumentName; asleep?: boolean }) {
  const { place, seat, picture } = INSTRUMENTS[instrument];
  const { behind, front } = handsOn(instrument);
  return (
    <svg className="band-figure" viewBox="0 -8 200 184" style={colours(look)} aria-hidden="true">
      <ellipse className="band-shade" cx="100" cy="170" rx="40" ry="3.6" />
      <ellipse className="band-ring" cx="100" cy="170" rx="30" ry="2.6" />
      <g className="band-body">
        <g transform={`translate(${seat.x} ${seat.y}) scale(${seat.size})`}>
          <Someone look={asleep ? { ...look, face: 'sleepy' } : look} />
        </g>
        {behind}
        {picture && (
          <image href={picture} x="-14" y="-8" width="676" height="238" transform={`translate(${place.x} ${place.y}) rotate(${place.turn}) scale(${place.size})`} />
        )}
        {front}
      </g>
    </svg>
  );
}

/** Only the head, for a small place. */
export function Head({ look, size }: { look: Look; size: number }) {
  return (
    <svg className="band-figure" viewBox="-8 -20 136 136" width={size} height={size} style={colours(look)} aria-hidden="true">
      <Someone look={look} />
    </svg>
  );
}

function Someone({ look }: { look: Look }) {
  const id = useId().replace(/\W/g, '');
  const { outline, rim } = bodyOf(look.cut);
  const hair = hairOf(look.hair);
  return (
    <>
      <defs>
        <linearGradient id={`${id}-lit`} x1="0.2" y1="0" x2="0.55" y2="1">
          <stop offset="0" stopColor="white" stopOpacity="0.34" />
          <stop offset="0.34" stopColor="white" stopOpacity="0" />
          <stop className="band-dark" offset="0.55" stopOpacity="0" />
          <stop className="band-dark" offset="1" stopOpacity="0.42" />
        </linearGradient>
        <linearGradient id={`${id}-edge`} x1="0" y1="0" x2="0.5" y2="1">
          <stop offset="0" stopColor="white" stopOpacity="0.75" />
          <stop offset="0.45" stopColor="white" stopOpacity="0.08" />
          <stop offset="1" stopColor="white" stopOpacity="0.22" />
        </linearGradient>
      </defs>
      {hair.behind && <g className="band-nod"><Strands parts={hair.behind} /></g>}
      <path className="band-skin" d={outline} />
      <path d={outline} fill={`url(#${id}-lit)`} />
      <path d={rim} fill="none" stroke={`url(#${id}-edge)`} strokeWidth="1.5" />
      <rect className="band-window" x="25" y="36" width="70" height="36" rx="18" />
      <g className="band-eyes">{EYES[look.face]}</g>
      {hair.front && <Strands parts={hair.front(look.cut)} />}
      {look.lip === 'moustache' && <path className="band-hair" d={MOUSTACHE} transform="translate(-10.8 -9.5) scale(1.18)" />}
    </>
  );
}

const Strands = ({ parts }: { parts: readonly HairPart[] }) =>
  parts.map(({ d, paint }, i) => <path key={i} className={paint ? `band-hair-${paint}` : 'band-hair'} d={d} />);

const pill = (x: number, wide: number, high: number) => <rect x={x - wide / 2} y={54 - high / 2} width={wide} height={high} rx={wide / 2} />;
/** The eyes alone say how somebody feels. */
const EYES: Record<FaceName, React.ReactNode> = {
  calm: <>{pill(45, 10, 17)}{pill(75, 10, 17)}</>,
  happy: <path className="band-lid" d="M38 57q7-11 14 0M68 57q7-11 14 0" />,
  cool: <path d="M37 51h16q0 9-8 9t-8-9zM67 51h16q0 9-8 9t-8-9z" />,
  wide: <>{pill(45, 17, 17)}{pill(75, 17, 17)}</>,
  wink: <>{pill(45, 10, 17)}<path className="band-lid" d="M68 56h14" /></>,
  fierce: <path d="M37 47l16 6q-1 8-8 8-8-1-8-14zM83 47l-16 6q1 8 8 8 8-1 8-14z" />,
  sleepy: <path className="band-lid" d="M38 56h14M68 56h14" />,
};
