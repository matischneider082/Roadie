import { isWithoutInputs } from '../../core/jam';
import { useJam, useLink } from '../../core/react';
import { Lamp } from '../controls';
import { guitarStatus, missing } from './guitarStatus';
import { sheet } from './state';
import { useStatus } from './useStatus';

/**
 * Is the player's own instrument there: a lamp and its name, or the word for what is missing. A tap opens its settings. Over
 * an instrument that can be tapped there is room for a whole sentence; see play/InstrumentState.tsx.
 */
export function GuitarState() {
  const link = useLink();
  const mode = useStatus((status) => (status.modeKnown ? status.mode : 'unknown'));
  const jam = useJam();
  const isOpen = sheet.use() === 'guitar';
  const { text, kind } = guitarStatus(link, mode === 'unknown' ? null : mode);
  const words = missing(link);
  const sentence = words ? words.join('') : text;
  // Whoever only listens plays nothing here, so nothing is missing either, and without inputs there is nothing to open.
  if (jam?.rights === 'listen' || isWithoutInputs(jam)) return null;
  return (
    <button
      type="button"
      className="guitar-state guitar-button"
      data-kind={kind}
      aria-expanded={isOpen}
      aria-label={`${words ? sentence : `${text}.`} MIDI settings.`}
      onClick={() => sheet.set(isOpen ? null : 'guitar')}
    >
      <Lamp on={kind === 'ok'} />
      {/* Its lamp says that it is ready. */}
      <span>{words?.[0] ?? text.replace(/ is ready$/, '')}</span>
    </button>
  );
}
