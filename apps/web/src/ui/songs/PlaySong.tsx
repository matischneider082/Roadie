import { useEffect, useEffectEvent, useRef, useState } from 'react';
import { useStudio } from '../../core/react';
import { SongPractice, type PracticeChart, type PracticeProgress, type PracticeSettings, type PracticeSong } from '../../core/songPractice';
import type { SavedSong } from '../../core/studio';
import { Button, Icon, Row } from '../controls';
import { isField, keysOctave, surface, typing } from '../frame/state';
import { Surface } from '../play/Surface';
import { SongHighway } from './SongHighway';
import { lastBar, LEVELS, SongSetup, type SetupOptions } from './SongSetup';
import { applyCorrections, defaultCorrections, loadCorrections, readLocal, saveBest, writeLocal } from './playSongStorage';
import './play-song.css';

const HITS = ['Blinding Lights', 'Uptown Funk', 'Seven Nation Army'];
type Hit = { name: string; artist: string };

const DEFAULTS: PracticeSettings = { part: 0, level: 1, speed: 100, guide: 0.65, first: 1, last: 0 };
const ACCEPTED = '.roadie.json,.json,.mid,.midi,.mp3,.wav';
const INITIAL: PracticeProgress = { hits: 0, total: 0, streak: 0, best: 0, accuracy: 0, feedback: '', weak: 1 };

interface Run {
  chart: PracticeChart;
  settings: PracticeSettings;
  canRepeat: boolean;
}

type Result = { progress: PracticeProgress; best: number; improved: boolean; run: Run };
type Page = 'songs' | 'setup' | 'run' | 'results';

export function PlaySong({ onExit }: { onExit: () => void }) {
  const studio = useStudio();
  const [practice] = useState(() => new SongPractice(studio));
  const [hits] = useState(() => HITS.flatMap((name) => {
    const entry = studio.catalog.songs.find(({ title }) => title === name);
    return entry ? [{ name, artist: entry.artist }] : [];
  }));
  const [page, setPage] = useState<Page>('songs');
  const [songs, setSongs] = useState<SavedSong[]>([]);
  const [song, setSong] = useState<PracticeSong | null>(null);
  const [artist, setArtist] = useState('');
  const [edits, setEdits] = useState<ReturnType<typeof defaultCorrections> | null>(null);
  const [settings, setSettings] = useState(DEFAULTS);
  const [options, setOptions] = useState<SetupOptions>(() => {
    const saved = readLocal<number>('input', 'latency');
    return { repeat: false, input: 'instrument', latency: Number.isFinite(saved) ? Math.max(-200, Math.min(300, saved!)) : 0 };
  });
  const [run, setRun] = useState<Run | null>(null);
  const [result, setResult] = useState<Result | null>(null);
  const [paused, setPaused] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const generation = useRef(0);
  const mounted = useRef(false);
  const filePicker = useRef<HTMLInputElement>(null);
  const requestedHit = useRef<Hit | null>(null);
  const root = useRef<HTMLElement>(null);
  const initialTyping = useRef(typing.get());
  const initialOctave = useRef(keysOctave.get());
  const initialSurface = useRef(surface.get());

  const chooseFile = (hit: Hit | null = null) => {
    requestedHit.current = hit;
    filePicker.current?.click();
  };

  useEffect(() => {
    mounted.current = true;
    let alive = true;
    void studio.listSaved().then(
      (list) => { if (alive) setSongs(list.filter(({ id }) => id !== studio.currentSong)); },
      () => { if (alive) setError('Saved songs could not be listed. You can still open a file.'); },
    );
    return () => {
      alive = false;
      mounted.current = false;
      generation.current++;
      // The development effect replay mounts the same controller again.
      queueMicrotask(() => {
        if (mounted.current) return;
        practice.dispose();
        typing.set(initialTyping.current);
        keysOctave.set(initialOctave.current);
        surface.set(initialSurface.current);
      });
    };
  }, [practice, studio]);

  // Screen changes bring keyboard focus and scrolling to the new heading.
  useEffect(() => {
    const element = root.current;
    element?.scrollTo(0, 0);
    element?.querySelector<HTMLElement>('h1')?.focus({ preventScroll: true });
  }, [page]);

  const abort = () => {
    generation.current++;
    practice.cancel();
    setBusy(false);
  };

  const backToSongs = () => {
    abort();
    practice.stop();
    setPage('songs');
    setRun(null);
    setPaused(false);
    setError('');
  };

  const selectSong = async (load: () => Promise<PracticeSong>, hit: Hit | null = null) => {
    abort();
    const pending = generation.current;
    setError('');
    setBusy(true);
    try {
      const selected = await load();
      if (generation.current !== pending) return;
      if (hit && !simplify(selected.name).includes(simplify(hit.name))) {
        setError(`Choose your own copy of ${hit.name} to play this selection. To play a different song, choose Open a file.`);
        return;
      }
      setSong(selected);
      setArtist(hit?.artist ?? '');
      setEdits(loadCorrections(selected));
      const part = Math.max(0, selected.parts.findIndex(({ notes }) => notes.length > 0));
      setSettings({ ...DEFAULTS, part, level: selected.parts[part]?.notes.length ? DEFAULTS.level : 0 });
      setOptions((previous) => ({ ...previous, repeat: false }));
      setPage('setup');
    } catch (failure) {
      if (generation.current === pending) setError(messageOf(failure, 'That song could not be opened.'));
    } finally {
      if (generation.current === pending) setBusy(false);
    }
  };

  const start = async (selected: PracticeSettings, canRepeat = true) => {
    if (!song || !edits) return;
    const pending = ++generation.current;
    setBusy(true);
    setError('');
    setPaused(false);
    const max = lastBar(song, edits);
    const first = Math.min(selected.first, max);
    const level = options.input === 'mic' ? Math.min(1, selected.level) : selected.level;
    const ready = { ...selected, first, level, last: selected.last ? Math.max(first, Math.min(max, selected.last)) : 0 };
    try {
      const chart = await practice.start(applyCorrections(song, edits), ready, options.input === 'mic', options.latency);
      if (generation.current !== pending) return;
      typing.set(options.input === 'typing');
      const pitches = new Set(chart.cues.flatMap(({ keys }) => keys));
      if (options.input === 'typing' || (page !== 'run' && [...pitches].some((key) => !studio.placeOnNeck(key, 3)))) {
        if (surface.get() !== 'keys') {
          const firstKey = chart.cues.find(({ keys }) => keys.length > 0)?.keys[0];
          if (firstKey !== undefined) keysOctave.set(Math.min(6, Math.max(1, Math.floor(firstKey / 12) - 1)));
        }
        surface.set('keys');
      }
      setRun({ chart, settings: ready, canRepeat });
      setPage('run');
    } catch (failure) {
      if (generation.current === pending) {
        practice.stop();
        setError(messageOf(failure, 'Could not start this song.'));
        setPage('setup');
      }
    } finally {
      if (generation.current === pending) setBusy(false);
    }
  };

  const togglePause = async () => {
    if (busy) return;
    if (!paused) {
      practice.pause();
      setPaused(true);
      return;
    }
    const pending = ++generation.current;
    setBusy(true);
    try {
      await practice.resume();
      if (generation.current === pending) {
        setPaused(false);
        setError('');
      }
    } catch (failure) {
      if (generation.current === pending) setError(messageOf(failure, 'Could not resume this song.'));
    } finally {
      if (generation.current === pending) setBusy(false);
    }
  };

  const finish = (finished: Run, allowRepeat: boolean) => {
    if (!song) return;
    const progress = practice.progress();
    practice.stop();
    if (allowRepeat && finished.canRepeat && options.repeat) {
      void start(finished.settings);
      return;
    }
    const score = allowRepeat ? saveBest(song, finished.settings, { accuracy: progress.accuracy, streak: progress.best }) : undefined;
    setResult({ progress, best: score?.best.accuracy ?? 0, improved: score?.improved ?? false, run: finished });
    setPage('results');
  };

  const onKey = useEffectEvent((event: KeyboardEvent) => {
    if (event.defaultPrevented || isField(event.target)) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      if (page === 'run' && !paused) void togglePause();
      else if (page === 'songs') onExit();
      else backToSongs();
      return;
    }
    if (page === 'run' && run?.settings.level === 0 && !busy && !paused && event.code === 'Space' &&
      !event.repeat && !(event.target instanceof HTMLElement && event.target.closest('button'))) {
      event.preventDefault();
      practice.tap();
    }
  });
  useEffect(() => {
    const key = (event: KeyboardEvent) => onKey(event);
    window.addEventListener('keydown', key);
    return () => window.removeEventListener('keydown', key);
  }, []);

  return (
    <main className="stage-player" ref={root} data-song-typing={page === 'run' && !paused && !busy && options.input === 'typing' ? '' : undefined}>
      {page === 'songs' && <section className="stage-page" aria-labelledby="stage-title">
        <header className="stage-page-header">
          <Button icon="left" aria-label="Back to Song menu" onClick={onExit} />
          <h1 id="stage-title" tabIndex={-1}>Play a song</h1>
        </header>
        <section className="stage-sources" aria-labelledby="stage-your-music">
          <h2 id="stage-your-music">Your music</h2>
          <div className="stage-source-list">
            <Row icon="note" disabled={busy} onClick={() => void selectSong(() => practice.current())}>Current song</Row>
            <Row icon="folder" detail="Roadie, MIDI, MP3 or WAV" disabled={busy} onClick={() => chooseFile()}>Open a file</Row>
            {songs.length > 0 && <details>
              <summary>Your saved songs</summary>
              {songs.map(({ id, name }) => (
                <Row key={id} icon="note" disabled={busy} onClick={() => void selectSong(() => practice.saved(id))}>{name}</Row>
              ))}
            </details>}
          </div>
          {busy && <div className="stage-settings-row">
            <p role="status">Reading your song on this device…</p>
            <Button onClick={abort}>Cancel import</Button>
          </div>}
          {error && <p className="problem" role="alert">{error}</p>}
        </section>
        {hits.length > 0 && <section className="stage-sources" aria-labelledby="stage-hits">
          <h2 id="stage-hits">Try a hit</h2>
          <p className="stage-subtle">Choose your own file to play.</p>
          <div className="stage-source-list">
            {hits.map((hit) => (
              <Row key={hit.name} detail={hit.artist} end={<Icon name="folder" />} disabled={busy}
                onClick={() => chooseFile(hit)}>{hit.name}</Row>
            ))}
          </div>
        </section>}
        <p className="stage-footnote stage-subtle">Your music stays on this device.</p>
      </section>}
      <input ref={filePicker} type="file" accept={ACCEPTED} aria-label="Song file from this device" hidden
        onChange={(event) => {
          const file = event.currentTarget.files?.[0];
          const hit = requestedHit.current;
          event.currentTarget.value = '';
          requestedHit.current = null;
          if (file) void selectSong(() => practice.open(file, hit?.name), hit);
        }} />
      {page === 'setup' && song && edits && <SongSetup song={song} settings={settings} options={options} edits={edits}
        onSettings={setSettings} onOptions={(next) => {
          setOptions(next);
          writeLocal('input', 'latency', next.latency);
          if (next.input === 'mic') setSettings((previous) => ({ ...previous, level: Math.min(1, previous.level) }));
        }}
        onEdits={(next) => { setEdits(next); writeLocal('chart', song.id, next); }}
        onReset={() => { setEdits(defaultCorrections(song)); writeLocal('chart', song.id, null); }}
        onStart={() => void start(settings)} onBack={backToSongs} error={error} busy={busy} />}
      {page === 'run' && run && song && <Performance key={run.chart.countIn + ':' + run.chart.duration}
        song={song} artist={artist} run={run} practice={practice}
        paused={paused} busy={busy} error={error}
        onBack={backToSongs} onPause={() => void togglePause()} onFinish={(repeat) => finish(run, repeat)}
        onInputLost={(reason) => {
          practice.pause();
          setPaused(true);
          setError(reason);
        }} onSettings={() => {
          abort();
          practice.stop();
          setRun(null);
          setPaused(false);
          setError('');
          setPage('setup');
        }} />}
      {page === 'results' && result && song && edits && <Results song={song} result={result} maxBar={lastBar(song, edits)}
        onBack={backToSongs} onRetry={(span) => void start(span, false)} busy={busy} />}
    </main>
  );
}

// Keep one pause toggle mounted so resuming does not move the player's target or keyboard focus.
function Performance({ song, artist, run, practice, paused, busy, error, onBack, onPause, onFinish, onSettings, onInputLost }: {
  song: PracticeSong;
  artist: string;
  run: Run;
  practice: SongPractice;
  paused: boolean;
  busy: boolean;
  error: string;
  onBack: () => void;
  onPause: () => void;
  onFinish: (repeat: boolean) => void;
  onSettings: () => void;
  onInputLost: (reason: string) => void;
}) {
  // Read the practice clock so the position and count-in stay in step with the notes.
  const { chart, settings } = run;
  const [now, setNow] = useState(() => practice.time());
  const [progress, setProgress] = useState(INITIAL);
  const onDone = useEffectEvent(() => onFinish(true));
  const onLost = useEffectEvent((reason: string) => onInputLost(reason));
  const elapsed = Math.max(0, now - chart.countIn);
  const fraction = Math.min(1, elapsed / Math.max(0.001, chart.duration - chart.countIn));
  const beatTime = chart.bar / song.beats;
  const bar = settings.first + Math.floor(elapsed / chart.bar);
  const beat = Math.min(song.beats, Math.floor((elapsed % chart.bar) / beatTime) + 1);
  const count = Math.ceil((chart.countIn - now) / beatTime);

  useEffect(() => {
    if (paused || busy) return;
    let frame = 0;
    let last = -Infinity;
    const update = (stamp: number) => {
      const time = practice.time();
      if (practice.error) { onLost(practice.error); return; }
      if (time >= chart.duration) { onDone(); return; }
      if (stamp - last >= 42) {
        setNow(time);
        setProgress(practice.progress());
        last = stamp;
      }
      frame = requestAnimationFrame(update);
    };
    frame = requestAnimationFrame(update);
    return () => cancelAnimationFrame(frame);
  }, [practice, chart, paused, busy]);

  return (
    <section className="stage-run" aria-labelledby="stage-run-title">
      <header className="stage-run-header">
        <Button icon="left" aria-label="Songs" onClick={onBack}><span className="stage-button-text">Songs</span></Button>
        <div className="stage-run-name">
          <h1 id="stage-run-title" tabIndex={-1}>{song.name}</h1>
          {artist && <span className="stage-run-artist stage-subtle">{artist}</span>}
        </div>
        <p className="stage-run-options">{LEVELS[settings.level]} <span aria-hidden="true">·</span> {settings.speed}%</p>
        <Button className="stage-toggle" variant={paused ? 'answer' : 'deed'} icon={paused ? 'play' : undefined}
          aria-label={paused ? 'Resume' : 'Pause'} onClick={onPause} disabled={busy}>
          {!paused && <span className="stage-pause-icon" aria-hidden="true" />}
          <span className="stage-button-text">{paused ? 'Resume' : 'Pause'}</span>
        </Button>
      </header>
      <ProgressBar value={fraction} />
      <div className="stage-run-status">
        <b className="stage-run-position" aria-label={`Bar ${bar}, beat ${beat}`}>{bar}.{beat}</b>
        <span className="stage-subtle">{paused ? 'Paused' : count > 0 ? 'Get ready' : practice.inputHint || progress.feedback || 'Play along'}</span>
        <span className="stage-streak">{progress.streak} <span className="stage-subtle">in a row</span></span>
      </div>
      <div className="stage-highway">
        <SongHighway chart={chart} practice={practice} beats={song.beats} rhythm={settings.level === 0} />
        {count > 0 && !paused && !busy && <div className="stage-timeline-actions stage-count-overlay">
          <output className="stage-count" aria-label="Count-in">{count}</output>
        </div>}
        {(paused || busy) && <div className="stage-timeline-actions">
          {error && <p className="problem" role="alert">{error}</p>}
          {busy ? <p role="status">Getting ready…</p> : <>
            <Button onClick={onSettings}>Song settings</Button>
            <Button onClick={() => onFinish(false)}>Finish this run</Button>
          </>}
        </div>}
      </div>
      {settings.level === 0 && <div className="stage-rhythm">
        <Button onPointerDown={(event) => { if (event.button === 0) practice.tap(); }}
          onClick={(event) => { if (event.detail === 0) practice.tap(); }}
          disabled={paused || busy} aria-label="Tap a beat (Space)">Tap a beat</Button>
      </div>}
      <Surface hasLessons={false} focused />
    </section>
  );
}

function ProgressBar({ value, label = 'Song progress' }: { value: number; label?: string }) {
  return <div className="stage-progress" role="progressbar" aria-label={label} aria-valuenow={Math.round(value * 100)}>
    <span style={{ transform: `scaleX(${value})` }} />
  </div>;
}

function Results({ song, result, maxBar, onBack, onRetry, busy }: {
  song: PracticeSong;
  result: Result;
  maxBar: number;
  onBack: () => void;
  onRetry: (settings: PracticeSettings) => void;
  busy: boolean;
}) {
  const { progress, run, best, improved } = result;
  const first = Math.min(Math.max(progress.weak, run.settings.first), maxBar);
  const last = Math.min(maxBar, run.settings.last || maxBar, first + 3);
  return (
    <section className="stage-page stage-results" aria-labelledby="stage-result-title">
      <header className="stage-page-header">
        <Button icon="left" onClick={onBack}>Songs</Button>
      </header>
      <div className="stage-results-title">
        <h1 id="stage-result-title" tabIndex={-1}>{song.name}</h1>
        <ProgressBar label="Accuracy" value={progress.accuracy / 100} />
        <p className="stage-subtle">{LEVELS[run.settings.level]} · {run.settings.speed}% speed</p>
      </div>
      <div className="stage-results-score">
        <strong>{Math.round(progress.accuracy)}%</strong>
        <span className="stage-subtle">accuracy</span>
        <small>{improved ? 'Best run so far' : best > 0 ? `Personal best ${Math.round(best)}%` : 'Run complete'}</small>
        <b>{progress.best} in a row</b>
      </div>
      <div className="stage-turn-options">
        {progress.total > 0 && last >= first && <Button icon="redo" disabled={busy}
          onClick={() => onRetry({ ...run.settings, first, last })}>
          {first === last ? `Practise bar ${first}` : `Practise bars ${first}–${last}`}
        </Button>}
        {progress.accuracy < 80 && run.settings.level > 0 && <Button disabled={busy}
          onClick={() => onRetry({ ...run.settings, level: 0 })}>Switch to Rhythm</Button>}
        {progress.accuracy >= 85 && run.settings.speed <= 105 && <Button disabled={busy}
          onClick={() => onRetry({ ...run.settings, speed: run.settings.speed + 5 })}>Play at {run.settings.speed + 5}%</Button>}
      </div>
      {busy && <p role="status">Getting ready…</p>}
      <div className="stage-actions">
        <Button variant="second" onClick={onBack}>Next song</Button>
        <Button variant="answer" disabled={busy} onClick={() => onRetry(run.settings)}>Play again</Button>
      </div>
    </section>
  );
}

function simplify(text: string): string {
  return text.toLowerCase().replace(/[^a-z0-9]/g, '');
}

function messageOf(failure: unknown, fallback: string): string {
  return failure instanceof Error ? failure.message : fallback;
}
