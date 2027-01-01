/** The menu of a phone: every place there is, how the song is kept in time, and what is needed less often. */
import { useEffect, useId, useRef, useState, type ButtonHTMLAttributes, type ReactNode } from 'react';
import { isSilent, isWithoutInputs } from '../../core/jam';
import { useJam, useLink, useStudio, useView } from '../../core/react';
import { RoadiePick } from '../ai/Pick';
import { Button, Menu, Row, Sheet, Switch, type IconName } from '../controls';
import { ExtraSwitches } from '../extras/ExtraSwitches';
import { guitarStatus } from '../frame/guitarStatus';
import { Master } from '../frame/Master';
import { goAsk, openHelp, openShowroom, recordMode, sheet, toggleController } from '../frame/state';
import { formatTempo } from '../frame/tapTempo';
import { TempoEditor } from '../frame/TempoEditor';
import { recordStartWords, useRecordChoices } from '../frame/Transport';
import { useStatus } from '../frame/useStatus';
import { SessionWords } from '../jam/SessionButton';
import { showPane, usePanes } from './panes';

/** The views first, since they are what is looked for most, then what has no name below the pedal. */
export function MobileMoreSheet({ onClose }: { onClose: () => void }) {
  const studio = useStudio();
  const jam = useJam();
  const { pane, panes } = usePanes();
  const maySong = jam?.granted.song ?? true;
  const mayTransport = jam?.granted.transport ?? true;
  /** Closes the menu, so that what comes can be seen. */
  const leads = (to: () => void) => () => {
    onClose();
    to();
  };

  return (
    <Sheet title="Menu" side="bottom" onClose={onClose}>
      <div className="mobile-more">
        <nav className="mobile-views" aria-label="Views">
          {panes.map(({ value, label }) => (
            <Button key={value} here={value === pane} aria-current={value === pane ? 'page' : undefined} onClick={() => showPane(studio, value)}>
              {label}
            </Button>
          ))}
        </nav>

        <div className="mobile-places">
          {!jam && (
            <Row icon="folder" detail="Open, save and export" onClick={leads(() => sheet.set('songs'))}>
              Songs and files
            </Row>
          )}
          {!jam && (
            <Row picture={<RoadiePick size={28} />} detail="Ask for help or a sound" onClick={leads(() => goAsk(studio))}>
              Roadie
            </Row>
          )}
          {!isWithoutInputs(jam) && <GuitarRow onClick={leads(() => sheet.set('guitar'))} />}
          {!jam && <SessionRow />}
          <Row icon="sliders" detail="Large footswitches" onClick={leads(() => toggleController(studio))}>
            Stage controller
          </Row>
          {!jam && (
            <Row icon="amplifier" detail="Guitars and amps in 3D" onClick={leads(() => openShowroom())}>
              Showroom
            </Row>
          )}
          <Row icon="help" detail="What is what, and the guide" onClick={leads(() => openHelp('words'))}>
            Help
          </Row>
        </div>

        <section>
          <h3>While you play</h3>
          <div className="mobile-places">
            {maySong && <TempoRow />}
            {!jam && <RecordRow />}
            {maySong && <CycleSwitch />}
            {mayTransport && <RewindRow />}
            {maySong && <RedoRow />}
          </div>
        </section>

        {!isSilent(jam) && (
          <section className="mobile-more-master">
            <h3>Volume</h3>
            <Master />
          </section>
        )}

        <section>
          <h3>Extras</h3>
          <ExtraSwitches />
        </section>
      </div>
    </Sheet>
  );
}

function GuitarRow({ onClick }: { onClick: () => void }) {
  const link = useLink();
  const mode = useStatus((status) => (status.modeKnown ? status.mode : 'unknown'));
  return (
    <Row icon="guitar" detail={guitarStatus(link, mode === 'unknown' ? null : mode).text} onClick={onClick}>
      Guitar and MIDI
    </Row>
  );
}

/** Leads nowhere in a browser, so what there is to know stands right below it. */
function SessionRow() {
  const [isOpen, setOpen] = useState(false);
  const words = useRef<HTMLDivElement>(null);
  const id = useId();
  useEffect(() => {
    if (isOpen) words.current?.scrollIntoView({ block: 'nearest' });
  }, [isOpen]);
  return (
    <>
      <Row icon="people" detail="Play together with others" aria-expanded={isOpen} aria-controls={isOpen ? id : undefined} onClick={() => setOpen(!isOpen)}>
        Session
      </Row>
      {isOpen && (
        <div ref={words} id={id} className="mobile-session-about">
          <SessionWords />
        </div>
      )}
    </>
  );
}

interface OpenerProps extends Pick<ButtonHTMLAttributes<HTMLButtonElement>, 'aria-haspopup'> {
  icon: IconName;
  label: string;
  /** What is set now. */
  now: string;
  /** What opens beside it, once it is tapped. */
  opens: (anchor: React.RefObject<HTMLElement | null>, close: () => void) => ReactNode;
}

/** A row that says how something is set, and opens beside it what changes that. */
function Opener({ icon, label, now, opens, ...rest }: OpenerProps) {
  const [isOpen, setOpen] = useState(false);
  const place = useRef<HTMLDivElement>(null);
  return (
    <div ref={place}>
      <Row {...rest} icon={icon} detail={now} aria-expanded={isOpen} onClick={() => setOpen(!isOpen)}>
        {label}
      </Row>
      {isOpen && opens(place, () => setOpen(false))}
    </div>
  );
}

function TempoRow() {
  const jam = useJam();
  const { tempo, timeSig, clicks } = useView(({ project }) => ({ tempo: project.tempo, timeSig: project.timeSig, clicks: project.metronome.on }));
  const now = [`${formatTempo(tempo)} bpm`, `${timeSig.num}/${timeSig.den}`, ...(isSilent(jam) ? [] : [clicks ? 'click on' : 'click off'])];
  return (
    <Opener icon="clock" label="Tempo and click" now={now.join(', ')} aria-haspopup="dialog"
      opens={(anchor, close) => <TempoEditor anchor={anchor} withClick onClose={close} />} />
  );
}

function RecordRow() {
  const mode = recordMode.use();
  const bars = useView((view) => view.project.metronome.countInBars);
  const choices = useRecordChoices();
  return (
    <Opener icon="record" label="Recording starts" now={recordStartWords(mode, bars).now} aria-haspopup="menu"
      opens={(anchor, close) => <Menu label="How recording starts" items={choices} anchor={anchor} onClose={close} />} />
  );
}

function CycleSwitch() {
  const studio = useStudio();
  const cycle = useView((view) => view.project.cycle);
  return (
    <Switch label="Cycle" detail="Repeat the marked part" on={cycle.on}
      onChange={(on) => studio.dispatch({ type: 'setCycle', cycle: { ...cycle, on } })} />
  );
}

/** It would end a take, and that is what the red switch at the foot is for. */
function RewindRow() {
  const studio = useStudio();
  const isTaking = useStatus(({ state }) => state === 'recording' || state === 'countIn' || state === 'waiting');
  if (isTaking) return null;
  return (
    <Row icon="rewind" onClick={() => studio.dispatch({ type: 'rewind' })}>
      Back to the start
    </Row>
  );
}

function RedoRow() {
  const studio = useStudio();
  const canRedo = useView((view) => view.canRedo);
  return (
    <Row icon="redo" disabled={!canRedo} onClick={() => studio.dispatch({ type: 'redo' })}>
      Redo
    </Row>
  );
}
