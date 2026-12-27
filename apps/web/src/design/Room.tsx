import type { ReactNode, Ref } from 'react';

interface RoomProps {
  /** `stage` is slate and `paper` ivory, whatever the reader prefers. Otherwise it is as the page around it. */
  on?: 'stage' | 'paper';
  className?: string;
  ref?: Ref<HTMLDivElement>;
  children: ReactNode;
}

/**
 * Whatever uses Astryx or the gear kit stands in one of these. It is what Astryx's own `<Theme>` draws, without what
 * that does to the rest of the page: a root `<Theme>` also marks `<html>`, and every bare heading and paragraph of the
 * app would then take the sizes of the theme.
 */
export function Room({ on, className, ref, children }: RoomProps) {
  return (
    <div ref={ref} className={['room', className].filter(Boolean).join(' ')} data-astryx-theme="roadie" data-theme={on && (on === 'stage' ? 'dark' : 'light')}>
      {children}
    </div>
  );
}
