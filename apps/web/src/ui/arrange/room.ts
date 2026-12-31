/**
 * How much the foot of Arrange has room for. It goes by the view and not by the window, because the panel of Roadie
 * takes a part of that. `data-room` tells the styles the same.
 */
import { createContext, use, useLayoutEffect, useState, type RefObject } from 'react';

/**
 * `wide`: words beside their icons, and adding things is always there. `compact`: an icon over its word. `narrow`, an
 * upright phone: what is selected stands above its actions. `tiny`: too little for seven actions of 48 px side by side.
 */
export type Room = 'wide' | 'compact' | 'narrow' | 'tiny';
const FROM_WIDE_TO_TINY: readonly Room[] = ['wide', 'compact', 'narrow', 'tiny'];

/** From this width of the window on the words are larger, as in tokens.css, and all actions together need more. */
const LARGE = 1400;
const WIDE = { usual: 1178, large: 1382 };
/** A pedal on a phone is 16 px narrower than the window, so these are windows of 600 and 375 px. */
const COMPACT = 584;
const NARROW = 359;
/** A lower window is a phone on its side, see viewport.ts. It has no height for a second line, so it makes do with less. */
const LOW = 560;
const COMPACT_IF_LOW = 540;
/** The windows of a phone in which the view is `narrow`, for whoever has to know it without being in it. */
export const NARROW_QUERY = `(max-width: ${COMPACT_IF_LOW + 15}px), (max-width: ${COMPACT + 15}px) and (min-height: ${LOW}px)`;

export function roomOf(view: number, [width, height]: [width: number, height: number]): Room {
  const isLow = height < LOW;
  if (view < NARROW) return 'tiny';
  if (view < (isLow ? COMPACT_IF_LOW : COMPACT)) return 'narrow';
  return isLow || view < (width < LARGE ? WIDE.usual : WIDE.large) ? 'compact' : 'wide';
}

const RoomContext = createContext<Room>('wide');
export const RoomProvider = RoomContext;
/** Whether there is this little room, or less. */
const useAtMost = (room: Room): boolean => FROM_WIDE_TO_TINY.indexOf(use(RoomContext)) >= FROM_WIDE_TO_TINY.indexOf(room);
export const useIsCompact = (): boolean => useAtMost('compact');
export const useIsNarrow = (): boolean => useAtMost('narrow');
export const useIsTiny = (): boolean => useAtMost('tiny');

/** For `data-room`: every one it is at most, so that the styles of a small one can build on those of a larger one. */
export const roomWords = (room: Room): string => FROM_WIDE_TO_TINY.slice(1, FROM_WIDE_TO_TINY.indexOf(room) + 1).join(' ');

export function useRoom(view: RefObject<HTMLElement | null>): Room {
  const [room, setRoom] = useState<Room>('wide');
  useLayoutEffect(() => {
    const element = view.current!;
    const measure = () => {
      if (element.clientWidth > 0) setRoom(roomOf(element.clientWidth, [innerWidth, innerHeight]));
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    window.addEventListener('resize', measure);
    return () => {
      observer.disconnect();
      window.removeEventListener('resize', measure);
    };
  }, [view]);
  return room;
}
