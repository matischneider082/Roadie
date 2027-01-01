import { Valves } from '../board/Valves';
import '../board/board.css';
import { arc, onDial } from '../controls/dial';

interface AmpProps {
  heat: 'cold' | 'warming' | 'on' | 'hot';
}

const HEAT = { cold: 0, warming: 0.7, on: 0.25, hot: 0.85 };
/** Where its three knobs stand, from 0 to 1. */
const KNOBS = [0.36, 0.5, 0.62];

/**
 * The app's tube amp, as on its icon, in the lines everything here is drawn with. Its two valves are those of the
 * pedalboard. They are cold until somebody is on the way in, so the picture says how far it is. Inside they are hot
 * while something is heard.
 */
export function Amp({ heat }: AmpProps) {
  return (
    <div className="door-amp" data-heat={heat} aria-hidden="true">
      <svg viewBox="0 0 440 372">
        <radialGradient id="amp-glow">
          <stop offset="0" stopColor="var(--halo)" stopOpacity="0.55" />
          <stop offset="0.45" stopColor="var(--halo)" stopOpacity="0.18" />
          <stop offset="1" stopColor="var(--halo)" stopOpacity="0" />
        </radialGradient>
        <path className="amp-handle" d="M150 44V32a20 20 0 0 1 20-20h100a20 20 0 0 1 20 20v12M164 44V34a8 8 0 0 1 8-8h96a8 8 0 0 1 8 8v10" />
        <rect className="amp-case" x="1" y="44" width="438" height="318" rx="30" />
        <path className="amp-shelf" d="M1 262h438" />
        <path className="amp-feet" d="M52 362v8M388 362v8" />
        {KNOBS.map((at, i) => (
          <g key={at} transform={`translate(${36 + i * 72} 280)`}>
            <path className="amp-ring" d={arc(0, 1)} />
            <path className="amp-value" d={arc(0, at)} />
            <path className="amp-value" d="M32 6v17.9" transform={`rotate(${onDial(at)} 32 32)`} />
          </g>
        ))}
        <circle className="amp-halo" cx="376" cy="312" r="26" fill="url(#amp-glow)" />
        <circle className="amp-lamp" cx="376" cy="312" r="6" />
      </svg>
      <Valves heat={HEAT[heat]} />
    </div>
  );
}
