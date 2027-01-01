import { lazy, Suspense, useEffect, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { useStudio, useView } from '../../core/react';
import { barTicks, keyName } from '../../core/music';
import { importPracticeFile } from '../../core/practiceFiles';
import { scoreProject, type ImportedScore, MAX_TICK } from '../../core/practiceImport';
import { Button, Chooser, MenuButton } from '../controls';
import { useStatus } from '../frame/useStatus';
import { setSelection } from '../selection';
import { createStore } from '../store';

const LocalPdf = lazy(async () => ({ default: (await import('./LocalPdf')).LocalPdf }));
const MAX_PDF = 25 * 1024 * 1024;
const MAX_TEXT = 256 * 1024;
const NOT_OPENED = 'The score could not be opened. Try again.';

/** What is read while playing outlives this sheet, but not the page: the guide promises that it is not saved. */
const reference = createStore<{ tab: string | null; pdf: File | null }>({ tab: null, pdf: null });
const keep = (change: { tab?: string | null; pdf?: File | null }) => reference.set({ ...reference.get(), ...change });

/** The library that reads scores speaks to programmers, and without the full stop that all of our own sentences have. */
function whyNot(error: unknown, file: string): string {
  const said = error instanceof Error ? error.message : '';
  if (said.endsWith('.') && !/^(Invalid|Could not)/.test(said)) return said;
  return `${file} is damaged or of a kind that Roadie cannot read. Try to export it again as MIDI or MusicXML.`;
}

const counted = (n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`;

/** Imported files remain in this browser, and the original is never included in a preset. */
export function Practice({ onOpened }: { onOpened: () => void }) {
  const studio = useStudio();
  const area = useRef<HTMLElement>(null);
  const picker = useRef<HTMLInputElement>(null);
  const field = useRef<HTMLTextAreaElement>(null);
  const pending = useRef<AbortController | null>(null);
  const [score, setScore] = useState<ImportedScore | null>(null);
  const [selected, setSelected] = useState<number[]>([]);
  const { tab, pdf } = reference.use();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const problem = useRef<HTMLParagraphElement>(null);
  const title = useRef<HTMLHeadingElement>(null);
  useEffect(() => () => pending.current?.abort(), []);
  // The row starts closed, but what somebody left in it should be in sight again.
  useEffect(() => {
    const row = area.current?.closest('details');
    if (row && (reference.get().tab || reference.get().pdf)) row.open = true;
  }, []);
  useEffect(() => {
    if (error) problem.current?.scrollIntoView({ block: 'nearest' });
  }, [error]);
  // What was read stands below the explanations, where nobody would look for it.
  useEffect(() => {
    if (!score) return;
    title.current?.parentElement?.scrollIntoView({ block: 'nearest' });
    title.current?.focus({ preventScroll: true });
  }, [score]);
  const open = async (file: File) => {
    pending.current?.abort();
    const controller = new AbortController();
    pending.current = controller;
    setError(''); setBusy(true);
    try {
      const extension = file.name.split('.').pop()?.toLowerCase();
      if (extension === 'pdf') {
        if (file.size > MAX_PDF) throw new Error('PDFs must be 25 MB or smaller.');
        keep({ pdf: file });
      } else if (extension === 'txt' || extension === 'tab') {
        if (file.size > MAX_TEXT) throw new Error('Text tabs must be 256 KB or smaller.');
        const value = await file.text();
        if (reference.get().tab) throw new Error(`There is a tab here already. Clear it first, then choose ${file.name} again.`);
        if (!controller.signal.aborted) keep({ tab: value });
      } else if (['mid', 'midi', 'gp3', 'gp4', 'gp5', 'gp', 'gpx', 'xml', 'musicxml', 'mxl'].includes(extension || '')) {
        const parsed = await importPracticeFile(file, controller.signal);
        if (!controller.signal.aborted) { setScore(parsed); setSelected(parsed.parts.map((_, i) => i)); }
      } else throw new Error('Choose a PDF, text tab, MIDI, Guitar Pro or MusicXML file.');
    } catch (e) {
      if (!controller.signal.aborted) setError(whyNot(e, file.name));
    } finally {
      if (!controller.signal.aborted) setBusy(false);
    }
  };
  const paste = () => {
    if (tab === null) flushSync(() => keep({ tab: '' }));
    field.current?.focus();
  };
  // Half a tab would look like a whole one, so what is too long is not taken at all.
  const write = (value: string) => {
    if (value.length > MAX_TEXT) return setError('That text is too long to keep here. Paste a part of it, such as one song.');
    setError('');
    keep({ tab: value });
  };
  // Keep the score available when a pending take stops the switch.
  const apply = async () => {
    if (!score || studio.jam) return;
    try {
      const project = scoreProject(score, studio.catalog.patches, selected);
      const before = studio.said;
      if (!(await studio.replaceSong({ type: 'loadProject', json: JSON.stringify(project) }))) {
        // The score stays for another try. Nothing is said when the player has asked for another song meanwhile.
        if (studio.said !== before) setError(studio.said?.text ?? '');
        return;
      }
      setScore(null);
      setSelection({ view: 'arrange' });
      onOpened();
    } catch (e) { setError(e instanceof Error ? e.message : NOT_OPENED); }
  };
  // A new song stops the old one and closes the tuner by itself, but it would cut off a take.
  const recording = useStatus(s => s.state !== 'stopped' && s.state !== 'playing');
  return (
    <section ref={area} className="score-import">
      <p className="hint">Open a file you have permission to use. Import runs on this device. Keep imported songs private unless you have rights to share them.</p>
      <div className="practice-row">
        <Button icon="folder" edge="start" disabled={busy} onClick={() => picker.current?.click()}>Choose a score</Button>
        <Button disabled={busy} onClick={paste}>Paste a tab</Button>
        {busy && <Button onClick={() => { pending.current?.abort(); setBusy(false); }}>Cancel import</Button>}
      </div>
      <input ref={picker} type="file" hidden aria-label="Local score file"
        accept=".mid,.midi,.gp3,.gp4,.gp5,.gpx,.gp,.musicxml,.xml,.mxl,.pdf,.txt,.tab"
        onChange={e => { const file = e.currentTarget.files?.[0]; e.currentTarget.value = ''; if (file) void open(file); }} />
      <p className="hint">Guitar Pro, MusicXML and MIDI become editable tracks. PDF and text are read-only references. For a web page, paste text you are allowed to use; Roadie does not fetch or scrape the page.</p>
      {error && <p ref={problem} role="alert" className="problem">{error}</p>}
      {busy && <p role="status">Reading score on this device…</p>}
      {pdf && <>
        <Suspense fallback={<p role="status">Loading PDF reader…</p>}><LocalPdf file={pdf}/></Suspense>
        <Button edge="start" onClick={() => keep({ pdf: null })}>Close the PDF</Button>
      </>}
      {tab !== null && <>
        <label className="practice-label">Tab text (not played automatically)
          <textarea ref={field} rows={8} className="practice-tab" value={tab} onChange={e => write(e.currentTarget.value)} spellCheck={false} />
        </label>
        <p className="hint">It stays here until you clear it or close this page. It is not saved with the song.</p>
        <Button edge="start" onClick={() => keep({ tab: null })}>Clear reference</Button>
      </>}
      {score && <div className="practice-preview">
        <h3 ref={title} tabIndex={-1}>{score.name}</h3>
        <p>{Math.round(score.tempo)} bpm · {score.timeSig.num}/{score.timeSig.den} · {counted(score.parts.length, 'part')}</p>
        {score.parts.map((part, i) => <label key={i} className="practice-part">
          <input type="checkbox" checked={selected.includes(i)} onChange={e => { const checked = e.currentTarget.checked; setSelected(old => checked ? [...old, i] : old.filter(n => n !== i)); }} />
          <span>{part.name} · {part.category} · {counted(part.notes.length, 'note')}</span>
        </label>)}
        {score.warnings.length > 0 && <ul className="hint">{score.warnings.map(warning => <li key={warning}>{warning}</li>)}</ul>}
        <p className="hint">Opening creates a new local song using matching factory sounds. The previous song stays in Your songs; its undo history does not.</p>
        <div className="practice-row">
          <Button edge="start" onClick={() => setScore(null)}>Discard import</Button>
          <Button variant="answer" disabled={!selected.length || recording || !!studio.jam} onClick={apply}>
            Open {selected.length === 1 ? 'this part' : counted(selected.length, 'part')} in Arrange
          </Button>
        </div>
        {recording ? <p className="hint">Stop the recording first.</p> : !selected.length && <p className="hint">Tick at least one part.</p>}
      </div>}
    </section>
  );
}

const SPEEDS = [25, 50, 75, 100, 125, 150];
/** The core takes no other. */
const isTempo = (bpm: number) => bpm >= 30 && bpm <= 300;

export function PracticeControls() {
  const studio = useStudio();
  const project = useView(v => v.project);
  const playing = useStatus(s => s.state);
  const tick = useStatus(s => Math.floor(s.tick / barTicks(project.timeSig)));
  const [original, setOriginal] = useState(project.tempo);
  const [part, setPart] = useState(0);
  const tracks = project.tracks.filter(t => t.regions.some(r => r.notes.length));
  const track = tracks.find(t => t.id === part) ?? tracks[0];
  if (!track) return <p className="hint">There are no notes to practise yet. Record or import something first.</p>;
  const bar = barTicks(project.timeSig), start = Math.max(0, tick * bar);
  const maxBar = Math.floor(MAX_TICK / bar);
  const notes = track.regions.flatMap(r => {
    const offset = start - r.start;
    if (offset < -bar || start >= r.start + r.len || r.muted) return [];
    const cycle = Math.max(1, r.contentLen);
    const first = Math.max(0, Math.floor(offset / cycle));
    const last = Math.min(first + Math.ceil(bar / cycle), first + 128, Math.ceil(r.len / cycle) - 1);
    const result: { at: number; key: number }[] = [];
    for (let i = first; i <= last && result.length < 64; i++) {
      for (const n of r.notes) {
        const at = r.start + i * cycle + n.start;
        if (at >= start && at < start + bar && at < r.start + r.len && result.length < 64) result.push({ at, key: n.key + r.transpose });
      }
    }
    return result;
  }).sort((a,b) => a.at-b.at).slice(0,64);
  const speed = Math.round(project.tempo * 100 / original);
  const speeds = [...new Set([...SPEEDS.filter(n => isTempo(original * n / 100)), speed])].sort((a, b) => a - b);
  return <div className="practice-controls">
    <div className="practice-row">
      <Button edge="start" icon={playing === 'stopped' ? 'play' : 'stop'} onClick={() => studio.dispatch({ type: 'playStop' })}>{playing === 'stopped' ? 'Play' : 'Stop'}</Button>
      <Button disabled={tick <= 0} onClick={() => studio.dispatch({ type: 'seek', tick: Math.max(0, start - bar) })}>Previous bar</Button>
      <b>Bar {tick + 1}</b>
      <Button disabled={tick >= maxBar - 1} onClick={() => studio.dispatch({ type: 'seek', tick: start + bar })}>Next bar</Button>
    </div>
    <div className="practice-row">
      <span>Speed</span>
      <Chooser label="Practice speed" options={speeds.map(value => ({ value, label: `${value}%` }))} value={speed}
        onChange={n => studio.dispatch({ type: 'setTempo', bpm: original * n / 100 })} />
    </div>
    <div className="practice-row">
      <Button edge="start" disabled={speed === 100} onClick={() => setOriginal(project.tempo)}>Make this tempo 100%</Button>
      <Button variant="switch" on={project.cycle.on} disabled={start + bar > MAX_TICK} onClick={() => studio.dispatch({ type: 'setCycle', cycle: { on: !project.cycle.on, start, end: Math.min(MAX_TICK, start + bar) } })}>Loop bar</Button>
      <Button variant="switch" on={project.metronome.on} onClick={() => studio.dispatch({ type: 'setMetronome', metronome: { ...project.metronome, on: !project.metronome.on } })}>Click</Button>
    </div>
    <div className="practice-row">
      <span id="practice-part">Part</span>
      <MenuButton id="practice-part-now" aria-labelledby="practice-part practice-part-now" label="Part"
        items={tracks.map(t => ({ label: t.name, checked: t.id === track.id, onSelect: () => setPart(t.id) }))}>{track.name}</MenuButton>
    </div>
    <div className="practice-row">
      <Button variant="switch" on={track.mix.mute} onClick={() => studio.dispatch({ type: 'setMix', track: track.id, mix: { ...track.mix, mute: !track.mix.mute } })}>Mute part</Button>
      <Button variant="switch" on={track.mix.solo} onClick={() => studio.dispatch({ type: 'setMix', track: track.id, mix: { ...track.mix, solo: !track.mix.solo } })}>Solo part</Button>
      <Button onClick={() => studio.dispatch({ type: 'armTrack', track: track.id })}>Play with this sound</Button>
    </div>
    <p className="hint">Notes starting in this bar (up to 64). Select a note to go to it. Arrange has the complete score.</p>
    {notes.length ? <div className="practice-notes">{notes.map((n,i) => <Button key={i} onClick={() => studio.dispatch({ type: 'seek', tick: n.at })} title={`Go to ${keyName(n.key)}`}>{keyName(n.key)}</Button>)}</div> : <p>No notes start here.</p>}
  </div>;
}
