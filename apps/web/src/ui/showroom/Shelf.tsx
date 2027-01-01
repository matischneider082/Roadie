import { useId, useLayoutEffect, useRef, type KeyboardEvent, type ReactNode } from 'react';
import { isKeyboardUser, Lamp, useReducedMotion } from '../controls';
import { kindName, type CatalogHit } from './catalog';
import { bodyOutline } from './geometry';
import { GUITARS, type Archetype, type Finish } from './guitars';
import { keyOf } from './models';
import { guitarOf } from './putOn';
import { cssColor } from './renderer';

export const TABS = [
  { id: 'guitar', label: 'Guitars' },
  { id: 'bass', label: 'Basses' },
  { id: 'drums', label: 'Drums' },
  { id: 'keyboard', label: 'Keys' },
  { id: 'strings', label: 'Strings' },
  { id: 'trumpet', label: 'Trumpets' },
  { id: 'saxophone', label: 'Sax' },
  { id: 'flute', label: 'Flute' },
  { id: 'amp', label: 'Amps' },
  { id: 'cab', label: 'Cabs' },
  { id: 'mic', label: 'Mics' },
  { id: 'fx', label: 'FX' },
  { id: 'profile', label: 'My profiles' },
] as const;
export type TabId = (typeof TABS)[number]['id'];
export const isTab = (id: string): id is TabId => TABS.some((tab) => tab.id === id);

const ACROSS: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1 };
const EVERY_WAY: Record<string, number> = { ...ACROSS, ArrowUp: -1, ArrowDown: 1 };

/** Several that share one stop of the Tab key: the arrows, Home and End lead from one to the next. */
function rove(event: KeyboardEvent<HTMLElement>, steps: Record<string, number>, count: number, at: number, go: (to: number) => void): void {
  if (event.altKey || event.ctrlKey || event.metaKey) return;
  const by = steps[event.key];
  const to = event.key === 'Home' ? 0 : event.key === 'End' ? count - 1 : by && (at + by + count) % count;
  if (to === undefined) return;
  event.preventDefault();
  event.stopPropagation();
  go(to);
  (event.currentTarget.children[to] as HTMLElement).focus();
}

interface TabsProps {
  tab: TabId;
  /** The id of the shelf that they change. */
  shelf: string;
  onChange: (tab: TabId) => void;
}

/** All thirteen at once, on as many lines as they need: what is out of sight is not looked for. */
export function Tabs({ tab, shelf, onChange }: TabsProps) {
  const at = TABS.findIndex(({ id }) => id === tab);
  return (
    <div
      className="showroom-tabs"
      role="tablist"
      aria-label="Gear categories"
      onKeyDown={(event) => rove(event, ACROSS, TABS.length, at, (to) => onChange(TABS[to]!.id))}
    >
      {TABS.map(({ id, label }) => (
        <button key={id} type="button" role="tab" aria-selected={id === tab} aria-controls={shelf} tabIndex={id === tab ? 0 : -1} onClick={() => onChange(id)}>
          <span>{label}</span>
        </button>
      ))}
    </div>
  );
}

interface ShelfProps {
  label: string;
  items: readonly CatalogHit[];
  /** The one on the stage. */
  shown: CatalogHit | undefined;
  /** What the track has of these, and the words for it. */
  isOn: (hit: CatalogHit) => boolean;
  onTrack: string;
  finishOf: (hit: CatalogHit) => Finish | undefined;
  onChoose: (hit: CatalogHit) => void;
}

/** Everything of one kind by its name, because most of it would look the same in small. */
export function Shelf({ label, items, shown, isOn, onTrack, finishOf, onChoose }: ShelfProps) {
  const list = useRef<HTMLDivElement>(null);
  const calm = useReducedMotion();
  const last = useRef<readonly CatalogHit[]>(null);
  const at = shown ? items.indexOf(shown) : -1;
  const key = shown && keyOf(shown);

  /** Not `scrollIntoView`, which would move the whole room as well. */
  function centre(behavior: ScrollBehavior): void {
    const { current: box } = list;
    const chosen = box?.querySelector<HTMLElement>('[aria-checked=true]');
    if (!box || !chosen) return;
    const left = chosen.offsetLeft + (chosen.clientWidth - box.clientWidth) / 2;
    box.scrollTo({ left, top: chosen.offsetTop + (chosen.clientHeight - box.clientHeight) / 2, behavior });
  }
  useLayoutEffect(() => {
    centre(last.current === items && !calm ? 'smooth' : 'instant');
    last.current = items;
  }, [key, items, calm]);
  // It has no size before the window opens, and another one whenever that changes.
  useLayoutEffect(() => {
    const observer = new ResizeObserver(() => centre('instant'));
    observer.observe(list.current!);
    return () => observer.disconnect();
  }, []);

  return (
    <div
      ref={list}
      className="showroom-items scrolls"
      role="radiogroup"
      aria-label={label}
      // After a tap the arrows mean the next thing on the shelf, wherever the finger was, and the room sees to that.
      onKeyDown={(event) => {
        if (isKeyboardUser()) rove(event, EVERY_WAY, items.length, at, (to) => onChoose(items[to]!));
      }}
    >
      {items.map((hit, i) => {
        const finish = finishOf(hit);
        return (
          <button key={keyOf(hit)} type="button" role="radio" aria-checked={i === at} tabIndex={i === Math.max(0, at) ? 0 : -1} onClick={() => onChoose(hit)}>
            {isOn(hit) && <Lamp on />}
            {finish && <Silhouette id={guitarOf(hit)!.id} finish={finish} />}
            <span className="showroom-name">
              <b>
                <Name hit={hit} />
              </b>
              {hit.kind === 'fx' && <small>{kindName(hit)}</small>}
              {isOn(hit) && <Aside>, {onTrack}</Aside>}
            </span>
          </button>
        );
      })}
    </div>
  );
}

/** Without a break after a hyphen, as in "24-Fret". A name of the player's own can be longer than the line. */
export const Name = ({ hit: { kind, name } }: { hit: CatalogHit }): ReactNode =>
  kind === 'profile'
    ? name
    : name.split(/(\S+-\S+)/).map((part, i) =>
        i % 2 ? (
          <span key={i} className="showroom-word">
            {part}
          </span>
        ) : (
          part
        ),
      );

/** Only read aloud. */
export const Aside = ({ children }: { children: ReactNode }) => <span className="showroom-aside">{children}</span>;

const silhouettes = new Map(
  GUITARS.map(({ id }) => [id, bodyOutline(id).map(([x, y]) => `${x.toFixed(3)},${(-y).toFixed(3)}`).join(' ')]),
);

/** Guitars are told apart by their shape, so they have it before their name. */
function Silhouette({ id, finish }: { id: Archetype; finish: Finish }) {
  const gradient = useId();
  const isAcoustic = id === 'dreadnought' || id === 'classical';
  return (
    <svg viewBox="-2.3 -3.7 4.6 6.1" aria-hidden="true" className="showroom-mini">
      <defs>
        <radialGradient id={gradient}>
          <stop stopColor={cssColor(finish.body, 1.2)} />
          <stop offset=".56" stopColor={cssColor(finish.body)} />
          <stop offset="1" stopColor={cssColor(finish.edge)} />
        </radialGradient>
      </defs>
      <g transform="rotate(16)">
        <polygon points={silhouettes.get(id)} fill={`url(#${gradient})`} stroke={cssColor(finish.body)} strokeWidth=".055" />
        <path d="M-.3 -1 L-.2 -3.5 H.2 L.3 -1Z" fill={cssColor(finish.fretboard)} stroke={cssColor(finish.neck)} strokeWidth=".055" />
        {isAcoustic ? (
          <circle cy="-.24" r=".44" className="showroom-hole" />
        ) : (
          <path d="M-.39 -.5h.78M-.39 .25h.78" stroke={cssColor(finish.pickguard)} strokeWidth=".27" />
        )}
        <path d="M-.45 .79h.9M-.17 -2h.34M-.17 -2.6h.34" stroke={cssColor(finish.hardware)} strokeWidth=".09" />
      </g>
    </svg>
  );
}
