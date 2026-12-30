/** Viewport classification and reactive media-query hooks for phone and tablet layouts. */
import { useSyncExternalStore } from 'react';

// A single query covers narrow screens and short landscape windows.
const PHONE_QUERY = '(max-width: 799px), (max-height: 559px)';
const phoneList = globalThis.matchMedia?.(PHONE_QUERY);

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
