import type { GuitarMode } from '../../core/model';
import type { MidiLink } from '../../core/studio';

export const SWITCH_NAMES: Record<GuitarMode, string> = { single: 'I', multi: 'II', mpe: 'III' };

export interface GuitarStatus {
  text: string;
  /** `todo` needs the player to do something. */
  kind: 'ok' | 'idle' | 'todo';
}

/** The guitar in a few words, for the top bar. `mode` is null until the guitar has shown it. */
export function guitarStatus(link: MidiLink, mode: GuitarMode | null): GuitarStatus {
  switch (link.state) {
    case 'connected':
      if (!link.isJamstik) return { text: link.name ?? 'Connected', kind: 'ok' };
      return { text: mode ? `Jamstik, mode ${SWITCH_NAMES[mode]}` : 'Jamstik is ready', kind: 'ok' };
    case 'busy':
      return { text: link.isJamstik ? 'Jamstik is busy' : 'Guitar is busy', kind: 'todo' };
    case 'none':
      return { text: 'Plug in your guitar', kind: 'idle' };
    case 'askPermission':
      return { text: 'Allow your guitar', kind: 'todo' };
    case 'denied':
      return { text: 'Guitar is blocked', kind: 'todo' };
    case 'unsupported':
      // A plain http page has no way to a guitar, not even in Chrome.
      return globalThis.isSecureContext === false
        ? { text: 'No guitar on this page', kind: 'idle' }
        : { text: 'Guitar needs Chrome', kind: 'todo' };
  }
}
