import { useRef, useState, type PointerEvent } from 'react';
import './swaps.css';

interface SwapsProps {
  /** Read aloud, for all of them. */
  label: string;
  names: readonly string[];
  onSwap: (a: number, b: number) => void;
}

/** Names in an order of the player's own. One is dragged onto another, or both are tapped, and they change places. */
export function Swaps({ label, names, onSwap }: SwapsProps) {
  const [picked, pick] = useState<number>();
  /** What has just happened. */
  const [news, setNews] = useState<string>();
  const drag = useRef<{ x: number; y: number; moved: boolean } | null>(null);
  const [held, hold] = useState<number>();
  const [over, mark] = useState<number>();

  const swap = (a: number, b: number) => {
    pick(undefined);
    if (a === b) return;
    setNews(`${names[a]} and ${names[b]} have changed places.`);
    onSwap(a, b);
  };
  const tap = (i: number) => {
    if (picked !== undefined) return swap(picked, i);
    setNews(undefined);
    pick(i);
  };
  const letGo = () => {
    hold(undefined);
    mark(undefined);
  };
  /** Which of its neighbours the pointer is on. */
  const target = (event: PointerEvent<HTMLButtonElement>) => {
    const slot = document.elementFromPoint(event.clientX, event.clientY)?.closest('button');
    if (!slot || slot.parentElement !== event.currentTarget.parentElement) return;
    return Array.from(slot.parentElement!.children).indexOf(slot);
  };

  const name = picked === undefined ? undefined : names[picked];
  return (
    <>
      <p className="swaps-hint" role="status" data-picking={name ? '' : undefined}>
        {name ? `Tap another slot to swap with ${name}, or tap ${name} again to cancel.` : (news ?? 'Drag controls to swap them, or tap two names.')}
      </p>
      <div className="swaps" role="group" aria-label={label}>
        {names.map((name, i) => (
          <button
            type="button"
            key={i}
            aria-label={`Move ${name}`}
            aria-pressed={picked === i}
            data-held={held === i || undefined}
            data-drop={over === i || undefined}
            // The capture keeps a drag with the name that it began on. A click also comes from a keyboard.
            onPointerDown={(event) => {
              if (!event.isPrimary || event.button !== 0) return;
              event.currentTarget.setPointerCapture(event.pointerId);
              drag.current = { x: event.clientX, y: event.clientY, moved: false };
            }}
            onPointerMove={(event) => {
              if (!drag.current || !event.currentTarget.hasPointerCapture(event.pointerId)) return;
              if (Math.hypot(event.clientX - drag.current.x, event.clientY - drag.current.y) > 5) drag.current.moved = true;
              if (!drag.current.moved) return;
              hold(i);
              mark(target(event));
            }}
            onPointerUp={(event) => {
              const j = target(event);
              letGo();
              if (drag.current?.moved && j !== undefined) swap(i, j);
            }}
            onPointerCancel={() => {
              letGo();
              drag.current = null;
            }}
            onClick={(event) => {
              if (!drag.current?.moved || event.detail === 0) tap(i);
              drag.current = null;
            }}
          >
            {name}
          </button>
        ))}
      </div>
    </>
  );
}
