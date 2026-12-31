/** Viewport classification and reactive media-query hooks for phone and tablet layouts. */
import { useCallback, useSyncExternalStore } from 'react';

/** Match the phone layout in CSS, including wide windows that are too short for two rows. */
const PHONE_QUERY = '(max-width: 799px), (max-height: 559px)';

/**
 * A phone on which Arrange gives the 72 px of the neck strip to the names of the sections. Without any it keeps the
 * strip down to 796 px, see NeckStrip.tsx.
 */
export const SHORT_PHONE_QUERY = '(max-width: 799px) and (max-height: 867px)';

/** Share one media query across components and allow tests to run without a browser. */
const phoneList = typeof globalThis.matchMedia === 'function' ? globalThis.matchMedia(PHONE_QUERY) : null;

/** Classifies a width/height pair identically to PHONE_QUERY for deterministic layout tests. */
export function isPhoneViewport(width: number, height: number): boolean {
  return width <= 799 || height <= 559;
}

/** Classifies a width/height pair as tablet-narrow (between phone and desktop 1180). */
export function isTabletViewport(width: number, height: number): boolean {
  return !isPhoneViewport(width, height) && width <= 1179;
}

/** Subscribes React components to a MediaQueryList safely across browser and Node test environments. */
export function useMediaQuery(query: MediaQueryList | null): boolean {
  const subscribe = useCallback(
    (onChange: () => void) => {
      if (!query) return () => {};
      query.addEventListener('change', onChange);
      return () => query.removeEventListener('change', onChange);
    },
    [query],
  );
  return useSyncExternalStore(subscribe, () => query?.matches ?? false, () => false);
}

/** Returns true when the viewport is a portrait phone or short landscape phone. */
export function useIsPhone(): boolean {
  return useMediaQuery(phoneList);
}
