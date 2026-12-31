import { useEffect, useEffectEvent, useRef, useState, type ReactNode, type SelectHTMLAttributes } from 'react';
import { keyName } from '../../core/music';
import { LATENCY, type PracticeSettings, type PracticeSong, type SongPractice } from '../../core/songPractice';
import { Button, Icon, IconButton, Stepper } from '../controls';
import { TYPING_HINT } from '../frame/shortcuts';
import { GET_APP } from '../jam/links';
import { applyCorrections, corrected, SPEEDS, type Corrections, type NoteEdit, type Way } from './playSongStorage';

export const LEVELS = ['Rhythm', 'Notes', 'Groove', 'Full part'] as const;
const LEVEL_HINTS = [
  'Tap once on every beat. Any note counts.',
  'The main notes, one at a time.',
  'Quicker notes, and chords of up to three.',
  'Every note, with the tightest timing.',
] as const;
export const WAYS: Record<Way, string> = {
  instrument: 'MIDI or touch',
  typing: 'Computer keyboard',
  mic: 'Microphone or line input',
};
const WAY_HINTS: Record<Way, string> = {
  instrument: 'A guitar or keyboard over MIDI, or the instrument on the screen.',
  typing: 'The letters play the keys.',
  mic: 'One note at a time. Rhythm and Notes only.',
};
/** C1 to C7: an octave more to each side than notes are guessed in. */
const PITCHES = Array.from({ length: 73 }, (_, i) => 24 + i);

export interface SetupOptions {
  repeat: boolean;
  input: Way;
  latency: number;
}

interface Props {
  practice: SongPractice;
  song: PracticeSong;
  settings: PracticeSettings;
  options: SetupOptions;
  edits: Corrections;
  /** They were taken out and can still be brought back. */
  dropped: Corrections | undefined;
  onSettings: (settings: PracticeSettings) => void;
  onOptions: (options: SetupOptions) => void;
  onEdits: (edits: Corrections) => void;
  onDrop: () => void;
  onStart: () => void;
  onBack: () => void;
  busy: boolean;
  error: string;
}

export function SongSetup({
  practice, song, settings, options, edits, dropped, onSettings, onOptions, onEdits, onDrop, onStart, onBack, busy, error,
}: Props) {
  const update = (change: Partial<PracticeSettings>) => onSettings({ ...settings, ...change });
  const changeOptions = (change: Partial<SetupOptions>) => onOptions({ ...options, ...change });
  const maxBar = lastBar(song, edits);
  const [first, last] = barsOf(settings, maxBar);
  // 0 is the end of the song, which can lie a little behind its last bar line.
  const setBars = (from: number, to: number) => update({ first: from, last: to === maxBar ? 0 : to });
  const loop = loopWords(settings, maxBar, options.repeat);
  const count = corrected(song, edits);
  return (
    <section className="stage-setup" aria-labelledby="stage-song">
      <form className="stage-settings" noValidate onSubmit={(event) => { event.preventDefault(); onStart(); }}>
        <div className="stage-scroll">
          <header className="stage-page-header">
            <Button icon="left" onClick={onBack}>Songs</Button>
          </header>
          <div className="stage-results-title">
            <h1 id="stage-song" tabIndex={-1}>{song.name}</h1>
            <p className="stage-subtle">
              {Math.round(edits.bpm)} BPM · {maxBar} {maxBar === 1 ? 'bar' : 'bars'}
              {song.estimated && '. Beat and notes are guessed from the recording.'}
            </p>
          </div>
          <div className="stage-settings-row">
            {song.parts.length > 1 && <Select label="Part" value={settings.part} onChange={(part) => update({ part })}>
              {song.parts.map((part, index) => <option value={index} key={index} disabled={!part.notes.length}>{part.name}</option>)}
            </Select>}
            <Select label="Speed" value={settings.speed} onChange={(speed) => update({ speed })}>
              {SPEEDS.map((speed) => <option key={speed} value={speed}>{speed}%</option>)}
            </Select>
          </div>
          <Choices label="Difficulty" value={settings.level} onChange={(level) => update({ level })}
            options={LEVELS.map((label, value) => ({
              value, label, hint: LEVEL_HINTS[value]!,
              disabled: (options.input === 'mic' && value > 1) || (value > 0 && !song.parts[settings.part]?.notes.length),
            }))} />
          <Choices label="Play with" value={options.input} onChange={(input) => changeOptions({ input })}
            options={(Object.keys(WAYS) as Way[]).map((value) => ({ value, label: WAYS[value], hint: WAY_HINTS[value] }))} />
          {options.input === 'typing' && <p className="stage-subtle">{TYPING_HINT}</p>}
          {options.input === 'mic' && <div className="stage-fields">
            <p className="stage-subtle">Use headphones and play one note at a time. When you start, allow Roadie to use your input.</p>
            <Timing practice={practice} latency={options.latency} busy={busy} onChange={(latency) => changeOptions({ latency })} />
          </div>}
          <details>
            <summary>Loop and guide{loop && ` · ${loop}`}</summary>
            <div className="stage-fields">
              <div className="stage-settings-row">
                <label>
                  <span>First bar</span>
                  <AdjustNumber value={first} min={1} max={maxBar} step={1} onChange={(bar) => setBars(bar, Math.max(bar, last))} />
                </label>
                <label>
                  <span>Last bar</span>
                  <AdjustNumber value={last} min={1} max={maxBar} step={1} onChange={(bar) => setBars(Math.min(bar, first), bar)} />
                </label>
              </div>
              <label className="stage-check">
                <input type="checkbox" checked={options.repeat} onChange={(event) => changeOptions({ repeat: event.target.checked })} />
                Repeat these bars
              </label>
              <label>
                <span>Guide volume · {Math.round(settings.guide * 100)}%</span>
                <input type="range" min={0} max={100} step={5} value={Math.round(settings.guide * 100)}
                  onChange={(event) => update({ guide: Number(event.target.value) / 100 })} />
              </label>
            </div>
          </details>
          {song.estimated && <details>
            <summary>Correct the estimated chart{count > 0 && ` · ${corrections(count)}`}</summary>
            <ChartEditor {...{ practice, song, settings, edits, dropped, busy, onEdits, onDrop }} />
          </details>}
        </div>
        <div className="stage-actions stage-foot">
          {error && <p className="problem" role="alert">{error}</p>}
          {busy && <p role="status">Getting ready…</p>}
          <Button type="submit" variant="answer" icon="play" disabled={busy}>Start playing</Button>
        </div>
      </form>
    </section>
  );
}

const corrections = (count: number) => `${count} ${count === 1 ? 'correction' : 'corrections'}`;

/** The page about all this in the player's guide. */
export function GuideLink({ section = '', children }: { section?: string; children: ReactNode }) {
  const address = new URL(`../play-a-song/${section && `#${section}`}`, GET_APP).href;
  return <a className="stage-guide" href={address} target="_blank" rel="noopener noreferrer">{children}</a>;
}

function Select({ label, value, onChange, children }: {
  label: string; value: number; onChange: (value: number) => void; children: ReactNode;
}) {
  return (
    <label>
      <span>{label}</span>
      <Picker value={value} onChange={(event) => onChange(Number(event.target.value))}>{children}</Picker>
    </label>
  );
}

const Picker = (props: SelectHTMLAttributes<HTMLSelectElement>) => (
  <span className="stage-select">
    <select {...props} />
    <Icon name="chevron" size={16} />
  </span>
);

/** Like the `Chooser`, for words that need a sentence each to choose between them. */
function Choices<T extends string | number>({ label, options, value, onChange }: {
  label: string;
  options: readonly { value: T; label: string; hint: string; disabled?: boolean }[];
  value: T;
  onChange: (value: T) => void;
}) {
  return (
    <fieldset className="stage-choices">
      <legend>{label}</legend>
      {options.map((option) => (
        <label key={option.value}>
          <input type="radio" name={label} checked={option.value === value} disabled={option.disabled} onChange={() => onChange(option.value)} />
          <b>{option.label}</b>
          <small>{option.hint}</small>
        </label>
      ))}
    </fieldset>
  );
}

/** Something to listen to before the run, one thing at a time. A second press, a run or leaving the page ends it. */
function useSound(practice: SongPractice) {
  const [now, setNow] = useState('');
  const [problem, setProblem] = useState('');
  const sounding = useRef('');
  const stop = () => { if (sounding.current) practice.stop(); };
  const leave = useEffectEvent(stop);
  useEffect(() => () => leave(), []);
  const play = async (name: string, sound: () => Promise<void>) => {
    if (sounding.current === name) return stop();
    sounding.current = name;
    setNow(name);
    setProblem('');
    try {
      await sound();
    } catch (failure) {
      const isStopped = failure instanceof DOMException && failure.name === 'AbortError';
      if (!isStopped) setProblem(messageOf(failure, 'That could not be played.'));
    } finally {
      if (sounding.current === name) {
        sounding.current = '';
        setNow('');
      }
    }
  };
  return { now, problem, play, stop };
}

function Timing({ practice, latency, busy, onChange }: {
  practice: SongPractice; latency: number; busy: boolean; onChange: (latency: number) => void;
}) {
  const { now, problem, play } = useSound(practice);
  const [heard, setHeard] = useState(0);
  const [measured, setMeasured] = useState<{ latency: number; plucks: number }>();
  // Something else may have been chosen since the clicks began.
  const take = useEffectEvent(onChange);
  useEffect(() => { if (measured) take(measured.latency); }, [measured]);
  return <>
    <label>
      <span>Input timing · {latency} ms</span>
      <input aria-describedby="stage-calibration-help" type="range" {...LATENCY} value={latency}
        onChange={(event) => onChange(Number(event.target.value))} />
    </label>
    <div className="stage-listen">
      <Button icon={now ? 'stop' : 'play'} edge="start" disabled={busy} onClick={() => {
        setHeard(0);
        setMeasured(undefined);
        void play('clicks', async () => setMeasured(await practice.measure(setHeard)));
      }}>{now ? 'Stop' : 'Measure with eight clicks'}</Button>
      <p role="status">
        {now ? 'Pluck once with each click.' : measured?.latency === latency && `Set to ${latency} ms, from ${measured.plucks} plucks.`}
      </p>
      {now && <span className="stage-subtle">{heard} of 8 heard</span>}
    </div>
    {problem && <p className="problem" role="alert">{problem}</p>}
    <p id="stage-calibration-help" className="stage-subtle">
      This is how long your notes take to reach Roadie. If it still says you are late, raise it a little. If it says you are early, lower it.{' '}
      <GuideLink section="choose-an-input">More about inputs</GuideLink>
    </p>
  </>;
}

/** What was guessed, bar by bar: to hear it over the recording, and to put it right in beats, as the run counts them. */
function ChartEditor({ practice, song, settings, edits, dropped, busy, onEdits, onDrop }:
  Pick<Props, 'practice' | 'song' | 'settings' | 'edits' | 'dropped' | 'busy' | 'onEdits' | 'onDrop'>) {
  const [chosen, setChosen] = useState(1);
  const [soundingAt, setSoundingAt] = useState(-1);
  const { now, problem, play, stop } = useSound(practice);
  const maxBar = lastBar(song, edits);
  const bar = Math.min(chosen, maxBar);
  const beat = 60 / edits.bpm;
  const length = song.beats * beat;
  const from = edits.offset + (bar - 1) * length;
  const rows = (song.parts[0]?.notes ?? []).flatMap((note, index) => {
    const edit = edits.notes[index];
    const time = edit?.time ?? note.time;
    return time + 1e-7 >= from && time < from + length ? [{ note, index, time, key: edit?.key, isRemoved: edit?.removed === true }] : [];
  });
  const kept = rows.filter(({ isRemoved }) => !isRemoved);
  const count = corrected(song, edits);
  const replace = (index: number, patch: NoteEdit) =>
    onEdits({ ...edits, notes: { ...edits.notes, [index]: { ...edits.notes[index], ...patch } } });
  const hear = (what: 'notes' | 'beat') => play(what, () => practice.hear(applyCorrections(song, edits), {
    part: 0, level: what === 'beat' ? 0 : 3, speed: settings.speed, guide: 1, first: bar, last: bar === maxBar ? 0 : bar,
  }));

  const follow = useEffectEvent(() => {
    // The bar that would count it in is left out, so the clock starts after it.
    const position = from + practice.time() * settings.speed / 100 - length;
    setSoundingAt(kept.reduce((latest, { time }) => time <= position ? Math.max(latest, time) : latest, -1));
  });
  useEffect(() => {
    if (!now) return;
    let frame = 0;
    const update = () => { follow(); frame = requestAnimationFrame(update); };
    update();
    return () => { cancelAnimationFrame(frame); setSoundingAt(-1); };
  }, [now]);

  const listen = (what: 'notes' | 'beat', disabled = busy) => (
    <Button icon={now === what ? 'stop' : 'play'} edge="start" disabled={disabled} onClick={() => void hear(what)}>
      {now === what ? 'Stop' : `Hear the ${what}`}
    </Button>
  );
  return (
    <div className="stage-fields">
      <p className="stage-subtle">Listen to a bar, and put right what was misheard. Changes are kept on this device for the next time you open this file.</p>
      <div className="stage-settings-row">
        <label>
          <span>Tempo in BPM</span>
          <AdjustNumber value={edits.bpm} min={30} max={300} step={0.1}
            onChange={(bpm) => onEdits({ ...edits, bpm })} />
        </label>
        <label>
          <span>First beat in seconds</span>
          <AdjustNumber value={edits.offset} min={0} max={Math.max(0, song.duration - 0.01)} step={0.01}
            onChange={(offset) => onEdits({ ...edits, offset })} />
        </label>
      </div>
      <div className="stage-listen">
        <Stepper label="Bar" value={bar} min={1} max={maxBar} format={() => `Bar ${bar} of ${maxBar}`}
          onChange={(next) => { stop(); setChosen(next); }} />
        <div>
          {listen('beat')}
          {listen('notes', busy || kept.length === 0)}
        </div>
      </div>
      {problem && <p className="problem" role="alert">{problem}</p>}
      {rows.length === 0 ? <p className="stage-subtle">Roadie heard no notes in this bar.</p> : <div className="stage-edit" role="group" aria-label={`Notes in bar ${bar}`}>
        <div className="stage-edit-row stage-subtle" aria-hidden="true"><span>Beat</span><span>Pitch</span></div>
        {rows.map(({ note, index, time, key, isRemoved }, row) => (
          <div className="stage-edit-row" key={index} data-removed={isRemoved || undefined}
            data-sounding={(!isRemoved && time === soundingAt) || undefined}>
            <Icon name="play" size={16} />
            <AdjustNumber label={`Beat, note ${row + 1}`} value={(time - from) / beat + 1} min={1} max={song.beats + 0.99} step={0.25}
              disabled={isRemoved} onChange={(to) => replace(index, { time: Math.min(from + (to - 1) * beat, song.duration - 0.01) })} />
            <PitchPicker label={`Pitch, note ${row + 1}`} guess={note.keys} value={key} disabled={isRemoved} onChange={(to) => replace(index, { key: to })} />
            <IconButton icon={isRemoved ? 'undo' : 'trash'} label={`${isRemoved ? 'Restore' : 'Remove'} note ${row + 1}`}
              onClick={() => replace(index, { removed: !isRemoved })} />
          </div>
        ))}
      </div>}
      {(count > 0 || dropped) && <div>
        {count > 0 ? <Button icon="trash" edge="start" onClick={onDrop}>Drop {corrections(count)}</Button>
          : dropped && <Button icon="undo" edge="start" onClick={() => onEdits(dropped)}>Bring back {corrections(corrected(song, dropped))}</Button>}
      </div>}
    </div>
  );
}

/** Notes that were guessed to sound together stand in the list as one choice. */
function PitchPicker({ label, guess, value, disabled, onChange }: {
  label: string; guess: number[]; value: number | undefined; disabled: boolean; onChange: (key: number | undefined) => void;
}) {
  const isChord = guess.length > 1;
  const chosen = value ?? guess[0] ?? 60;
  return (
    <Picker aria-label={label} value={isChord && value === undefined ? '' : chosen} disabled={disabled}
      onChange={(event) => onChange(event.target.value === '' ? undefined : Number(event.target.value))}>
      {isChord && <option value="">{guess.map(keyName).join(' ')}</option>}
      {(PITCHES.includes(chosen) ? PITCHES : [chosen, ...PITCHES]).map((key) => <option value={key} key={key}>{keyName(key)}</option>)}
    </Picker>
  );
}

/** What is typed holds once one is done with it: at the first Enter, or on leaving the field. */
function AdjustNumber({ label, value, min, max, step, disabled, onChange }: {
  label?: string; value: number; min: number; max: number; step: number; disabled?: boolean; onChange: (value: number) => void;
}) {
  const [typed, setTyped] = useState<string | null>(null);
  const finish = () => {
    setTyped(null);
    const number = Number.parseFloat(typed ?? '');
    if (!Number.isFinite(number)) return;
    const next = Math.min(max, Math.max(min, step === 1 ? Math.round(number) : number));
    if (next !== value) onChange(next);
  };
  return <input type="number" aria-label={label} min={min} max={max} step={step} disabled={disabled} value={typed ?? Number(value.toFixed(2))}
    onChange={(event) => setTyped(event.target.value)} onBlur={finish} onKeyDown={(event) => {
      if (event.key !== 'Enter' || typed === null) return;
      event.preventDefault();
      finish();
    }} />;
}

/** The bars that are played, first and last. */
export function barsOf({ first, last }: PracticeSettings, maxBar: number): [first: number, last: number] {
  const from = Math.min(first, maxBar);
  return [from, last > 0 ? Math.max(from, Math.min(last, maxBar)) : maxBar];
}

/** "bars 3–5", or nothing for the whole song. */
export function barWords(settings: PracticeSettings, maxBar: number): string {
  const [first, last] = barsOf(settings, maxBar);
  if (first === 1 && last === maxBar) return '';
  return first === last ? `bar ${first}` : `bars ${first}–${last}`;
}

export function loopWords(settings: PracticeSettings, maxBar: number, repeats: boolean): string {
  return [barWords(settings, maxBar), repeats && 'repeating'].filter(Boolean).join(', ');
}

export function lastBar(song: PracticeSong, edits: Corrections): number {
  const bar = 60 / edits.bpm * song.beats;
  return Math.max(1, Math.ceil((song.duration - (song.estimated ? edits.offset : 0)) / bar - 0.000001));
}

export function messageOf(failure: unknown, fallback: string): string {
  return failure instanceof Error ? failure.message : fallback;
}
