/** What the phone layout remembers: which pedal shows the sound, the menu, and the headers of Arrange. */
import { createSavedStore, createStore } from '../store';

/** The Play view is three pedals on a phone; the pedalboard is a fourth, see `playShows`. */
export type PhonePart = 'sounds' | 'play' | 'sliders';
export const phonePart = createSavedStore<PhonePart>('roadie.phone-part', ['sounds', 'play', 'sliders'], 'play');

/** Whether the menu is open. */
export const mobileMoreOpen = createStore(false);

/** Whether Arrange track headers are collapsed into a slim arm/mute rail on phones. */
export const arrangeSideCollapsed = createStore(false);

/** Dismisses transient mobile overlays when switching views or opening a full sheet. */
export function closeMobileOverlays(): void {
  mobileMoreOpen.set(false);
}
