import { useEffect } from 'react';
import { isSilent, isWithoutInputs, type Jam } from '../../core/jam';
import { useLink, useStudio, useView } from '../../core/react';
import { DarkScreen } from '../controller/DarkScreen';
import { Button, Lamp } from '../controls';
import { Boundary } from '../frame/Boundary';
import { guitarStatus, missing } from '../frame/guitarStatus';
import { HelpSheet } from '../frame/HelpSheet';
import { Master } from '../frame/Master';
import { Notice } from '../frame/Notice';
import { RecordOverlay } from '../frame/RecordOverlay';
import { sheet } from '../frame/state';
import { Transport } from '../frame/Transport';
import { useStatus } from '../frame/useStatus';
import { GuitarSheet } from '../guitar/GuitarSheet';
import { Surface } from '../play/Surface';
import './jam.css';
import { LeaveButton } from './LeaveButton';
import { Listening } from './Listening';
import { OwnSound } from './OwnSound';
import { People } from './People';
import { SongNow } from './SongNow';

/**
 * The whole app on a phone, for a guest: the people around them, what the song does, their sound and an instrument. What
 * needs more room than a phone has is left to larger screens.
 */
export function Pocket({ jam }: { jam: Jam }) {
  const own = jam.me?.track ?? null;
  const track = useView((view) => view.project.tracks.find(({ id }) => id === own));
  const recording = useStatus((status) => status.state === 'recording');
  const open = sheet.use();
  const studio = useStudio();
  const tuning = useView((view) => view.tuner);
  // It would silence the instrument, and nobody would see why. A pedal opens it, or the window was larger a moment ago.
  useEffect(() => {
    if (tuning) studio.closeTuner();
  }, [studio, tuning]);
  return (
    <>
      <main className="pocket" data-behind-sheets data-recording={recording || undefined}>
        <People jam={jam} />
        <LeaveButton jam={jam} />
        <SongNow jam={jam} />
        {jam.granted.transport && <Transport />}
        {jam.rights === 'listen' ? (
          <Listening jam={jam}>
            {!isSilent(jam) && (
              <div className="pocket-volume">
                <span aria-hidden="true">Volume</span>
                <Master label="Volume" />
              </div>
            )}
          </Listening>
        ) : (
          <>
            {track && <OwnSound key={track.id} track={track} />}
            {!isWithoutInputs(jam) && <Midi />}
            <Surface hasLessons={false} />
          </>
        )}
        <RecordOverlay overNeck={false} />
        <DarkScreen />
      </main>
      <Notice beside={open} />
      {open === 'guitar' && (
        <Boundary fallback={null}>
          <GuitarSheet hasTuner={false} onClose={() => sheet.set(null)} />
        </Boundary>
      )}
      {open === 'help' && <HelpSheet onClose={() => sheet.set(null)} />}
    </>
  );
}

/** Whether a controller has been found, in the line over the neck. A phone has no room there for a sentence. */
function Midi() {
  const link = useLink();
  const mode = useStatus((status) => (status.modeKnown ? status.mode : 'unknown'));
  const { text, kind } = guitarStatus(link, mode === 'unknown' ? null : mode);
  const words = missing(link)?.join('') ?? `${text}.`;
  return (
    <Button
      className="pocket-midi"
      picture={<Lamp on={kind === 'ok'} />}
      aria-label={`${words} MIDI settings.`}
      aria-haspopup="dialog"
      title={words}
      onClick={() => sheet.set('guitar')}
    >
      MIDI
    </Button>
  );
}
