import { useEffect, useRef, useState, type CSSProperties, type PointerEvent as ReactPointerEvent, type RefObject } from 'react';
import { Button, Menu, type MenuItem, type SidePanelProps } from '../controls';
import { clampAgentRect, detectDockSnap, setAgentPlacement, workspace, type AgentRect } from '../frame/workspace';
import { useIsPhone } from '../mobile/viewport';

/** To the edges of the view it floats over. */
const GAP = 28;
/** So far it has to be pushed towards an edge to stay there. To lie near one is not enough. */
const PUSHED = 12;
/** A hand is never quite still. */
const STILL = 4;

const SIZES = [
  ['Small', { width: 360, height: 420 }],
  ['Medium', { width: 420, height: 560 }],
  ['Large', { width: 560, height: 760 }],
] as const;
const CORNERS = [
  ['Upper left', 'top', 'left'],
  ['Upper right', 'top', 'right'],
  ['Lower left', 'bottom', 'left'],
  ['Lower right', 'bottom', 'right'],
] as const;
type Corner = (typeof CORNERS)[number];
type Size = Pick<AgentRect, 'width' | 'height'>;

const windowSize = () => ({ width: innerWidth, height: innerHeight });

/** In a corner of the view, clear of the bars. */
function placeIn(view: DOMRect, [, y, x]: Corner, { width, height }: Size): AgentRect {
  const size = { width, height: Math.min(height, view.height - 2 * GAP) };
  return clampAgentRect(
    {
      ...size,
      x: x === 'left' ? view.left + GAP : view.right - GAP - size.width,
      y: y === 'top' ? view.top + GAP : view.bottom - GAP - size.height,
    },
    windowSize(),
  );
}

/** The way a pointer has come since it went down. */
type Way = [dx: number, dy: number];

/** Follows the pointer that went down for as long as it is held. `onEnd` gets no way when it was lost, not put down. */
function follow(event: ReactPointerEvent<HTMLElement>, onMove: (...way: Way) => void, onEnd: (way?: Way) => void): void {
  // React empties `currentTarget` once the handler is over.
  const { currentTarget: element, pointerId, clientX, clientY } = event;
  const listening = new AbortController();
  const { signal } = listening;
  const react = (then: (...way: Way) => void) => (now: PointerEvent) => {
    if (now.pointerId === pointerId) then(now.clientX - clientX, now.clientY - clientY);
  };
  const lost = react(() => {
    listening.abort();
    onEnd();
  });
  const put = react((...way) => {
    listening.abort();
    onEnd(way);
  });
  element.addEventListener('pointermove', react(onMove), { signal });
  element.addEventListener('pointerup', put, { signal });
  element.addEventListener('pointercancel', lost, { signal });
  element.addEventListener('lostpointercapture', lost, { signal });
  element.setPointerCapture(pointerId);
}

type Place = Pick<SidePanelProps, 'headerProps' | 'afterChildren'> & {
  className: string;
  style: CSSProperties | undefined;
  /** Null on a phone, where the panel is the whole screen. */
  button: React.ReactNode;
};

/**
 * Where the panel is: at a side of the view, or floating over it, where it can be dragged by its title and sized by its
 * lower right corner. That corner has a menu as well, for whoever cannot drag.
 */
export function usePlace(panel: RefObject<HTMLElement | null>): Place {
  const { agentMode, agentRect } = workspace.use();
  const isPhone = useIsPhone();
  const isFloating = !isPhone && agentMode === 'floating';
  const [edge, setEdge] = useState<'left' | 'right' | null>(null);
  const [bounds, setBounds] = useState(windowSize);
  const [isMenuOpen, setMenuOpen] = useState(false);
  const grip = useRef<HTMLButtonElement>(null);
  const wasDragged = useRef(false);
  useEffect(() => {
    if (!isFloating) return;
    const onResize = () => setBounds(windowSize());
    window.addEventListener('resize', onResize);
    return () => window.removeEventListener('resize', onResize);
  }, [isFloating]);

  const view = () => panel.current?.parentElement?.getBoundingClientRect() ?? new DOMRect(0, 0, innerWidth, innerHeight);
  const float = (rect: AgentRect) => setAgentPlacement('floating', clampAgentRect(rect, windowSize()));
  const usual = () => placeIn(view(), CORNERS[3], SIZES[1][1]);
  const rect = isFloating ? clampAgentRect(agentRect ?? usual(), bounds) : null;

  const onHeaderDown = (event: ReactPointerEvent<HTMLElement>) => {
    if (!rect || event.button !== 0 || (event.target as HTMLElement).closest('button')) return;
    const moved = (dx: number, dy: number) => clampAgentRect({ ...rect, x: rect.x + dx, y: rect.y + dy }, windowSize());
    const edgeAt = (dx: number, dy: number) => {
      const near = detectDockSnap(moved(dx, dy), windowSize());
      return near && (near === 'left' ? -dx : dx) >= PUSHED ? near : null;
    };
    follow(
      event,
      (dx, dy) => {
        setEdge(edgeAt(dx, dy));
        float(moved(dx, dy));
      },
      (way) => {
        setEdge(null);
        const side = way && edgeAt(...way);
        // The place is kept for the next time it floats.
        if (side) setAgentPlacement('docked', moved(...way), side === 'left');
      },
    );
  };
  const onGripDown = (event: ReactPointerEvent<HTMLElement>) => {
    wasDragged.current = false;
    if (!rect || event.button !== 0) return;
    follow(
      event,
      (dx, dy) => {
        wasDragged.current ||= Math.hypot(dx, dy) > STILL;
        if (wasDragged.current) float({ ...rect, width: rect.width + dx, height: rect.height + dy });
      },
      () => {},
    );
  };

  const items: MenuItem[] = [
    ...CORNERS.map((corner) => ({ group: 'Place', label: corner[0], onSelect: () => float(placeIn(view(), corner, rect!)) })),
    ...SIZES.map(([label, size]) => ({ group: 'Size', label, onSelect: () => float({ ...rect!, ...size }) })),
  ];
  return {
    className: [isFloating && 'ask-panel-floating', edge && `ask-snap-${edge}`].filter(Boolean).join(' '),
    style: rect ? { left: rect.x, top: rect.y, width: rect.width, height: rect.height } : undefined,
    headerProps: isFloating ? { onPointerDown: onHeaderDown, title: 'Drag to move. Push it against a side to dock it there' } : undefined,
    button: isPhone ? null : (
      <Button
        className="ask-float-toggle"
        aria-label={isFloating ? 'Dock Roadie to side' : 'Float Roadie'}
        title={isFloating ? 'Dock Roadie to side' : 'Float and drag Roadie anywhere'}
        onClick={() => (isFloating ? setAgentPlacement('docked', rect) : float(agentRect ?? usual()))}
      >
        {isFloating ? 'Dock' : 'Float'}
      </Button>
    ),
    afterChildren: isFloating && (
      <>
        <button
          ref={grip}
          type="button"
          className="ask-resize-grip"
          aria-label="Size and place"
          title="Drag to resize. Tap for sizes and places"
          aria-haspopup="menu"
          aria-expanded={isMenuOpen}
          onPointerDown={onGripDown}
          onClick={() => !wasDragged.current && setMenuOpen(!isMenuOpen)}
        />
        {isMenuOpen && <Menu label="Size and place" anchor={grip} items={items} onClose={() => setMenuOpen(false)} />}
      </>
    ),
  };
}
