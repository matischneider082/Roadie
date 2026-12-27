/** Bottom sheet holding secondary transport, tempo, toggles, volume, guitar, AI, and session controls on phones. */
import { useEffect, useRef, useState } from 'react';
import { isSilent, isWithoutInputs } from '../../core/jam';
import { useJam, useLink, useStudio, useView } from '../../core/react';
import { Button, Chooser, Fader, IconButton, Row, Sheet, Switch, useDraft, useRepeat } from '../controls';
import { ExtraSwitches } from '../extras/ExtraSwitches';
import { guitarStatus } from '../frame/guitarStatus';
import { Master } from '../frame/Master';
import { controllerOpen, goAsk, openShowroom, recordMode, sheet, showView, toggleController, toggleTuner } from '../frame/state';
import { formatTempo, parseTempo, TapTempo } from '../frame/tapTempo';
import { useStatus } from '../frame/useStatus';
import { GET_APP } from '../jam/links';
import { askPanel } from '../store';

/** Time signatures matching desktop TempoEditor choices. */
const TIME_SIGS = ['2/4', '3/4', '4/4', '5/4', '6/8', '7/8', '9/8', '12/8'].map((name) => ({ value: name, label: name }));

/** Recording start choices exposed directly in the mobile controls sheet. */
const RECORD_STARTS = [
  { value: '1', label: '1-bar count-in' },
  { value: '2', label: '2-bar count-in' },
  { value: 'firstNote', label: 'When I play' },
  { value: '0', label: 'At once' },
] as const;

/** Renders all secondary workstation controls in a thumb-friendly bottom sheet on phones. */
export function MobileMoreSheet({ onClose }: { onClose: () => void }) {
  const studio = useStudio();
  const jam = useJam();
  const link = useLink();
  const mode = useStatus((status) => (status.modeKnown ? status.mode : 'unknown'));
  const guitar = guitarStatus(link, mode === 'unknown' ? null : mode);
  const recMode = recordMode.use();
  const [sessionInfo, setSessionInfo] = useState(false);
  const { tempo, timeSig, cycle, metronome, canUndo, canRedo, undoLabel, tuning } = useView((view) => ({
    tempo: view.project.tempo,
    timeSig: view.project.timeSig,
    cycle: view.project.cycle,
    metronome: view.project.metronome,
    canUndo: view.canUndo,
    canRedo: view.canRedo,
    undoLabel: view.undoLabel,
    tuning: view.tuner,
  }));
  const asking = askPanel.use();
  const controlling = controllerOpen.use();
  const maySong = jam?.granted.song ?? true;
  const mayTransport = jam?.granted.transport ?? true;

  // Commits continuous tempo or click adjustments as one undo step when the sheet closes.
  useEffect(() => () => studio.dispatch({ type: 'endGesture' }), [studio]);

  const setTempo = (bpm: number) => studio.dispatch({ type: 'setTempo', bpm: Math.min(300, Math.max(30, bpm)) });
  const slower = useRepeat(() => setTempo(Math.ceil(tempo) - 1));
  const faster = useRepeat(() => setTempo(Math.floor(tempo) + 1));

  /** Updates time signature with its own undo boundary. */
  const chooseTimeSig = (name: string) => {
    const [num, den] = name.split('/').map(Number) as [number, number];
    studio.dispatch({ type: 'endGesture' });
    studio.dispatch({ type: 'setTimeSig', sig: { num, den } });
    studio.dispatch({ type: 'endGesture' });
  };

  /** Applies recording start mode or count-in bar count. */
  const chooseRecordStart = (value: (typeof RECORD_STARTS)[number]['value']) => {
    if (value === 'firstNote') {
      recordMode.set('firstNote');
      return;
    }
    recordMode.set('countIn');
    const countInBars = Number(value);
    if (metronome.countInBars === countInBars) return;
    studio.dispatch({ type: 'setMetronome', metronome: { ...metronome, countInBars } });
    studio.dispatch({ type: 'endGesture' });
  };

  const currentRecordStart: (typeof RECORD_STARTS)[number]['value'] =
    recMode === 'firstNote' ? 'firstNote' : metronome.countInBars === 2 ? '2' : metronome.countInBars === 0 ? '0' : '1';

  return (
    <Sheet title="Controls" side="bottom" onClose={onClose}>
      <div className="mobile-more">
        <section className="mobile-more-section">
          <div className="mobile-more-actions">
            {mayTransport && (
              <Button icon="rewind" onClick={() => studio.dispatch({ type: 'rewind' })}>
                Start
              </Button>
            )}
            {maySong && (
              <>
                <Button icon="undo" disabled={!canUndo} title={undoLabel ? `Undo: ${undoLabel}` : 'Nothing to undo'} onClick={() => studio.dispatch({ type: 'undo' })}>
                  Undo
                </Button>
                <Button icon="redo" disabled={!canRedo} onClick={() => studio.dispatch({ type: 'redo' })}>
                  Redo
                </Button>
              </>
            )}
          </div>
          <div className="mobile-more-switches">
            {maySong && (
              <Button
                variant="switch"
                on={cycle.on}
                onClick={() => studio.dispatch({ type: 'setCycle', cycle: { ...cycle, on: !cycle.on } })}
              >
                Cycle
              </Button>
            )}
            {!isSilent(jam) && (
              <Button
                variant="switch"
                on={metronome.on}
                onClick={() => studio.dispatch({ type: 'setMetronome', metronome: { ...metronome, on: !metronome.on } })}
              >
                Click
              </Button>
            )}
          </div>
        </section>

        {maySong && (
          <section className="mobile-more-section">
            <h3>Tempo and time</h3>
            <div className="tempo-row">
              <IconButton icon="minus" label="Slower" size="large" {...slower} />
              <MobileTempoField tempo={tempo} onChange={setTempo} />
              <IconButton icon="plus" label="Faster" size="large" {...faster} />
            </div>
            <MobileTapPad onTempo={setTempo} />
            <div className="mobile-more-chooser">
              <Chooser label="Time signature" size="dense" options={TIME_SIGS} value={`${timeSig.num}/${timeSig.den}`} onChange={chooseTimeSig} />
            </div>
          </section>
        )}

        {!jam && (
          <section className="mobile-more-section">
            <h3>Recording starts</h3>
            <div className="mobile-more-chooser">
              <Chooser label="How recording starts" size="dense" options={RECORD_STARTS} value={currentRecordStart} onChange={chooseRecordStart} />
            </div>
          </section>
        )}

        {!isSilent(jam) && (
          <section className="mobile-more-section">
            <h3>Volume</h3>
            <div className="mobile-more-master">
              <Master />
            </div>
            <div className="click-settings">
              <Switch
                label="Click while recording"
                on={metronome.onWhileRecording}
                onChange={(onWhileRecording) => studio.dispatch({ type: 'setMetronome', metronome: { ...metronome, onWhileRecording } })}
              />
              <span>Click volume</span>
              <div className="click-volume">
                <Fader
                  label="Click volume"
                  orientation="horizontal"
                  value={metronome.volume}
                  defaultValue={0.6}
                  onChange={(volume) => studio.dispatch({ type: 'setMetronome', metronome: { ...metronome, volume } })}
                />
              </div>
            </div>
          </section>
        )}

        <section className="mobile-more-section">
          <h3>Extras</h3>
          <ExtraSwitches />
        </section>

        <section className="mobile-more-section">
          <h3>Tools</h3>
          <div className="mobile-more-list">
            {!isWithoutInputs(jam) && (
              <Row
                icon="guitar"
                current={guitar.kind === 'ok'}
                detail={guitar.text}
                onClick={() => {
                  onClose();
                  sheet.set('guitar');
                }}
              >
                Guitar and MIDI
              </Row>
            )}
            {!jam && (
              <Row
                icon="sparkle"
                detail="Describe a song and get its tracks"
                onClick={() => {
                  onClose();
                  showView(studio, 'create');
                }}
              >
                Create
              </Row>
            )}
            {!jam && (
              <Row
                icon="speech"
                end={asking ? 'Open' : undefined}
                detail="Guide, backing, mix and sound design"
                onClick={() => {
                  onClose();
                  goAsk(studio);
                }}
              >
                Roadie
              </Row>
            )}
            {!jam && (
              <Row
                icon="guitar"
                detail="Browse 3D guitars, amps, and rigs"
                onClick={() => {
                  onClose();
                  openShowroom();
                }}
              >
                Showroom
              </Row>
            )}
            <Row
              icon="sliders"
              end={controlling ? 'Open' : undefined}
              detail="Stage stomp deck and shortcuts"
              onClick={() => {
                onClose();
                toggleController(studio);
              }}
            >
              Controller
            </Row>
            {!isWithoutInputs(jam) && (
              <Row
                icon="tuningFork"
                end={tuning ? 'Open' : undefined}
                detail="Tune strings with guitar or mic"
                onClick={() => {
                  onClose();
                  toggleTuner(studio);
                }}
              >
                Tuner
              </Row>
            )}
            {!jam && (
              <Row
                icon="folder"
                detail="Open, save, export MIDI or WAV"
                onClick={() => {
                  onClose();
                  sheet.set('songs');
                }}
              >
                Songs and files
              </Row>
            )}
            {!jam && (
              <Row
                icon="people"
                detail={sessionInfo ? 'Hide session info' : 'Play together with others'}
                onClick={() => setSessionInfo(!sessionInfo)}
              >
                Session
              </Row>
            )}
          </div>
          {sessionInfo && !jam && (
            <div className="mobile-session-about">
              <p>Roadie for the desktop does the inviting. Open your song there, tap Session and send the link. Your guests need only a browser.</p>
              <a className="button answer" href={GET_APP} target="_blank" rel="noopener noreferrer">
                Get the desktop app
              </a>
            </div>
          )}
        </section>
      </div>
    </Sheet>
  );
}

/** Editable BPM field synced with project tempo on commit. */
function MobileTempoField({ tempo, onChange }: { tempo: number; onChange: (bpm: number) => void }) {
  const draft = useDraft(formatTempo(tempo), (text) => {
    const bpm = parseTempo(text);
    if (bpm !== null) onChange(bpm);
  });
  return <input {...draft} className="text-field tempo-field mobile-tempo-field" aria-label="Beats per minute" inputMode="decimal" />;
}

/** Large tap-tempo pad registering on pointerdown for rhythmic accuracy. */
function MobileTapPad({ onTempo }: { onTempo: (bpm: number) => void }) {
  const taps = useRef(new TapTempo());
  const [count, setCount] = useState(0);
  const tap = (now: number) => {
    const bpm = taps.current.tap(now);
    setCount(taps.current.count);
    if (bpm !== null) onTempo(bpm);
  };
  return (
    <button
      type="button"
      className="tap-pad mobile-tap-pad"
      onPointerDown={(event) => tap(event.timeStamp)}
      onClick={(event) => event.detail === 0 && tap(event.timeStamp)}
    >
      {count === 0 || count > 2 ? 'Tap the beat here' : 'Keep going'}
    </button>
  );
}
