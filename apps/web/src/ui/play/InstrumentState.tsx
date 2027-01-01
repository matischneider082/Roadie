import { isWithoutInputs } from '../../core/jam';
import { useJam, useLink } from '../../core/react';
import { Lamp } from '../controls';
import { guitarStatus, missing } from '../frame/guitarStatus';
import { sheet } from '../frame/state';
import { useStatus } from '../frame/useStatus';

/**
 * Whether the player's own instrument is there: a lamp and its name, or what helps, as a sentence, in a few words or in one.
 * A tap opens its settings.
 */
export function InstrumentState() {
  const link = useLink();
  const mode = useStatus((status) => (status.modeKnown ? status.mode : 'unknown'));
  const jam = useJam();
  const isOpen = sheet.use() === 'guitar';
  const { text, kind } = guitarStatus(link, mode === 'unknown' ? null : mode);
  const words = missing(link);
  const sentence = words ? words.join('') : text;
  // Whoever only listens plays nothing here, so nothing is missing either.
  if (jam?.rights === 'listen') return null;
  if (isWithoutInputs(jam)) {
    // There is nothing to open.
    return (
      <p className="instrument-state guitar-state">
        <span className="in-full">{sentence}</span>
      </p>
    );
  }
  return (
    <div className="instrument-state">
      <button
        type="button"
        className="guitar-state guitar-button"
        data-kind={kind}
        aria-expanded={isOpen}
        aria-label={`${words ? sentence : `${text}.`} MIDI settings.`}
        onClick={() => sheet.set(isOpen ? null : 'guitar')}
      >
        <Lamp on={kind === 'ok'} />
        <span className="in-full">{sentence}</span>
        <span className="in-short">{words?.[0] ?? 'MIDI'}</span>
        <span className="in-a-word">MIDI</span>
      </button>
    </div>
  );
}
