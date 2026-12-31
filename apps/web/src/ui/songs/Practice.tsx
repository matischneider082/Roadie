import { lazy, Suspense, useEffect, useRef, useState } from 'react';
import { useStudio, useView } from '../../core/react';
import { barTicks, keyName } from '../../core/music';
import { importPracticeFile } from '../../core/practiceFiles';
import { scoreProject, type ImportedScore, MAX_TICK } from '../../core/practiceImport';
import { Button } from '../controls';
import { useStatus } from '../frame/useStatus';
import { setSelection } from '../selection';

const LocalPdf = lazy(async () => ({ default: (await import('./LocalPdf')).LocalPdf }));
const MAX_PDF = 25 * 1024 * 1024;
const MAX_TEXT = 256 * 1024;

/** Imported files remain in this browser, and the original is never included in a preset. */
export function Practice({ onOpened }: { onOpened: () => void }) {
  const studio = useStudio();
  const picker = useRef<HTMLInputElement>(null);
  const pending = useRef<AbortController | null>(null);
  const [score, setScore] = useState<ImportedScore | null>(null);
  const [selected, setSelected] = useState<number[]>([]);
  const [pdf, setPdf] = useState<File | null>(null);
  const [text, setText] = useState('');
  const [showText, setShowText] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const title = useRef<HTMLHeadingElement>(null);
  useEffect(() => () => pending.current?.abort(), []);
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
    setScore(null); setPdf(null); setText(''); setShowText(false); setError(''); setBusy(true);
    try {
      const extension = file.name.split('.').pop()?.toLowerCase();
      if (extension === 'pdf') {
        if (file.size > MAX_PDF) throw new Error('PDFs must be 25 MB or smaller.');
        setPdf(file);
      } else if (extension === 'txt' || extension === 'tab') {
        if (file.size > MAX_TEXT) throw new Error('Text tabs must be 256 KB or smaller.');
        const value = await file.text();
        if (!controller.signal.aborted) { setText(value); setShowText(true); }
      } else if (['mid', 'midi', 'gp3', 'gp4', 'gp5', 'gp', 'gpx', 'xml', 'musicxml', 'mxl'].includes(extension || '')) {
        const parsed = await importPracticeFile(file, controller.signal);
        if (!controller.signal.aborted) { setScore(parsed); setSelected(parsed.parts.map((_, i) => i)); }
      } else throw new Error('Choose a PDF, text tab, MIDI, Guitar Pro or MusicXML file.');
    } catch (e) {
      if (!controller.signal.aborted) setError(e instanceof Error ? e.message : 'Could not open this file.');
    } finally {
      if (!controller.signal.aborted) setBusy(false);
    }
  };
  // Keep the score available when a pending take stops the switch.
  const apply = async () => {
    if (!score || studio.jam || studio.status.state !== 'stopped' || studio.view.tuner) return;
    try {
      const project = scoreProject(score, studio.catalog.patches, selected);
      const opened = await studio.replaceSong({ type: 'loadProject', json: JSON.stringify(project) });
      if (!opened) throw new Error(studio.view.notice || 'Could not open the score.');
      setScore(null);
      setSelection({ view: 'arrange' });
      onOpened();
    } catch (e) { setError(e instanceof Error ? e.message : 'Could not open the score.'); }
  };
  const stopped = useStatus(s => s.state === 'stopped');
  const tuner = useView(v => v.tuner);
  return (
    <section className="score-import">
      <p className="hint">Open a file you have permission to use. Import runs on this device. Keep imported songs private unless you have rights to share them.</p>
      <div className="practice-row">
        <Button icon="folder" disabled={busy} onClick={() => picker.current?.click()}>Choose a score</Button>
        <Button onClick={() => { pending.current?.abort(); setBusy(false); setScore(null); setPdf(null); setError(''); setShowText(true); }}>Paste a tab</Button>
        {busy && <Button onClick={() => { pending.current?.abort(); setBusy(false); }}>Cancel import</Button>}
      </div>
      <input ref={picker} type="file" hidden aria-label="Local score file"
        accept=".mid,.midi,.gp3,.gp4,.gp5,.gpx,.gp,.musicxml,.xml,.mxl,.pdf,.txt,.tab"
        onChange={e => { const file = e.currentTarget.files?.[0]; e.currentTarget.value = ''; if (file) void open(file); }} />
      <p className="hint">Guitar Pro, MusicXML and MIDI become editable tracks. PDF and text are read-only references. For a web page, paste text you are allowed to use; Roadie does not fetch or scrape the page.</p>
      {error && <p role="alert" className="problem">{error}</p>}
      {busy && <p role="status">Reading score on this device…</p>}
      {pdf && <Suspense fallback={<p role="status">Loading PDF reader…</p>}><LocalPdf file={pdf}/></Suspense>}
      {showText && <label className="practice-label">Tab text (not played automatically)
        <textarea rows={8} className="practice-tab" value={text} maxLength={MAX_TEXT} onChange={e => setText(e.currentTarget.value)} spellCheck={false} />
        <Button onClick={() => { setShowText(false); setText(''); }}>Clear reference</Button>
      </label>}
      {score && <div className="practice-preview">
        <h3 ref={title} tabIndex={-1}>{score.name}</h3>
        <p>{Math.round(score.tempo)} BPM · {score.timeSig.num}/{score.timeSig.den} · {score.parts.length} parts</p>
        {score.parts.map((part, i) => <label key={i} className="practice-part">
          <input type="checkbox" checked={selected.includes(i)} onChange={e => { const checked = e.currentTarget.checked; setSelected(old => checked ? [...old, i] : old.filter(n => n !== i)); }} />
          <span>{part.name} · {part.category} · {part.notes.length} notes</span>
        </label>)}
        {score.warnings.length > 0 && <ul className="hint">{score.warnings.map(warning => <li key={warning}>{warning}</li>)}</ul>}
        <p className="hint">Opening creates a new local song using matching factory sounds. The previous song stays in Your songs; its undo history does not.</p>
        <Button variant="answer" disabled={!selected.length || !stopped || tuner || !!studio.jam} onClick={apply}>Open {selected.length} selected parts in Arrange</Button>
        <Button onClick={() => setScore(null)}>Discard import</Button>
      </div>}
    </section>
  );
}

export function PracticeControls() {
  const studio = useStudio();
  const project = useView(v => v.project);
  const playing = useStatus(s => s.state);
  const tick = useStatus(s => Math.floor(s.tick / barTicks(project.timeSig)));
  const [original, setOriginal] = useState(project.tempo);
  const [part, setPart] = useState(0);
  const tracks = project.tracks.filter(t => t.regions.some(r => r.notes.length));
  const track = tracks.find(t => t.id === part) ?? tracks[0];
  if (!track) return null;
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
  return <div className="practice-controls">
    <div className="practice-row">
      <Button icon={playing === 'stopped' ? 'play' : 'stop'} onClick={() => studio.dispatch({ type: 'playStop' })}>{playing === 'stopped' ? 'Play' : 'Stop'}</Button>
      <Button disabled={tick <= 0} onClick={() => studio.dispatch({ type: 'seek', tick: Math.max(0, start - bar) })}>Previous bar</Button>
      <b>Bar {tick + 1}</b>
      <Button disabled={tick >= maxBar - 1} onClick={() => studio.dispatch({ type: 'seek', tick: start + bar })}>Next bar</Button>
    </div>
    <div className="practice-row">
      <label>Speed <select aria-label="Practice speed" value={Math.round(project.tempo * 100 / original)} onChange={e => studio.dispatch({ type: 'setTempo', bpm: Math.max(30, Math.min(300, original * Number(e.currentTarget.value) / 100)) })}>
        {[25,50,75,100,125,150,Math.round(project.tempo * 100 / original)].filter((n,i,a) => a.indexOf(n) === i).sort((a,b)=>a-b).map(n => <option key={n} value={n}>{n}%</option>)}
      </select></label>
      <Button onClick={() => setOriginal(project.tempo)}>Use current BPM as base</Button>
      <Button variant="switch" on={project.cycle.on} disabled={start + bar > MAX_TICK} onClick={() => studio.dispatch({ type: 'setCycle', cycle: { on: !project.cycle.on, start, end: Math.min(MAX_TICK, start + bar) } })}>Loop bar</Button>
      <Button variant="switch" on={project.metronome.on} onClick={() => studio.dispatch({ type: 'setMetronome', metronome: { ...project.metronome, on: !project.metronome.on } })}>Click</Button>
    </div>
    <label>Part <select value={track.id} onChange={e => setPart(Number(e.currentTarget.value))}>{tracks.map(t => <option value={t.id} key={t.id}>{t.name}</option>)}</select></label>
    <div className="practice-row">
      <Button variant="switch" on={track.mix.mute} onClick={() => studio.dispatch({ type: 'setMix', track: track.id, mix: { ...track.mix, mute: !track.mix.mute } })}>Mute part</Button>
      <Button variant="switch" on={track.mix.solo} onClick={() => studio.dispatch({ type: 'setMix', track: track.id, mix: { ...track.mix, solo: !track.mix.solo } })}>Solo part</Button>
      <Button onClick={() => studio.dispatch({ type: 'armTrack', track: track.id })}>Play with this sound</Button>
    </div>
    <p className="hint">Notes starting in this bar (up to 64). Select a note to seek to it. Arrange has the complete score.</p>
    <div className="practice-notes">{notes.length ? notes.map((n,i) => <button type="button" key={i} onClick={() => studio.dispatch({ type: 'seek', tick: n.at })} title={`Seek to ${keyName(n.key)}`}>{keyName(n.key)}</button>) : <span>No notes start here.</span>}</div>
  </div>;
}
