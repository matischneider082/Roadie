/** The hands of a roadie. Each is in two halves: what is behind the instrument, and the fingers in front of it. */
import type { ReactNode } from 'react';
import { INSTRUMENTS, on, type Instrument, type InstrumentName } from './instruments';

type Spot = readonly [x: number, y: number];
/** Which of the two hands it is: they move in turns. */
type Beat = 'one' | 'two';

/** One finger: a thick line with a dark edge, so that it can be told from the hand and from the next finger. */
function Finger({ from: [x1, y1], to: [x2, y2], thick }: { from: Spot; to: Spot; thick: number }) {
  const line = (by: number) => `M${x1 - by} ${y1 - by}L${x2 - by} ${y2 - by}`;
  return (
    <>
      <path className="band-ink" d={line(0)} strokeWidth={thick + 1.3} />
      <path className="band-finger" d={line(0)} strokeWidth={thick} />
      <path className="band-gleam" d={line(0.7)} strokeWidth={thick * 0.28} />
    </>
  );
}

function Palm({ x = 0, y = 0, wide, high }: { x?: number; y?: number; wide: number; high: number }) {
  return (
    <>
      <ellipse className="band-palm" cx={x} cy={y} rx={wide} ry={high} />
      <ellipse className="band-glint" cx={x - wide * 0.3} cy={y - high * 0.35} rx={wide * 0.38} ry={high * 0.3} />
    </>
  );
}

const FOUR = [0, 1, 2, 3] as const;

function At({ spot, turn = 0, beat, layer, children }: { spot: Spot; turn?: number; beat?: Beat; layer: 'behind' | 'front'; children: ReactNode }) {
  return (
    <g transform={`translate(${spot[0].toFixed(1)} ${spot[1].toFixed(1)}) rotate(${turn})`} data-hand={layer}>
      <g className={beat && `band-hand-${beat}`}>{children}</g>
    </g>
  );
}

/** A stick through a closed hand. */
function Stick() {
  return (
    <>
      <path className="band-ink" d="M-9-6L38 11" strokeWidth="4.4" />
      <path className="band-stick" d="M-9-6L38 11" strokeWidth="3.1" />
      <ellipse className="band-stick-tip" cx="38.5" cy="11.2" rx="3.2" ry="2.5" transform="rotate(20 38.5 11.2)" />
      <Palm y={-1} wide={8} high={7.4} />
      <Finger from={[1.5, -6.5]} to={[4.5, 3.5]} thick={3.6} />
      <Finger from={[-2.8, -7.5]} to={[0.2, 3.5]} thick={3.6} />
    </>
  );
}

/** Flat on keys. */
const Pressing = () => (
  <>
    <Palm y={8} wide={9.4} high={6} />
    {FOUR.map((i) => <Finger key={i} from={[-6.6 + i * 4.4, 6]} to={[-7.4 + i * 4.9, -3.6 + Math.abs(i - 1.4) * 1.5]} thick={3.8} />)}
  </>
);

const Mirrored = ({ children }: { children: ReactNode }) => <g transform="scale(-1 1)">{children}</g>;

interface Halves {
  behind?: ReactNode;
  front: ReactNode;
}

/** For every way to hold something: where the hands are and what they do. Points are those of the picture. */
const GRIPS: Record<Instrument['held'], (instrument: Instrument) => Halves> = {
  strings: ({ place, fret = [0, 0], pick = [0, 0] }) => {
    // Half as wide as the neck is where the hand goes round it.
    const neck = 24 * place.size;
    return {
      behind: (
        <At layer="behind" spot={fret} turn={place.turn} beat="two">
          <Finger from={[-3, 0]} to={[-3.4, -neck - 1.6]} thick={4.6} />
          <Palm y={neck + 2.2} wide={9} high={5.6} />
        </At>
      ),
      front: (
        <>
          <At layer="front" spot={fret} turn={place.turn} beat="two">
            {FOUR.map((i) => <Finger key={i} from={[-6.6 + i * 4.4, neck + 3.4]} to={[-6.2 + i * 4.4, -neck * 0.35 + Math.abs(i - 1.2) * 1.3]} thick={3.7} />)}
          </At>
          <At layer="front" spot={pick} turn={place.turn + 24} beat="one">
            <Palm x={-8} y={10} wide={8.6} high={7.4} />
            <Finger from={[-7, 13]} to={[1, 4.5]} thick={4} />
            <path className="band-plectrum" d="M-2.4-2.8C-1.2-5.2 3-5.4 4.2-3 4.8-1.6 2.4 3 1 3.4-.6 3.4-3.2-1.2-2.4-2.8z" />
            <Finger from={[-5, 6]} to={[1.4, -0.4]} thick={4.4} />
          </At>
        </>
      ),
    };
  },
  keys: ({ place }) => ({
    front: (
      <>
        <At layer="front" spot={on(place, 205, 166)} turn={-1} beat="one"><Pressing /></At>
        <At layer="front" spot={on(place, 455, 166)} turn={-9} beat="two"><Pressing /></At>
      </>
    ),
  }),
  pads: ({ place }) => {
    const [left, right] = [on(place, 196, 140), on(place, 452, 140)];
    const thumb = <Finger from={[-1, -2]} to={[11, -6]} thick={4.6} />;
    return {
      behind: (
        <>
          <At layer="behind" spot={left} turn={-4}><Palm x={-3} wide={7.5} high={10} /></At>
          <At layer="behind" spot={right} turn={-4}><Palm x={3} wide={7.5} high={10} /></At>
        </>
      ),
      front: (
        <>
          <At layer="front" spot={left} turn={-4} beat="one">{thumb}</At>
          <At layer="front" spot={right} turn={-4} beat="two"><Mirrored>{thumb}</Mirrored></At>
        </>
      ),
    };
  },
  sticks: ({ place }) => ({
    front: (
      <>
        <At layer="front" spot={on(place, 118, 18)} beat="one"><Stick /></At>
        <At layer="front" spot={on(place, 530, 18)} beat="two"><Mirrored><Stick /></Mirrored></At>
      </>
    ),
  }),
  valves: ({ place }) => ({
    behind: <At layer="behind" spot={on(place, 300, 150)} turn={-9}><Palm y={4} wide={8} high={9} /></At>,
    front: (
      <>
        <At layer="front" spot={on(place, 300, 150)} turn={-9}>
          {[0, 1, 2].map((i) => <Finger key={i} from={[-9, -4 + i * 4.6]} to={[4, -5 + i * 4.6]} thick={3.9} />)}
        </At>
        <At layer="front" spot={on(place, 340, 24)} turn={-9} beat="one">
          <Palm x={6} y={-9} wide={9} high={6.4} />
          {[0, 1, 2].map((i) => <Finger key={i} from={[-6.5 + i * 6, -8]} to={[-9.6 + i * 9.3, -1.5]} thick={4} />)}
        </At>
      </>
    ),
  }),
  mic: ({ place }) => ({
    behind: <At layer="behind" spot={on(place, 250, 111)} turn={place.turn}><Palm y={9} wide={9.5} high={6} /></At>,
    front: (
      <>
        <At layer="front" spot={on(place, 250, 111)} turn={place.turn}>
          {FOUR.map((i) => <Finger key={i} from={[-8 + i * 5, 8.5]} to={[-7.6 + i * 5, -6.5]} thick={4.3} />)}
        </At>
        <At layer="front" spot={[22, 108]} beat="one"><Palm wide={8} high={7.4} /></At>
      </>
    ),
  }),
  nothing: () => ({
    front: (
      <>
        <At layer="front" spot={[36, 112]} beat="one"><Palm wide={8.6} high={8} /></At>
        <At layer="front" spot={[164, 112]} beat="two"><Palm wide={8.6} high={8} /></At>
      </>
    ),
  }),
};

export const handsOn = (name: InstrumentName): Halves => GRIPS[INSTRUMENTS[name].held](INSTRUMENTS[name]);
