import { isWithoutInputs } from '../../core/jam';
import { useJam, useLink } from '../../core/react';
import type { MidiLink } from '../../core/studio';
import { Lamp } from '../controls';
import { guitarStatus } from './guitarStatus';
import { sheet } from './state';
import { useStatus } from './useStatus';

/** What stands between the player and the guitar, when something does. */
const WITHOUT_GUITAR: Record<MidiLink['state'], string> = {
  connected: '',
  none: 'No guitar yet. Plug in the USB-C cable, or tap the neck to play.',
  askPermission: 'No guitar yet. Plug in the USB-C cable, or tap the neck to play.',
  busy: 'Another program is using your guitar. You can still tap the neck to play.',
  denied: 'The browser is blocking your guitar. You can still tap the neck to play.',
  unsupported: 'This browser cannot use your guitar. You can still tap the neck to play.',
};
/** On a plain http address, such as the "Same Wi-Fi" link, no browser could. */
const NOT_ON_THIS_LINK = 'No guitar on this link. Tap the neck to play.';

const withoutGuitar = (state: MidiLink['state']): string =>
  state === 'unsupported' && globalThis.isSecureContext === false ? NOT_ON_THIS_LINK : WITHOUT_GUITAR[state];

interface GuitarStateProps {
  /** Beside a neck that can be tapped there is room for a whole sentence, and it can say so. */
  inFull?: boolean;
}

/** Is the guitar there: a lamp and "Jamstik, mode III", or what helps. A tap opens the guitar sheet. */
export function GuitarState({ inFull }: GuitarStateProps) {
  const link = useLink();
  const mode = useStatus((status) => (status.modeKnown ? status.mode : 'unknown'));
  const jam = useJam();
  const isOpen = sheet.use() === 'guitar';
  const { text, kind } = guitarStatus(link, mode === 'unknown' ? null : mode);
  const words = (inFull && withoutGuitar(link.state)) || text;
  // Whoever only listens plays nothing here, so nothing is missing either.
  if (jam?.rights === 'listen') return null;
  // There is nothing to open.
  if (isWithoutInputs(jam)) return inFull ? <p className="guitar-state">{words}</p> : null;
  return (
    <button
      type="button"
      className="guitar-state guitar-button"
      data-kind={kind}
      aria-expanded={isOpen}
      aria-label={`${text}. Guitar settings.`}
      onClick={() => sheet.set(isOpen ? null : 'guitar')}
    >
      <Lamp on={kind === 'ok'} />
      <span>{words}</span>
    </button>
  );
}
