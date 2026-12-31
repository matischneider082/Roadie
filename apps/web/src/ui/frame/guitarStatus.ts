import type { GuitarMode } from '../../core/model';
import type { MidiLink } from '../../core/studio';

/** Roman numeral labels for single-channel, multi-channel, and MPE MIDI modes. */
export const SWITCH_NAMES: Record<GuitarMode, string> = { single: 'I', multi: 'II', mpe: 'III' };

export interface GuitarStatus {
  text: string;
  /** `todo` needs the player to do something. */
  kind: 'ok' | 'idle' | 'todo';
}

/** For whoever gives no reason: a plain http page has no Web MIDI access, even in Chrome. */
const lacking = ({ reason }: MidiLink) => reason ?? (globalThis.isSecureContext === false ? 'page' : 'browser');

/** Formats MIDI controller connection state (keyboard or MIDI guitar) into concise status copy, for its sheet and the menu. */
export function guitarStatus(link: MidiLink, mode: GuitarMode | null): GuitarStatus {
  const name = link.name ?? 'MIDI controller';
  switch (link.state) {
    case 'connected':
      return { text: link.isJamstik && mode ? `${name}, mode ${SWITCH_NAMES[mode]}` : `${name} is ready`, kind: 'ok' };
    case 'busy':
      return { text: `${name} is busy`, kind: 'todo' };
    case 'none':
      return { text: 'Plug in a MIDI controller', kind: 'idle' };
    case 'askPermission':
      return { text: 'Allow MIDI controller', kind: 'todo' };
    case 'denied':
      if (link.reason === 'unanswered') return { text: 'MIDI is not allowed yet', kind: 'todo' };
      if (link.reason === 'failed') return { text: 'MIDI did not start', kind: 'todo' };
      return { text: 'MIDI controller is blocked', kind: 'todo' };
    case 'unsupported':
      switch (lacking(link)) {
        case 'device':
          return { text: 'No MIDI on iPhone and iPad', kind: 'idle' };
        case 'page':
          return { text: 'No MIDI on this page', kind: 'idle' };
        default:
          return { text: 'MIDI needs Chrome or Edge', kind: 'todo' };
      }
  }
}

/** The word that counts, for a line with other words, and how the sentence goes on where there is room for it. */
type Words = readonly [word: string, rest: string];

const MISSING: Record<Exclude<MidiLink['state'], 'connected' | 'denied' | 'unsupported'> | NonNullable<MidiLink['reason']>, Words> = {
  none: ['No MIDI', ' controller yet. Plug one in, or tap below.'],
  askPermission: ['Allow MIDI', ' when the browser asks, to play your own instrument.'],
  busy: ['MIDI is busy', ' in another program. Close it there.'],
  blocked: ['MIDI is blocked', ' by the browser. Allow it.'],
  unanswered: ['Allow MIDI', ' to play your own instrument.'],
  failed: ['MIDI did not start', '. Open the browser again.'],
  device: ['No MIDI', ' on iPhone and iPad. Tap below to play.'],
  page: ['No MIDI', ' on this page. Tap below to play.'],
  browser: ['No MIDI', ' in this browser. Use Chrome or Edge.'],
};

/** What stands between the player and their own instrument, and what helps. Null when nothing does. */
export function missing(link: MidiLink): Words | null {
  switch (link.state) {
    case 'connected':
      return null;
    case 'denied':
      return MISSING[link.reason ?? 'blocked'];
    case 'unsupported':
      return MISSING[lacking(link)];
    default:
      return MISSING[link.state];
  }
}
