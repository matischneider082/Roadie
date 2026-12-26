/** Reactive mobile-only UI state for play tabs, expandable touch surface, More sheet, and Arrange headers. */
import { createStore } from '../store';

/** Active upper panel on phone Play view: browse sound shelves or drag the six sliders. */
export type MobilePlayTab = 'sounds' | 'sliders';
export const mobilePlayTab = createStore<MobilePlayTab>('sounds');

/** Whether the phone playable Neck / Keys surface is expanded over the upper browse area. */
export const surfaceExpanded = createStore(false);

/** Whether the compact mobile "More" controls bottom sheet is open. */
export const mobileMoreOpen = createStore(false);

/** Whether Arrange track headers are collapsed into a slim arm/mute rail on phones. */
export const arrangeSideCollapsed = createStore(false);

/** Dismisses transient mobile overlays when switching views or opening a full sheet. */
export function closeMobileOverlays(): void {
  mobileMoreOpen.set(false);
}
