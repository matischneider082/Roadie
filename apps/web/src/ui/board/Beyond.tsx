import { useEffect, useState, type RefObject } from 'react';
import { Icon, useReducedMotion } from '../controls';

/** So much of the row lies under an edge, and what has its middle there counts as out of sight. As in board.css. */
const EDGE_PX = 104;
/** Between an edge and the unit that has been brought into sight. */
const CLEAR_PX = 8;

type Side = 'before' | 'after';
type Out = Record<Side, string[]>;

const unitsOf = (row: HTMLElement): HTMLElement[] => [...row.querySelectorAll<HTMLElement>(':scope > [data-name]')];

/** What stands beyond the left and the right side of the row, by name. */
function outOfSight(row: HTMLElement): Out {
  const from = row.getBoundingClientRect().left;
  const width = row.clientWidth;
  const units = unitsOf(row).map((unit) => {
    const { left, right } = unit.getBoundingClientRect();
    return { name: unit.dataset.name!, left: left - from, right: right - from, middle: (left + right) / 2 - from };
  });
  /** Nothing is, as long as the outermost is whole. */
  const names = (outermost: (typeof units)[number], isCut: boolean, isOut: (unit: typeof outermost) => boolean) => {
    const out = isCut ? units.filter(isOut) : [];
    return (isCut && out.length === 0 ? [outermost] : out).map(({ name }) => name);
  };
  const [first, last] = [units[0]!, units.at(-1)!];
  return {
    before: names(first, first.left < 0, ({ middle }) => middle < EDGE_PX),
    after: names(last, last.right > width, ({ middle }) => middle > width - EDGE_PX),
  };
}

/**
 * Where the row is wider than its place, each side says by name what is behind it, so that nobody has to find out that it
 * can be pushed. A tap goes there. The Tab key needs no such way: whatever has the focus comes into sight by itself.
 */
export function Beyond({ row }: { row: RefObject<HTMLDivElement | null> }) {
  const [out, setOut] = useState<Out>({ before: [], after: [] });
  const isCalm = useReducedMotion();
  useEffect(() => {
    const element = row.current!;
    const look = () =>
      setOut((now) => {
        const next = outOfSight(element);
        return String([now.before, '|', now.after]) === String([next.before, '|', next.after]) ? now : next;
      });
    look();
    const resized = new ResizeObserver(look);
    resized.observe(element);
    element.addEventListener('scroll', look, { passive: true });
    return () => {
      resized.disconnect();
      element.removeEventListener('scroll', look);
    };
  }, [row]);
  /** The nearest of them goes to the other side, so that as many as possible of those after it are seen as well. */
  const goTo = (side: Side) => {
    const element = row.current!;
    const name = side === 'after' ? out.after[0] : out.before.at(-1);
    const unit = unitsOf(element).find((one) => one.dataset.name === name);
    if (!unit) return;
    const [box, place] = [unit.getBoundingClientRect(), element.getBoundingClientRect()];
    const left = side === 'after' ? box.left - place.left - EDGE_PX - CLEAR_PX : box.right - place.right + EDGE_PX + CLEAR_PX;
    element.scrollBy({ left, behavior: isCalm ? 'instant' : 'smooth' });
  };
  return (['before', 'after'] as const).map(
    (side) =>
      out[side].length > 0 && (
        <button key={side} type="button" tabIndex={-1} className="board-beyond" data-side={side} onClick={() => goTo(side)}>
          <span>
            {out[side].map((name) => (
              <span key={name}>{name}</span>
            ))}
          </span>
          <Icon name="chevron" size={20} />
        </button>
      ),
  );
}
