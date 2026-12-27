/** What the phone layout remembers: which pedal shows the sound, the "Controls" sheet, and the headers of Arrange. */
import { createStore } from '../store';

/** The Play view is three pedals on a phone; the pedalboard is a fourth, see `playShows`. */
export type PhonePart = 'sounds' | 'play' | 'sliders';
export const phonePart = createStore<PhonePart>('play');

/** Whether the "Controls" sheet is open. */
export const mobileMoreOpen = createStore(false);

/** Whether Arrange track headers are collapsed into a slim arm/mute rail on phones. */
export const arrangeSideCollapsed = createStore(false);

/** Dismisses transient mobile overlays when switching views or opening a full sheet. */
export function closeMobileOverlays(): void {
  mobileMoreOpen.set(false);
}
