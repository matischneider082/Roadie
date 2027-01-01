import { isWithoutInputs } from '../../core/jam';
import { useJam, useLink } from '../../core/react';
import type { MidiLink } from '../../core/studio';
import { Lamp } from '../controls';
import { guitarStatus } from '../frame/guitarStatus';
import { sheet } from '../frame/state';
import { useStatus } from '../frame/useStatus';

type Words = readonly [word: string, rest: string];

/** What stands between the player and their own instrument: a word for where there is little room, and how it goes on. */
const MISSING: Record<Exclude<MidiLink['state'], 'connected'>, Words> = {
  none: ['No MIDI', ' controller yet. Plug one in, or tap below.'],
  askPermission: ['Allow MIDI', ' to play from your own instrument.'],
  busy: ['MIDI is busy', ' in another program. Close it there.'],
  denied: ['MIDI is blocked', ' by the browser. Allow it.'],
  unsupported: ['No MIDI', ' in this browser. Use Chrome or Edge.'],
};
/** On a plain http address no browser could. */
const NOT_ON_THIS_PAGE: Words = ['No MIDI', ' on this page. Tap below to play.'];

/** Whether the player's own instrument is there: a lamp and its name, or what helps. A tap opens its settings. */
export function InstrumentState({ shown }: { shown: 'neck' | 'keys' | 'learn' }) {
  const link = useLink();
  const mode = useStatus((status) => (status.modeKnown ? status.mode : 'unknown'));
  const jam = useJam();
  const isOpen = sheet.use() === 'guitar';
  if (isWithoutInputs(jam)) {
    // There is nothing to open.
    return (
      <p className="instrument-state guitar-state">
        <span className="in-full">No guitar on this link. Tap the {shown === 'keys' ? 'keys' : 'neck'} to play.</span>
      </p>
    );
  }
  const { text, kind } = guitarStatus(link, mode === 'unknown' ? null : mode);
  const missing = link.state === 'connected' ? null
    : link.state === 'unsupported' && globalThis.isSecureContext === false ? NOT_ON_THIS_PAGE : MISSING[link.state];
  const inFull = missing ? missing.join('') : text;
  return (
    <div className="instrument-state">
      <button
        type="button"
        className="guitar-state guitar-button"
        data-kind={kind}
        aria-expanded={isOpen}
        aria-label={`${missing ? inFull : `${inFull}.`} MIDI settings.`}
        onClick={() => sheet.set(isOpen ? null : 'guitar')}
      >
        <Lamp on={kind === 'ok'} />
        <span className="in-full">{inFull}</span>
        <span className="in-short">{missing?.[0] ?? 'MIDI'}</span>
        <span className="in-a-word">MIDI</span>
      </button>
    </div>
  );
}
