/** Viewport classification and reactive media-query hooks for phone and tablet layouts. */
import { useSyncExternalStore } from 'react';

/** Media queries aligned with desktop (1180+), tablet (800..1179), and phone (<800 or landscape <560 high). */
export const PHONE_QUERY = '(max-width: 799px), (max-height: 559px)';
export const LANDSCAPE_PHONE_QUERY = '(max-height: 559px) and (orientation: landscape)';
export const TABLET_QUERY = '(max-width: 1179px)';

/**
 * A phone on which Arrange gives the 72 px of the neck strip to the names of the sections. Without any it keeps the
 * strip down to 796 px, see NeckStrip.tsx.
 */
export const SHORT_PHONE_QUERY = '(max-width: 799px) and (max-height: 867px)';

/** Cached MediaQueryList instances when running inside a browser environment. */
const phoneList = typeof globalThis.matchMedia === 'function' ? globalThis.matchMedia(PHONE_QUERY) : null;
const landscapePhoneList = typeof globalThis.matchMedia === 'function' ? globalThis.matchMedia(LANDSCAPE_PHONE_QUERY) : null;

/** Classifies a width/height pair identically to PHONE_QUERY for deterministic layout tests. */
export function isPhoneViewport(width: number, height: number): boolean {
  return width <= 799 || height <= 559;
}

/** Classifies a width/height pair as tablet-narrow (between phone and desktop 1180). */
export function isTabletViewport(width: number, height: number): boolean {
  return !isPhoneViewport(width, height) && width <= 1179;
}

// Share a stable subscription so rerenders do not reattach the listener.
function subscribe(onChange: () => void) {
  phoneList?.addEventListener('change', onChange);
  return () => phoneList?.removeEventListener('change', onChange);
}

/** Return the phone layout on short or narrow screens, defaulting to desktop outside a browser. */
export function useIsPhone(): boolean {
  return useSyncExternalStore(subscribe, () => phoneList?.matches ?? false, () => false);
}
