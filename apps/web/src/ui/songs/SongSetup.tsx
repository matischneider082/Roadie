import { useState } from 'react';
import { keyName } from '../../core/music';
import type { PracticeSettings, PracticeSong } from '../../core/songPractice';
import { Button } from '../controls';
import { TYPING_HINT } from '../frame/shortcuts';
import type { Corrections, NoteEdit } from './playSongStorage';

export const LEVELS = ['Rhythm', 'Notes', 'Groove', 'Full part'] as const;
const LEVEL_HINTS = [
  'Tap or play on the beat.',
  'Play the main notes.',
  'Play more of the part, including syncopation.',
  'Play the complete chart.',
] as const;
const SPEEDS = Array.from({ length: 13 }, (_, index) => 50 + index * 5);
const NOTE_PAGE = 12;

export interface SetupOptions {
  repeat: boolean;
  input: 'instrument' | 'typing' | 'mic';
  latency: number;
}

interface Props {
  song: PracticeSong;
  settings: PracticeSettings;
  options: SetupOptions;
  edits: Corrections;
  onSettings: (settings: PracticeSettings) => void;
  onOptions: (options: SetupOptions) => void;
  onEdits: (edits: Corrections) => void;
  onReset: () => void;
  onStart: () => void;
  onBack: () => void;
  busy: boolean;
  error: string;
}

export function SongSetup({
  song, settings, options, edits, onSettings, onOptions, onEdits, onReset, onStart, onBack, busy, error,
}: Props) {
  const update = (change: Partial<PracticeSettings>) => onSettings({ ...settings, ...change });
  const changeOptions = (change: Partial<SetupOptions>) => onOptions({ ...options, ...change });
  const maxBar = lastBar(song, edits);
  const first = Math.min(settings.first, maxBar);
  const last = settings.last > 0 ? Math.max(first, Math.min(settings.last, maxBar)) : maxBar;
  return (
    <section className="stage-page stage-setup" aria-labelledby="stage-song">
      <header className="stage-page-header">
        <Button icon="left" onClick={onBack}>Songs</Button>
      </header>
      <div className="stage-results-title">
        <h1 id="stage-song" tabIndex={-1}>{song.name}</h1>
        <p className="stage-subtle">{Math.round(edits.bpm)} BPM · {maxBar} {maxBar === 1 ? 'bar' : 'bars'}</p>
      </div>
      <form className="stage-settings" onSubmit={(event) => { event.preventDefault(); onStart(); }}>
        {song.parts.length > 1 && <label>
          <span>Part</span>
          <select value={settings.part} onChange={(event) => update({ part: Number(event.target.value) })}>
            {song.parts.map((part, index) => <option value={index} key={index} disabled={!part.notes.length}>{part.name}</option>)}
          </select>
        </label>}
        <div className="stage-settings-row">
          <label>
            <span>Difficulty</span>
            <select aria-describedby="stage-level-help" value={settings.level}
              onChange={(event) => update({ level: Number(event.target.value) })}>
              {LEVELS.map((level, index) => <option value={index} key={level} disabled={(options.input === 'mic' && index > 1) || (index > 0 && !song.parts[settings.part]?.notes.length)}>{level}</option>)}
            </select>
          </label>
          <label>
            <span>Speed</span>
            <select value={settings.speed} onChange={(event) => update({ speed: Number(event.target.value) })}>
              {SPEEDS.map((speed) => <option key={speed} value={speed}>{speed}%</option>)}
            </select>
          </label>
        </div>
        <p id="stage-level-help" className="stage-subtle">{LEVEL_HINTS[settings.level]}</p>
        <label>
          <span>Play with</span>
          <select value={options.input} onChange={(event) => changeOptions({ input: event.target.value as SetupOptions['input'] })}>
            <option value="instrument">MIDI or touch</option>
            <option value="typing">Computer keyboard</option>
            <option value="mic">Microphone or line input</option>
          </select>
        </label>
        {options.input === 'typing' && <p className="stage-subtle">{TYPING_HINT}</p>}
        {options.input === 'mic' && <div className="stage-settings">
          <p className="stage-subtle">Use headphones and play one note at a time. When you start, allow Roadie to use your input.</p>
          <label>
            <span>Calibrate input timing · {options.latency} ms</span>
            <input aria-describedby="stage-calibration-help" type="range" min={-200} max={300} step={5}
              value={options.latency} onChange={(event) => changeOptions({ latency: Number(event.target.value) })} />
          </label>
          <p id="stage-calibration-help" className="stage-subtle">Play in time with the guide. If Roadie says you are late, raise this value. If it says you are early, lower it.</p>
        </div>}
        <details>
          <summary>Loop and guide</summary>
          <div className="stage-settings">
            <div className="stage-settings-row">
              <label>
                <span>First bar</span>
                <input type="number" min={1} max={last} value={first}
                  onChange={(event) => update({ first: bounded(event.target.valueAsNumber, 1, last) })} />
              </label>
              <label>
                <span>Last bar</span>
                <input type="number" min={first} max={maxBar} value={last}
                  onChange={(event) => update({ last: bounded(event.target.valueAsNumber, first, maxBar) })} />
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
          <summary>Correct the estimated chart</summary>
          <ChartEditor song={song} edits={edits} onEdits={onEdits} onReset={onReset} />
        </details>}
        {error && <p className="problem" role="alert">{error}</p>}
        {busy && <p role="status">Getting ready…</p>}
        <div className="stage-actions">
          <Button type="submit" variant="answer" icon="play" disabled={busy}>Start playing</Button>
        </div>
      </form>
    </section>
  );
}

function ChartEditor({ song, edits, onEdits, onReset }: Pick<Props, 'song' | 'edits' | 'onEdits' | 'onReset'>) {
  const [page, setPage] = useState(0);
  const notes = song.parts[0]?.notes ?? [];
  const replace = (index: number, patch: NoteEdit) => onEdits({ ...edits, notes: { ...edits.notes, [index]: {
    ...edits.notes[index], ...patch,
  } } });
  return (
    <div className="stage-settings">
      <p className="stage-subtle">The beat grid and pitches were estimated from your file. Changes are kept here for the next time you open it.</p>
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
      {notes.length > 0 && <fieldset className="stage-edit-notes">
        <legend>Estimated notes</legend>
        {notes.slice(page * NOTE_PAGE, (page + 1) * NOTE_PAGE).map((note, row) => {
          const index = page * NOTE_PAGE + row;
          const edit = edits.notes[index];
          const pitch = edit?.key ?? note.keys[0] ?? 60;
          return (
            <div className="stage-settings-row stage-edit-row" key={index}>
              <label>
                <span>Time, note {index + 1}</span>
                <AdjustNumber step={0.01} min={0} max={Math.max(0, song.duration - 0.01)}
                  value={edit?.time ?? note.time} disabled={edit?.removed} onChange={(time) => replace(index, { time })} />
              </label>
              <label>
                <span>Pitch, note {index + 1}</span>
                <select value={pitch} disabled={edit?.removed} onChange={(event) => replace(index, { key: Number(event.target.value) })}>
                  {Array.from({ length: 128 }, (_, key) => <option value={key} key={key}>{keyName(key)}</option>)}
                </select>
              </label>
              <Button aria-label={`${edit?.removed ? 'Restore' : 'Remove'} note ${index + 1}`}
                onClick={() => replace(index, { removed: !edit?.removed })}>{edit?.removed ? 'Restore' : 'Remove'}</Button>
            </div>
          );
        })}
        <div className="stage-settings-row">
          <Button icon="left" disabled={page === 0} onClick={() => setPage(page - 1)}>Previous notes</Button>
          <Button icon="right" disabled={(page + 1) * NOTE_PAGE >= notes.length} onClick={() => setPage(page + 1)}>More notes</Button>
        </div>
      </fieldset>}
      <div><Button icon="undo" onClick={onReset}>Reset chart corrections</Button></div>
    </div>
  );
}

function AdjustNumber({ value, min, max, step, disabled, onChange }: {
  value: number; min: number; max: number; step: number; disabled?: boolean; onChange: (value: number) => void;
}) {
  return <input type="number" key={value} defaultValue={Number(value.toFixed(2))} min={min} max={max} step={step}
    disabled={disabled} onBlur={(event) => {
      const next = Number.isFinite(event.target.valueAsNumber) ? Math.min(max, Math.max(min, event.target.valueAsNumber)) : value;
      event.target.value = String(Number(next.toFixed(2)));
      if (next !== value) onChange(next);
    }} />;
}

function bounded(value: number, min: number, max: number): number {
  return Number.isFinite(value) ? Math.max(min, Math.min(max, Math.round(value))) : min;
}

export function lastBar(song: PracticeSong, edits: Corrections): number {
  const bar = 60 / edits.bpm * song.beats;
  return Math.max(1, Math.ceil((song.duration - (song.estimated ? edits.offset : 0)) / bar - 0.000001));
}
