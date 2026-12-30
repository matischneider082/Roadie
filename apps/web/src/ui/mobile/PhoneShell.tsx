/**
 * The phone layout below the song's line: one pedal, the names of all of them, and three footswitches that stay.
 *
 * A swipe brings the next pedal, wherever the finger is not playing or turning something. The names move along, and a tap
 * on one is the other way there.
 */
import { useLayoutEffect, useRef, type PointerEvent, type ReactNode } from 'react';
import { flushSync } from 'react-dom';
import { useStudio } from '../../core/react';
import { Chooser, useReducedMotion } from '../controls';
import { MobileFoot } from './MobileFoot';
import { showPane, usePanes, type Pane } from './panes';
import { follow, landing, meaning } from './swipe';

/**
 * A finger there plays, writes, drags or scrolls sideways. Sliders and knobs let go of a swipe by themselves, see
 * `useSlide`.
 */
const NOT_FOR_SWIPES = '.neck, .lanes, .section-row, .editor, .fader.horizontal, .pedal-foot, .side-panel, input, textarea';
/** As in the styles: how long a pedal takes to its place, and the gap between two. */
const SETTLE_MS = 160;
const GAP_PX = 4;

interface Finger {
  id: number;
  x: number;
  y: number;
  /** The last two places, for the speed on letting go. */
  trail: { x: number; at: number }[];
  isSwipe: boolean;
}

export function PhoneShell({ children }: { children: ReactNode }) {
  const studio = useStudio();
  const { pane, panes, before, after } = usePanes();
  const isCalm = useReducedMotion();
  const shell = useRef<HTMLDivElement>(null);
  const row = useRef<HTMLDivElement>(null);
  const finger = useRef<Finger | null>(null);
  const settling = useRef(0);
  const swipedAt = useRef(-Infinity);

  /** `at` in pixels. The names read how far it is on the way to the next pedal. */
  const place = (at: number) => {
    const width = row.current!.clientWidth + GAP_PX;
    shell.current!.style.setProperty('--swipe', String(-at / width));
    // Not even 0 when it stands still: what lies over the window would then hang on the row instead.
    row.current!.style.transform = at === 0 || isCalm ? '' : `translateX(${at}px)`;
  };
  const isEnd = (dx: number) => (dx < 0 ? !after : !before);

  const settle = (dx: number, to: -1 | 0 | 1) => {
    const next = to === 1 ? after : to === -1 ? before : undefined;
    const arrive = () => {
      settling.current = 0;
      delete shell.current!.dataset.settling;
      if (next) flushSync(() => showPane(studio, next.value));
      place(0);
      if (next && !isCalm) row.current!.querySelector('.view')?.animate([{ opacity: 0 }, { opacity: 1 }], 120);
    };
    if (isCalm || dx === 0) return arrive();
    shell.current!.dataset.settling = '';
    // Not 0, which would take the transition away with the place.
    place(to === 0 ? 0.01 : -to * (row.current!.clientWidth + GAP_PX));
    settling.current = window.setTimeout(arrive, SETTLE_MS);
  };
  useLayoutEffect(() => () => clearTimeout(settling.current), []);
  // Otherwise the browser believes the page is still gliding after a quick swipe, and swallows the next tap.
  useLayoutEffect(() => {
    const element = shell.current!;
    const onTouchMove = (event: TouchEvent) => {
      if (finger.current?.isSwipe && event.cancelable) event.preventDefault();
    };
    element.addEventListener('touchmove', onTouchMove, { passive: false });
    return () => element.removeEventListener('touchmove', onTouchMove);
  }, []);

  const onPointerDown = (event: PointerEvent<HTMLElement>) => {
    const target = event.target as Element;
    // One that comes first follows none, even if nobody heard the last one leave.
    if (finger.current && !event.isPrimary) {
      // Two fingers do something else, unless the first is on its way already.
      if (!finger.current.isSwipe) finger.current = null;
      return;
    }
    if (settling.current || event.button !== 0) return;
    // React counts what lies in a menu as inside.
    if (!event.currentTarget.contains(target) || target.closest(NOT_FOR_SWIPES)) return;
    const { pointerId: id, clientX: x, clientY: y, timeStamp: at } = event;
    finger.current = { id, x, y, trail: [{ x, at }], isSwipe: false };
  };
  const onPointerMove = (event: PointerEvent<HTMLElement>) => {
    const now = finger.current;
    if (now?.id !== event.pointerId || event.buttons === 0) return;
    const dx = event.clientX - now.x;
    if (!now.isSwipe) {
      const means = meaning(dx, event.clientY - now.y);
      if (means === 'other') finger.current = null;
      if (means !== 'swipe') return;
      now.isSwipe = true;
      // From here on nothing under the finger hears of it, so it presses nothing either.
      event.currentTarget.setPointerCapture(event.pointerId);
    }
    now.trail = [...now.trail.slice(-3), { x: event.clientX, at: event.timeStamp }];
    place(follow(dx, isEnd(dx)));
  };
  const letGo = (event: PointerEvent<HTMLElement>, isCancelled: boolean) => {
    const now = finger.current;
    if (now?.id !== event.pointerId) return;
    finger.current = null;
    if (!now.isSwipe) return;
    swipedAt.current = event.timeStamp;
    const dx = event.clientX - now.x;
    const first = now.trail[0]!;
    const speed = (event.clientX - first.x) / Math.max(1, event.timeStamp - first.at);
    settle(dx, isCancelled ? 0 : landing(dx, speed, row.current!.clientWidth, isEnd(dx)));
  };

  return (
    <div
      ref={shell}
      className="phone-shell"
      data-swipes=""
      data-behind-sheets
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={(event) => letGo(event, false)}
      onPointerCancel={(event) => letGo(event, true)}
      onClickCapture={(event) => {
        if (event.timeStamp - swipedAt.current > 50) return;
        event.preventDefault();
        event.stopPropagation();
      }}
    >
      <div className="pedal-rail">
        <div ref={row} className="pedal-row">
          {before && <NextPedal side="before" name={before.label} />}
          {children}
          {after && <NextPedal side="after" name={after.label} />}
        </div>
      </div>
      <PaneNames pane={pane} panes={panes} onChoose={(next) => next !== pane && showPane(studio, next)} />
      <MobileFoot />
    </div>
  );
}

/** Its edge can always be seen, which says that there is more; the rest comes with the finger. */
const NextPedal = ({ side, name }: { side: 'before' | 'after'; name: string }) => (
  <div className="pedal-next" data-side={side} aria-hidden="true">
    {name}
  </div>
);

/** The names of the pedals in one line, the one in front in the middle as far as the line allows. */
function PaneNames({ pane, panes, onChoose }: { pane: Pane | null; panes: readonly { value: Pane; label: string }[]; onChoose: (pane: Pane) => void }) {
  const place = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    const element = place.current!;
    const line = element.firstElementChild as HTMLElement;
    const measure = () => {
      const buttons = [...line.children] as HTMLElement[];
      const at = buttons.findIndex(({ dataset }) => dataset.value === pane);
      const room = element.clientWidth;
      /** Where the line stands with this name in the middle, without leaving a hole at either end. */
      const middle = (button: HTMLElement | undefined) => {
        if (!button || line.scrollWidth <= room) return Math.max(0, (room - line.scrollWidth) / 2);
        return Math.min(0, Math.max(room - line.scrollWidth, room / 2 - button.offsetLeft - button.offsetWidth / 2));
      };
      const here = middle(buttons[at]);
      element.style.setProperty('--here', `${here}px`);
      element.style.setProperty('--to-before', `${middle(buttons[at - 1] ?? buttons[at]) - here}px`);
      element.style.setProperty('--to-after', `${middle(buttons[at + 1] ?? buttons[at]) - here}px`);
    };
    const resized = new ResizeObserver(measure);
    resized.observe(element);
    // The widths of the names come with their typeface.
    void document.fonts?.ready.then(measure);
    measure();
    return () => resized.disconnect();
  }, [pane, panes]);
  return (
    <nav ref={place} className="mobile-nav" aria-label="Views">
      <Chooser<Pane | ''> label="Views" size="large" options={panes} value={pane ?? ''} onChange={(next) => next && onChoose(next)} />
    </nav>
  );
}
