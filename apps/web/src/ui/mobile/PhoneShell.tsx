/**
 * The phone layout below the song's line: one pedal, the names of all of them, and three footswitches that stay.
 *
 * A swipe brings the next pedal, wherever the finger is not playing or turning something. The names move along, and a tap
 * on one is the other way there.
 */
import { useLayoutEffect, useRef, useState, type PointerEvent, type ReactNode } from 'react';
import { flushSync } from 'react-dom';
import { useStudio } from '../../core/react';
import { Chooser, IconButton, useReducedMotion } from '../controls';
import { isLarger } from '../larger';
import { MobileFoot } from './MobileFoot';
import { showPane, usePanes, type Pane } from './panes';
import { follow, landing, meaning } from './swipe';

/**
 * A finger there plays, writes, drags or scrolls sideways. Sliders and knobs let go of a swipe by themselves, see
 * `useSlide`.
 */
const NOT_FOR_SWIPES = '.neck, .lanes, .section-row, .editor, .fader.horizontal, .pedal-foot, .side-panel, input, textarea';
/** A row that goes on beyond its edge, which its style marks with `pan-x`: the finger moves the row, or nobody would get there. */
function isOnRow(target: Element, shell: Element): boolean {
  for (let one: Element | null = target; one && one !== shell; one = one.parentElement) {
    if (one.scrollWidth > one.clientWidth + 1 && getComputedStyle(one).touchAction.includes('pan-x')) return true;
  }
  return false;
}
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
      if (next) flushSync(() => showPane(studio, next.value, { bySwipe: true }));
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
  // Only a window at 400 per cent shows less than a view, and there the page scrolls. The wheel first brings all of the view,
  // and then does what it does in there: it turns from track to track, or moves the timeline.
  useLayoutEffect(() => {
    const element = shell.current!;
    const page = element.parentElement!;
    const onWheel = (event: WheelEvent) => {
      if (event.ctrlKey || event.shiftKey || event.deltaX !== 0 || getComputedStyle(page).overflowY !== 'auto') return;
      const { scrollTop, clientHeight, scrollHeight } = page;
      const canMove = event.deltaY < 0 ? scrollTop > 0 : scrollTop + clientHeight < scrollHeight - 1;
      if (canMove) event.stopPropagation();
    };
    element.addEventListener('wheel', onWheel, { capture: true, passive: true });
    return () => element.removeEventListener('wheel', onWheel, { capture: true });
  }, []);

  const onPointerDown = (event: PointerEvent<HTMLElement>) => {
    const target = event.target as Element;
    // One that comes first follows none, even if nobody heard the last one leave.
    if (finger.current && !event.isPrimary) {
      // Two fingers do something else, unless the first is on its way already.
      if (!finger.current.isSwipe) finger.current = null;
      return;
    }
    if (settling.current || event.button !== 0 || isLarger()) return;
    // React counts what lies in a menu as inside.
    if (!event.currentTarget.contains(target) || target.closest(NOT_FOR_SWIPES) || isOnRow(target, event.currentTarget)) return;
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
      {/* The footswitches stay below every sheet, so that the song can always be stopped. */}
      <div className="pedal-rail" data-behind-sheets>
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

/** The names of the pedals in one line with edge step controls so off-screen destinations stay discoverable. */
function PaneNames({ pane, panes, onChoose }: { pane: Pane; panes: readonly { value: Pane; label: string }[]; onChoose: (pane: Pane) => void }) {
  // Keep step controls outside the moving strip so its names stay aligned during a swipe.
  const place = useRef<HTMLElement>(null);
  const [edges, setEdges] = useState({ overflows: false, before: false, after: false });
  const at = panes.findIndex(({ value }) => value === pane);
  const prev = at > 0 ? panes[at - 1] : undefined;
  const next = at >= 0 && at < panes.length - 1 ? panes[at + 1] : undefined;

  useLayoutEffect(() => {
    // Measure the full bar separately from the space left between the two arrows.
    const element = place.current!;
    const bar = element.parentElement!;
    const line = element.firstElementChild as HTMLElement;
    /** Centre the active name and fade only the edges with more destinations. */
    const measure = () => {
      // The browser scrolls a name into sight for a screen reader, and that would come on top of where the line stands.
      element.scrollLeft = 0;
      // Match the name to its button before computing the two adjacent swipe positions.
      const buttons = [...line.children] as HTMLElement[];
      const room = element.clientWidth;
      /** Where the line stands with this name in the middle, without leaving a hole at either end. */
      const middle = (button: HTMLElement | undefined) => {
        if (!button || line.scrollWidth <= room) return Math.max(0, (room - line.scrollWidth) / 2);
        return Math.min(0, Math.max(room - line.scrollWidth, room / 2 - button.offsetLeft - button.offsetWidth / 2));
      };
      // Offset neighbouring names relative to the current resting position.
      const here = middle(buttons[at]);
      element.style.setProperty('--here', `${here}px`);
      element.style.setProperty('--to-before', `${middle(buttons[at - 1] ?? buttons[at]) - here}px`);
      element.style.setProperty('--to-after', `${middle(buttons[at + 1] ?? buttons[at]) - here}px`);
      // Measuring only the gap between the arrows would keep them visible after widening.
      const overflows = line.scrollWidth > bar.clientWidth + 1;
      const before = overflows && here < -1;
      const after = overflows && line.scrollWidth + here > room + 1;
      setEdges((cur) => (cur.overflows === overflows && cur.before === before && cur.after === after ? cur : { overflows, before, after }));
    };
    // Re-centre when font metrics or the available width change, including after rotation.
    const resized = new ResizeObserver(measure);
    resized.observe(element);
    resized.observe(line);
    // The widths of the names come with their typeface.
    void document.fonts?.ready.then(measure);
    measure();
    return () => resized.disconnect();
  }, [at, panes]);

  return (
    <div className="mobile-nav-bar" data-behind-sheets data-overflow={edges.overflows || undefined}>
      {edges.overflows && (
        <IconButton
          icon="left"
          className="mobile-nav-step"
          label={prev ? `Previous view: ${prev.label}` : 'Previous view'}
          disabled={!prev}
          onClick={() => prev && onChoose(prev.value)}
        />
      )}
      <nav
        ref={place}
        className="mobile-nav"
        aria-label="Views"
        data-more-before={edges.before || undefined}
        data-more-after={edges.after || undefined}
      >
        <Chooser<Pane | ''> label="Views" size="large" options={panes} value={pane ?? ''} onChange={(chosen) => chosen && onChoose(chosen)} />
      </nav>
      {edges.overflows && (
        <IconButton
          icon="right"
          className="mobile-nav-step"
          label={next ? `Next view: ${next.label}` : 'Next view'}
          disabled={!next}
          onClick={() => next && onChoose(next.value)}
        />
      )}
    </div>
  );
}
