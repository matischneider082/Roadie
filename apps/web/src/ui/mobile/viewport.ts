/** Viewport classification and reactive media-query hooks for phone and tablet layouts. */
import { useCallback, useSyncExternalStore } from 'react';

// A single query covers narrow screens and short landscape windows.
const PHONE_QUERY = '(max-width: 799px), (max-height: 559px)';
const phoneList = globalThis.matchMedia?.(PHONE_QUERY) ?? null;

/**
 * A phone on which Arrange gives the 72 px of the neck strip to the names of the sections. Without any it keeps the
 * strip down to 796 px, see NeckStrip.tsx.
 */
export const SHORT_PHONE_QUERY = '(max-width: 799px) and (max-height: 867px)';

/** Classifies a width/height pair identically to PHONE_QUERY for deterministic layout tests. */
export function isPhoneViewport(width: number, height: number): boolean {
  return width <= 799 || height <= 559;
}

/** Classifies a width/height pair as tablet-narrow (between phone and desktop 1180). */
export function isTabletViewport(width: number, height: number): boolean {
  return !isPhoneViewport(width, height) && width <= 1179;
}

/** Follow a media query. Outside a browser there is none, and it does not match. */
export function useMediaQuery(query: MediaQueryList | null): boolean {
  // Share a stable subscription so rerenders do not reattach the listener.
  const subscribe = useCallback(
    (onChange: () => void) => {
      query?.addEventListener('change', onChange);
      return () => query?.removeEventListener('change', onChange);
    },
    [query],
  );
  return useSyncExternalStore(subscribe, () => query?.matches ?? false, () => false);
}

/** Return the phone layout on short or narrow screens, defaulting to desktop outside a browser. */
export function useIsPhone(): boolean {
  return useMediaQuery(phoneList);
}
