import { useRef } from 'react';
import { useFrame } from '../../core/react';
import { keyName } from '../../core/music';
import { heldKeys } from '../../core/status';

/** From the lowest to the highest key of a piano, which has 52 white ones. */
const KEYS = Array.from({ length: 88 }, (_, i) => 21 + i);
const isBlack = (key: number): boolean => [1, 3, 6, 8, 10].includes(key % 12);
const WHITE = KEYS.filter((key) => !isBlack(key));
const BLACK = KEYS.filter(isBlack);

/** All the keys of a piano. Those that are held light up, the brighter the harder they were struck. */
export function KeyMeters() {
  const box = useRef<HTMLDivElement>(null);
  const shown = useRef<readonly number[]>([]);
  useFrame((status) => {
    const held = heldKeys(status);
    if (held.length === shown.current.length && held.every((key, i) => key === shown.current[i])) return;
    shown.current = held;
    for (const one of box.current!.querySelectorAll<SVGElement>('[data-key]')) {
      const key = Number(one.dataset.key);
      const sounds = held.includes(key);
      if (sounds === 'sounds' in one.dataset) continue;
      one.toggleAttribute('data-sounds', sounds);
      const vel = status.strings.find((live) => live.on && live.key === key)?.vel ?? 100;
      one.style.fillOpacity = sounds ? String(0.35 + 0.65 * (vel / 127)) : '';
    }
    box.current!.lastElementChild!.textContent = held.map(keyName).join(' ');
  });
  return (
    <div className="key-meters" ref={box} role="img" aria-label="Keys that are held">
      <svg viewBox={`0 0 ${WHITE.length} 10`} preserveAspectRatio="none" aria-hidden="true">
        {WHITE.map((key, i) => (
          <rect key={key} data-key={key} x={i + 0.06} width="0.88" height="10" />
        ))}
        {BLACK.map((key) => (
          <rect key={key} data-key={key} data-black="" x={WHITE.indexOf(key - 1) + 0.7} width="0.6" height="6.2" />
        ))}
      </svg>
      <p className="key-names" />
    </div>
  );
}
