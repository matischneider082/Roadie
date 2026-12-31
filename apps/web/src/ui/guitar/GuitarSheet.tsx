import { useRef, useState } from 'react';
import { useJam, useLink, useStudio, useView } from '../../core/react';
import { keyName } from '../../core/music';
import type { Cleanup, InputConfig, PickFeel, StringOrder } from '../../core/model';
import { Button, Chooser, IconButton, Sheet, Stepper, StringDot, Switch, type Option } from '../controls';
import { useStatus } from '../frame/useStatus';
import { Connection } from './Connection';
import { FretRemote } from './FretRemote';
import './guitar.css';
import { LearnPrompt, Pedals } from './Pedals';
import { addStep, isIn, kindOf, readSettings, USUAL, type Kind, type Step } from './settings';
import { sameTuning, TUNINGS } from './tunings';

/** Velocity response curves shared by MIDI keyboards and MIDI guitars. */
const FEELS: readonly (Option<PickFeel> & { detail: string })[] = [
  { value: 'auto', label: 'Auto', detail: 'Learns how hard you play as you go, and sets itself to it.' },
  { value: 'soft', label: 'Soft', detail: 'Light playing already speaks up.' },
  { value: 'natural', label: 'Natural', detail: 'As loud as you play.' },
  { value: 'firm', label: 'Firm', detail: 'Only firm playing reaches full volume.' },
  { value: 'even', label: 'Even', detail: 'Every note is equally loud.' },
];

/** Ghost-note filtering presets for MIDI guitar tracking and sensitive controllers. */
const CLEANUPS: readonly (Option<Cleanup> & { detail: string })[] = [
  { value: 'off', label: 'Off', detail: 'You hear everything your MIDI controller sends.' },
  { value: 'light', label: 'Light', detail: 'Keeps soft notes and drops only clear ghost notes. Right for most players.' },
  { value: 'medium', label: 'Medium', detail: 'Also removes quiet notes from lightly brushed strings.' },
  { value: 'strong', label: 'Strong', detail: 'For noisy MIDI guitar tracking. Very soft notes may go missing.' },
];

/** String-to-channel ordering options for multi-channel and MPE MIDI guitars. */
const STRING_ORDERS: readonly Option<StringOrder>[] = [
  { value: 'auto', label: 'Automatic' },
  { value: 'highFirst', label: 'High string first' },
  { value: 'lowFirst', label: 'Low string first' },
];

type Page = 'guitar' | 'feel' | 'remote' | 'others';
/** Tabs of the MIDI controller sheet; values stay stable for saved tab state and automated checks. */
const PAGES: readonly Option<Page>[] = [
  { value: 'guitar', label: 'Connection' },
  { value: 'feel', label: 'Tuning & feel' },
  { value: 'remote', label: 'Hands-free' },
  { value: 'others', label: 'Strings' },
];
/** Whoever is setting something up comes back to it. */
let lastPage: Page = 'guitar';

export interface PartProps {
  config: InputConfig;
  /** `by` names a button that is pressed again and again, so that all of it is taken back at once. */
  set: (change: Partial<InputConfig>, by?: string) => void;
}

/**
 * MIDI controller sheet for keyboards and MIDI guitars: connection and mode, tuning and feel, hands-free controls, and
 * how the strings of a MIDI guitar arrive. Without `hasTuner` nothing on it leads to the tuner or the stage controller.
 */
export function GuitarSheet({ onClose, hasTuner = true }: { onClose: () => void; hasTuner?: boolean }) {
  const studio = useStudio();
  const isGuest = useJam() !== null;
  const { config, learning } = useView((view) => ({ config: view.input, learning: view.learning }));
  const link = useLink();
  const heard = useStatus((status) => (status.modeKnown ? status.mode : 'none'));
  const kind = kindOf(link, config, heard);
  const pages = isGuest ? PAGES.filter(({ value }) => value !== 'remote') : PAGES;
  const [chosen, setChosen] = useState(lastPage);
  const page = pages.some(({ value }) => value === chosen) ? chosen : 'guitar';

  const set = (change: Partial<InputConfig>) => studio.dispatch({ type: 'setInput', config: { ...config, ...change } });
  // These settings are no part of the song, so its Undo leaves them alone. Every page takes back only what it shows.
  const [steps, setSteps] = useState<Record<keyof typeof USUAL, readonly Step[]>>({ feel: [], others: [] });
  const setOn = (about: keyof typeof USUAL) => (change: Partial<InputConfig>, by?: string) => {
    if (isIn(config, change)) return;
    setSteps({ ...steps, [about]: addStep(steps[about], { before: readSettings(config, change), by }) });
    set(change);
  };
  const wayBack = (about: keyof typeof USUAL) => (
    <WayBack
      canUndo={steps[about].length > 0}
      isUsual={isIn(config, USUAL[about])}
      onUndo={() => {
        set(steps[about].at(-1)!.before);
        setSteps({ ...steps, [about]: steps[about].slice(0, -1) });
      }}
      onUsual={() => setOn(about)(USUAL[about])}
    />
  );
  return (
    <Sheet title="MIDI controller" onClose={onClose} footer={page === 'remote' && learning && <LearnPrompt command={learning} />}>
      <Chooser
        className="guitar-pages"
        label="MIDI controller settings"
        options={pages}
        value={page}
        onChange={(next) => setChosen((lastPage = next))}
      />
      <div key={page} className="guitar-page">
        {page === 'guitar' && <Connection config={config} set={set} hasTuner={hasTuner} onClose={onClose} />}
        {page === 'feel' && <FeelPage config={config} set={setOn('feel')} kind={kind} />}
        {page === 'feel' && wayBack('feel')}
        {page === 'remote' && <RemotePage config={config} set={set} kind={kind} />}
        {page === 'others' && <StringsPage config={config} set={setOn('others')} />}
        {page === 'others' && wayBack('others')}
      </div>
    </Sheet>
  );
}

/** What every instrument needs comes first, and the strings before it only for a guitar. */
function FeelPage({ config, set, kind }: PartProps & { kind: Kind }) {
  const tuning = <TuningSection config={config} set={set} />;
  return (
    <>
      {kind === 'guitar' && tuning}
      <section>
        <div className="setting-row">
          <div>
            <b>Transpose</b>
            <p className="explain">{explainTranspose(config.transpose)}</p>
          </div>
          <Stepper
            label="Transpose"
            value={config.transpose}
            min={-24}
            max={24}
            format={(n) => (n > 0 ? `+${n}` : String(n))}
            onChange={(transpose) => set({ transpose }, 'transpose')}
          />
        </div>
        <div className="setting-row">
          <div>
            <b>Bend range</b>
            <p className="explain">In semitones. Match your keyboard or MIDI guitar so bends stay in tune.</p>
          </div>
          <Chooser
            label="Bend range"
            options={BEND_RANGES}
            value={config.bendRange ?? 0}
            onChange={(range) => set({ bendRange: range === 0 ? null : range })}
          />
        </div>
      </section>
      <section>
        <h3>Feel</h3>
        <Chooser label="Feel" options={FEELS} value={config.feel} onChange={(feel) => set({ feel })} />
        <p className="explain">{FEELS.find((feel) => feel.value === config.feel)?.detail}</p>
      </section>
      <section>
        <h3>Clean-up</h3>
        <Chooser label="Clean-up" options={CLEANUPS} value={config.cleanup} onChange={(cleanup) => set({ cleanup })} />
        <p className="explain">{CLEANUPS.find((cleanup) => cleanup.value === config.cleanup)?.detail}</p>
        <Switch
          label="Notes follow the string"
          detail="They swell and fade as each string does, if it sends one channel per note."
          on={config.envelope}
          onChange={(envelope) => set({ envelope })}
        />
      </section>
      {kind !== 'guitar' && tuning}
    </>
  );
}

/** Hands-free control: pedals and knobs for everybody, and the frets of a guitar. */
function RemotePage({ config, set, kind }: PartProps & { kind: Kind }) {
  return (
    <>
      <Pedals />
      {kind !== 'keyboard' && (
        <section>
          <h3>Frets as buttons</h3>
          <Switch
            label="Use the two lowest guitar strings as a remote"
            detail="Pluck one of these frets twice, quickly, and nothing in between: on the A string for the footswitches of the pedalboard, on the low E for the rest. They make no sound while this is on."
            on={config.fretRemote}
            onChange={(fretRemote) => set({ fretRemote })}
          />
          <FretRemote on={config.fretRemote} />
        </section>
      )}
    </>
  );
}

function TuningSection({ config, set }: PartProps) {
  const { tuning } = config;
  const tune = (index: number, by: number) => {
    const next = [...tuning] as InputConfig['tuning'];
    next[index] = Math.min(88, Math.max(24, next[index]! + by));
    set({ tuning: next }, `string ${index + 1}`);
  };
  return (
    <section>
      <h3>Tuning</h3>
      <div className="tunings">
        {TUNINGS.map((preset) => (
          <Button
            key={preset.name}
            here={sameTuning(preset.tuning, tuning)}
            aria-pressed={sameTuning(preset.tuning, tuning)}
            onClick={() => set({ tuning: [...preset.tuning] })}
          >
            {preset.name}
          </Button>
        ))}
      </div>
      <div className="string-tunings">
        {[6, 5, 4, 3, 2, 1].map((string) => (
          <div key={string} role="group" aria-label={`String ${string}, ${keyName(tuning[string - 1]!)}`}>
            <StringDot string={string} size={24} numbered />
            <IconButton icon="up" label={`String ${string} up`} onClick={() => tune(string - 1, 1)} />
            <output>{keyName(tuning[string - 1]!)}</output>
            <IconButton icon="down" label={`String ${string} down`} onClick={() => tune(string - 1, -1)} />
          </div>
        ))}
      </div>
    </section>
  );
}

function explainTranspose(semitones: number): string {
  if (semitones === 0) return 'In semitones. Raise it to play as if with a capo.';
  if (semitones > 0) return `Sounds like a capo on fret ${semitones}.`;
  return `Everything sounds ${-semitones} ${semitones === -1 ? 'semitone' : 'semitones'} lower.`;
}

const BEND_RANGES: readonly Option<number>[] = [
  { value: 0, label: 'Auto' },
  { value: 2, label: '2' },
  { value: 12, label: '12' },
  { value: 24, label: '24' },
  { value: 48, label: '48' },
];

function explainOrder(order: StringOrder, heard: 'highFirst' | 'lowFirst' | 'one' | 'none'): string {
  if (heard === 'one') return 'For a guitar that sends each string on a channel of its own. What you play comes in on one.';
  if (order !== 'auto') return 'Go back to Automatic if notes show up on the wrong strings.';
  if (heard === 'none') return 'Found out as you play. Choose one yourself if notes show up on the wrong strings.';
  const found = heard === 'highFirst' ? 'High string first' : 'Low string first';
  return `${found}, going by what you played. Choose one yourself if notes show up on the wrong strings.`;
}

/** Which channel belongs to which string, for MIDI guitars that send each on its own. */
function StringsPage({ config, set }: PartProps) {
  const heard = useStatus((status) => {
    if (!status.modeKnown) return 'none';
    if (status.mode === 'single') return 'one';
    return status.highFirst ? 'highFirst' : 'lowFirst';
  });
  return (
    <section>
      <h3>String order</h3>
      <Chooser
        label="String order"
        options={STRING_ORDERS}
        value={config.stringOrder}
        onChange={(stringOrder) => set({ stringOrder })}
      />
      <p className="explain">{explainOrder(config.stringOrder, heard)}</p>
      <div className="setting-row">
        <div>
          <b>First channel</b>
          <p className="explain">The MIDI channel of the string that comes first.</p>
        </div>
        <Stepper
          label="First channel"
          value={config.firstChannel}
          min={1}
          max={16}
          onChange={(firstChannel) => set({ firstChannel }, 'first channel')}
        />
      </div>
    </section>
  );
}

interface WayBackProps {
  canUndo: boolean;
  isUsual: boolean;
  onUndo: () => void;
  onUsual: () => void;
}

/** The way back, at the foot of a page of settings: from the last change, or from all of them. */
function WayBack({ canUndo, isUsual, onUndo, onUsual }: WayBackProps) {
  const foot = useRef<HTMLDivElement>(null);
  /** With the last thing to take back its button goes, and the focus would go back to the top of the page. */
  const then = (act: () => void) => () => {
    act();
    requestAnimationFrame(() => document.activeElement === document.body && foot.current?.focus({ preventScroll: true }));
  };
  return (
    <div className="way-back" role="group" aria-label="Way back" tabIndex={-1} ref={foot}>
      {canUndo && (
        <Button icon="undo" onClick={then(onUndo)}>
          Undo
        </Button>
      )}
      {!isUsual && (
        <Button icon="reset" onClick={then(onUsual)}>
          Back to the usual settings
        </Button>
      )}
    </div>
  );
}
