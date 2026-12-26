import type { GuitarMode } from '../../core/model';
import type { MidiLink } from '../../core/studio';

/** Roman numeral labels for single-channel, multi-channel, and MPE MIDI modes. */
export const SWITCH_NAMES: Record<GuitarMode, string> = { single: 'I', multi: 'II', mpe: 'III' };

export interface GuitarStatus {
  text: string;
  /** `todo` needs the player to do something. */
  kind: 'ok' | 'idle' | 'todo';
}

/** Formats MIDI controller connection state (keyboard or MIDI guitar) into concise status-bar copy. */
export function guitarStatus(link: MidiLink, mode: GuitarMode | null): GuitarStatus {
  switch (link.state) {
    case 'connected': {
      const label = link.name ?? 'MIDI controller';
      if (!link.isJamstik) return { text: link.name ?? 'MIDI controller ready', kind: 'ok' };
      return { text: mode ? `${label}, mode ${SWITCH_NAMES[mode]}` : `${label} is ready`, kind: 'ok' };
    }
    case 'busy':
      return { text: link.name ? `${link.name} is busy` : 'MIDI controller is busy', kind: 'todo' };
    case 'none':
      return { text: 'Plug in a MIDI controller', kind: 'idle' };
    case 'askPermission':
      return { text: 'Allow MIDI controller', kind: 'todo' };
    case 'denied':
      return { text: 'MIDI controller is blocked', kind: 'todo' };
    case 'unsupported':
      // A plain http page has no Web MIDI access, even in Chrome.
      return globalThis.isSecureContext === false
        ? { text: 'No MIDI on this page', kind: 'idle' }
        : { text: 'MIDI needs Chrome', kind: 'todo' };
  }
}
