import { useEffect, useEffectEvent, useLayoutEffect, useMemo, useRef, useState, type ReactNode, type RefObject } from 'react';
import type { SessionView } from '../../core/model';
import { barTicks, keyName } from '../../core/music';
import { useLink, useStudio, useView } from '../../core/react';
import {
  LATENCY, SongPractice, type Fitted, type PracticeChart, type PracticeProgress, type PracticeSettings, type PracticeSong, type Reach,
} from '../../core/songPractice';
import type { SavedSong } from '../../core/studio';
import { Button, Icon, lengthOf, Row } from '../controls';
import { isField, keysOctave, surface, typing } from '../frame/state';
import { pianoKeys } from '../play/keyShape';
import { BAND } from '../play/Neck';
import { neckShape } from '../play/neckShape';
import { Surface } from '../play/Surface';
import { savedWhen } from './savedWhen';
import { SongHighway, useDue } from './SongHighway';
import { barsOf, barWords, GuideLink, lastBar, LEVELS, loopWords, messageOf, SongSetup, WAYS, type SetupOptions } from './SongSetup';
import {
  applyCorrections, defaultCorrections, dropCorrections, dropped, loadCorrections, loadInput, loadSettings, readLocal,
  saveBest, saveCorrections, saveSettings, writeLocal, type Corrections, type Way,
} from './playSongStorage';
import './play-song.css';

const HITS = ['Blinding Lights', 'Uptown Funk', 'Seven Nation Army'];
type Hit = { name: string; artist: string };

const EXAMPLE = 'Slow soul';
const DEFAULTS: PracticeSettings = { part: 0, level: 1, speed: 100, guide: 0.65, first: 1, last: 0 };
const ACCEPTED = '.roadie.json,.json,.mid,.midi,.mp3,.wav';
const INITIAL: PracticeProgress = { hits: 0, total: 0, streak: 0, best: 0, accuracy: 0, feedback: '', weak: 1 };
const SLOWER = 20;
const FASTER = 5;

interface Run {
  chart: PracticeChart;
  settings: PracticeSettings;
  /** What it is a detour from: some bars of it, slower or in Rhythm. */
  from?: PracticeSettings;
  loops: boolean;
  /** Of a loop: those in which something was played. */
  rounds?: { count: number; last: PracticeProgress; best: number };
}

interface Result {
  run: Run;
  progress: PracticeProgress;
  /** `unplayed`: no note had been due. `silent`: they had, but none was heard. */
  outcome: 'unplayed' | 'silent' | 'stopped' | 'rounds' | 'whole';
  /** Where it was stopped. */
  bar: number;
  best?: { accuracy: number; improved: boolean };
}
type Page = 'songs' | 'setup' | 'run' | 'results';
/** The part of the list where the last choice was made, and where its answer belongs. */
type Place = 'ready' | 'file' | 'hits';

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
  const [edits, setEdits] = useState<Corrections | null>(null);
  const [gone, setGone] = useState<Corrections>();
  const [settings, setSettings] = useState(DEFAULTS);
  const [options, setOptions] = useState<SetupOptions>(() => {
    const saved = readLocal<number>('input', 'latency');
    return { repeat: false, input: loadInput(), latency: Number.isFinite(saved) ? Math.max(LATENCY.min, Math.min(LATENCY.max, saved!)) : 0 };
  });
  const [run, setRun] = useState<Run | null>(null);
  const [result, setResult] = useState<Result | null>(null);
  const [paused, setPaused] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [place, setPlace] = useState<Place>('ready');
  const [unsure, setUnsure] = useState<{ song: PracticeSong; hit: Hit } | null>(null);
  const generation = useRef(0);
  const mounted = useRef(false);
  const filePicker = useRef<HTMLInputElement>(null);
  const requestedHit = useRef<Hit | null>(null);
  const root = useRef<HTMLElement>(null);
  const initialTyping = useRef(typing.get());
  const initialOctave = useRef(keysOctave.get());
  const initialSurface = useRef(surface.get());
  const maxBar = song && edits ? lastBar(song, edits) : 1;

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

  const leaveRun = (next: Page) => {
    abort();
    practice.stop();
    setPage(next);
    setRun(null);
    setPaused(false);
    setError('');
    setUnsure(null);
  };
  const backToSongs = () => leaveRun('songs');

  const selectSong = async (at: Place, load: () => Promise<PracticeSong>, hit: Hit | null = null) => {
    abort();
    const pending = generation.current;
    setPlace(at);
    setError('');
    setUnsure(null);
    setBusy(true);
    try {
      const selected = await load();
      if (generation.current !== pending) return;
      if (hit && !simplify(selected.name).includes(simplify(hit.name))) setUnsure({ song: selected, hit });
      else setUp(selected, hit);
    } catch (failure) {
      if (generation.current === pending) setError(messageOf(failure, 'That song could not be opened.'));
    } finally {
      if (generation.current === pending) setBusy(false);
    }
  };

  const setUp = (selected: PracticeSong, hit: Hit | null) => {
    const corrections = loadCorrections(selected);
    const played = loadSettings(selected, lastBar(selected, corrections));
    setSong(selected);
    setArtist(hit?.artist ?? '');
    setEdits(corrections);
    setGone(dropped(selected));
    setSettings(playable(played.settings, options.input));
    setOptions((previous) => ({ ...previous, repeat: played.repeat }));
    setUnsure(null);
    setPage('setup');
  };

  /** What is chosen for a song is kept with it, so that leaving it costs nothing. */
  const choose = (nextSettings: PracticeSettings, nextOptions: SetupOptions) => {
    const chosen = playable(nextSettings, nextOptions.input);
    setSettings(chosen);
    setOptions(nextOptions);
    writeLocal('input', 'latency', nextOptions.latency);
    writeLocal('input', 'with', nextOptions.input);
    if (song) saveSettings(song, { settings: chosen, repeat: nextOptions.repeat });
  };

  const start = async (selected: PracticeSettings, from?: PracticeSettings) => {
    if (!song || !edits) return;
    const pending = ++generation.current;
    setBusy(true);
    setError('');
    const [first, last] = barsOf(selected, maxBar);
    const ready = { ...playable(selected, options.input), first, last: last === maxBar ? 0 : last };
    try {
      const chart = await practice.start(applyCorrections(song, edits), ready, options.input === 'mic', options.latency);
      if (generation.current !== pending) return;
      typing.set(options.input === 'typing');
      if (options.input === 'typing') surface.set('keys');
      setRun({ chart, settings: ready, from, loops: options.repeat && !from });
      setPaused(false);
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

  const finish = (finished: Run, isStopped: boolean) => {
    if (!song) return;
    const { settings: played, chart, loops, rounds } = finished;
    const progress = practice.progress();
    const isHeard = practice.heard > 0;
    const score = () => saveBest(song, played, { accuracy: progress.accuracy, streak: progress.best });
    if (loops && !isStopped) {
      const next = isHeard ? { count: (rounds?.count ?? 0) + 1, last: progress, best: score().best.accuracy } : rounds;
      practice.again();
      setRun({ ...finished, rounds: next });
      return;
    }
    const { bar } = positionIn(finished, maxBar, song.beats, practice);
    const isDue = progress.hits > 0 || practice.isOver(chart.cues[0]!.time);
    practice.stop();
    const end = (outcome: Result['outcome'], more: Partial<Result> = {}) => setResult({ run: finished, progress, outcome, bar, ...more });
    if (rounds) end('rounds', { progress: rounds.last });
    else if (!isDue) end('unplayed');
    else if (!isHeard) end('silent');
    else if (isStopped) end('stopped');
    else {
      const { best, improved } = score();
      end('whole', { best: { accuracy: best.accuracy, improved } });
    }
    setPage('results');
  };

  const onKey = useEffectEvent((event: KeyboardEvent) => {
    if (event.defaultPrevented || isField(event.target)) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      if (page === 'run') void togglePause();
      else if (page === 'songs') onExit();
      else backToSongs();
      return;
    }
    const button = event.target instanceof HTMLElement ? event.target.closest('button') : null;
    if (event.code === 'Space' && page === 'run' && run?.settings.level === 0 && !paused && (!button || button.matches('.stage-tap'))) {
      event.preventDefault();
      if (!event.repeat) practice.tap();
    }
  });
  useEffect(() => {
    const key = (event: KeyboardEvent) => onKey(event);
    window.addEventListener('keydown', key);
    return () => window.removeEventListener('keydown', key);
  }, []);

  const answer = <>
    {busy && <Reading onCancel={abort} />}
    {error && <p className="problem" role="alert" ref={bringIntoSight}>{error}</p>}
    {unsure && <div className="stage-question" ref={bringIntoSight}>
      <p role="alert">This file is called “{unsure.song.name}”. Is it your copy of {unsure.hit.name}?</p>
      <Button variant="second" onClick={() => chooseFile(unsure.hit)}>Choose another file</Button>
      <Button variant="answer" autoFocus onClick={() => setUp(unsure.song, unsure.hit)}>Use it anyway</Button>
    </div>}
  </>;

  return (
    <main className="stage-player" ref={root} data-song-typing={page === 'run' && !paused && !busy && options.input === 'typing' ? '' : undefined}>
      {page === 'songs' && <SongList practice={practice} songs={songs} hits={hits} place={place} answer={answer}
        onExit={onExit} onChoose={(load) => void selectSong('ready', load)} onFile={chooseFile} />}
      <input ref={filePicker} type="file" accept={ACCEPTED} aria-label="Song file from this device" hidden
        onChange={(event) => {
          const file = event.currentTarget.files?.[0];
          const hit = requestedHit.current;
          event.currentTarget.value = '';
          requestedHit.current = null;
          if (file) void selectSong(hit ? 'hits' : 'file', () => practice.open(file, hit?.name), hit);
        }} />
      {page === 'setup' && song && edits && <SongSetup practice={practice} song={song} settings={settings} options={options} edits={edits} dropped={gone}
        onSettings={(next) => choose(next, options)} onOptions={(next) => choose(settings, next)}
        onEdits={(next) => { setEdits(next); setGone(undefined); saveCorrections(song, next); }}
        onDrop={() => { setEdits(defaultCorrections(song)); setGone(edits); dropCorrections(song, edits); }}
        onStart={() => void start(settings)} onBack={backToSongs} error={error} busy={busy} />}
      {page === 'run' && run && song && <Performance song={song} artist={artist} run={run} maxBar={maxBar} way={options.input}
        practice={practice} paused={paused} busy={busy} error={error}
        onPause={() => void togglePause()} onFinish={(isStopped) => finish(run, isStopped)} onSettings={() => leaveRun('setup')}
        onInputLost={(reason) => {
          practice.pause();
          setPaused(true);
          setError(reason);
        }} />}
      {page === 'results' && result && song && <Results song={song} result={result} maxBar={maxBar} way={options.input}
        onBack={backToSongs} onSettings={() => leaveRun('setup')} onPlay={(next, from) => void start(next, from)} busy={busy} />}
    </main>
  );
}

/** What is said about a row stands below it, which can be beyond the edge of the window. */
const bringIntoSight = (element: HTMLElement | null) => element?.scrollIntoView({ block: 'nearest' });

/** One note at a time is what a microphone can tell. */
const playable = (settings: PracticeSettings, way: Way): PracticeSettings =>
  way === 'mic' && settings.level > 1 ? { ...settings, level: 1 } : settings;

/** So many saved songs stand in the list at once. */
const RECENT = 3;

function SongList({ practice, songs, hits, place, answer, onExit, onChoose, onFile }: {
  practice: SongPractice;
  songs: SavedSong[];
  hits: Hit[];
  place: Place;
  answer: ReactNode;
  onExit: () => void;
  onChoose: (load: () => Promise<PracticeSong>) => void;
  onFile: (hit?: Hit) => void;
}) {
  const project = useView((view) => view.project);
  const bars = barsWithNotes(project);
  // One more takes no more room than the line that says so.
  const shown = songs.length === RECENT + 1 ? songs.length : RECENT;
  const saved = ({ id, name, savedAt }: SavedSong) => (
    <Row key={id} icon="note" detail={savedWhen(savedAt, Date.now())} onClick={() => onChoose(() => practice.saved(id))}>{name}</Row>
  );
  const others = songs.slice(shown);
  return (
    <section className="stage-page stage-songs" aria-labelledby="stage-title">
      <header className="stage-page-header">
        <Button icon="left" aria-label="Back to Song menu" onClick={onExit} />
        <h1 id="stage-title" tabIndex={-1}>Play a song</h1>
      </header>
      <section className="stage-sources" aria-labelledby="stage-ready">
        <h2 id="stage-ready">Ready to play</h2>
        <div className="stage-source-list">
          {bars > 0 && <Row icon="note" detail={`Current song · ${barCount(bars)}`} onClick={() => onChoose(() => practice.current())}>{project.name}</Row>}
          {songs.slice(0, shown).map(saved)}
          {others.length > 0 && <details>
            <summary>{others.length} more saved {others.length === 1 ? 'song' : 'songs'}</summary>
            {others.map(saved)}
          </details>}
          {!(bars > 0 && project.name === EXAMPLE) &&
            <Row icon="note" detail={`Roadie’s example · ${barCount(8)}`} onClick={() => onChoose(() => practice.example())}>{EXAMPLE}</Row>}
          {bars === 0 && <Row icon="note" detail="Current song · no notes yet" disabled>{project.name}</Row>}
        </div>
        {place === 'ready' && answer}
      </section>
      <section className="stage-sources" aria-labelledby="stage-your-music">
        <h2 id="stage-your-music">Your own file</h2>
        <div className="stage-source-list">
          <Row icon="folder" detail="Roadie, MIDI, or an MP3 or WAV of up to seven minutes" onClick={() => onFile()}>Open a file</Row>
        </div>
        {place === 'file' && answer}
      </section>
      {hits.length > 0 && <section className="stage-sources" aria-labelledby="stage-hits">
        <h2 id="stage-hits">Bring your own copy</h2>
        <p className="stage-subtle">Roadie has no recording of these songs. Choose your own file, and it sets the matching sound.</p>
        <div className="stage-source-list">
          {hits.map((hit) => (
            <Row key={hit.name} detail={hit.artist} end={<Icon name="folder" />} onClick={() => onFile(hit)}>{hit.name}</Row>
          ))}
        </div>
        {place === 'hits' && answer}
      </section>}
      <p className="stage-footnote stage-subtle">Your music stays on this device. <GuideLink>How this works</GuideLink></p>
    </section>
  );
}

const barCount = (bars: number) => `${bars} ${bars === 1 ? 'bar' : 'bars'}`;

/** As far as a run would go: what is muted in the song is not asked for. */
function barsWithNotes({ tracks, timeSig }: SessionView['project']): number {
  const ends = tracks.flatMap(({ regions }) =>
    regions.filter(({ muted, notes }) => !muted && notes.length > 0).map(({ start, len }) => start + len));
  return Math.ceil(ends.reduce((last, end) => Math.max(last, end), 0) / barTicks(timeSig));
}

/** Most songs are there at once, so it says nothing before it takes a while. */
function Reading({ onCancel }: { onCancel: () => void }) {
  const [isLong, setIsLong] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setIsLong(true), 300);
    return () => clearTimeout(timer);
  }, []);
  return isLong && <div className="stage-question" ref={bringIntoSight}>
    <p role="status">Reading your song on this device…</p>
    <Button onClick={onCancel}>Cancel import</Button>
  </div>;
}

/** Where in the song it is, or where it goes on after the count-in, and never beyond the last bar. */
function positionIn({ chart, settings }: Run, maxBar: number, beats: number, practice: SongPractice, now = practice.time()) {
  const [first, last] = barsOf(settings, maxBar);
  const length = last - first + 1;
  const at = Math.min((Math.max(now, practice.setsIn) - chart.countIn) / chart.bar + 1e-6, length - 1e-6);
  return { bar: first + Math.floor(at), beat: Math.floor((at % 1) * beats) + 1, share: at / length };
}

interface BarNotes {
  number: number;
  notes: { time: number; beat: number; names: string; ids: string[] }[];
}

/** What the lanes show, in words. */
function inBars({ cues, countIn, bar, first, level }: PracticeChart, beats: number): BarNotes[] {
  const bars: BarNotes[] = [];
  cues.forEach(({ time, keys }, i) => {
    const at = (time - countIn) / bar;
    const index = Math.floor(at + 1e-6);
    if (bars.at(-1)?.number !== first + index) bars.push({ number: first + index, notes: [] });
    bars.at(-1)!.notes.push({
      time,
      beat: Number(((at - index) * beats + 1).toFixed(1)),
      names: keys.map(keyName).join(' '),
      ids: level === 0 ? [`${i}/`] : keys.map((key) => `${i}/${key}`),
    });
  });
  return bars;
}

/** The rows of letters. */
const TYPED_KEYS = 17;
/** Of a guitar of one's own, which reaches further than the drawn one. */
const OWN_FRETS = 19;
const OCTAVES = ['', 'one octave', 'two octaves', 'three octaves', 'four octaves'];

/** Asks the core to bring the part within reach of what there is to play on, and says what it did. */
function useFit(root: RefObject<HTMLElement | null>, run: Run, practice: SongPractice, way: Way, part: string) {
  const { tuning, transpose } = useView((view) => view.input);
  const link = useLink();
  const onKeys = surface.use() === 'keys';
  const octave = keysOctave.use();
  const isOwn = way === 'mic' || (way === 'instrument' && link.state === 'connected');
  const [fit, setFit] = useState<{ fitted: Fitted | null; frets: number }>({ fitted: null, frets: OWN_FRETS });
  /** The octave that was set here. Any other one is the player's choice. */
  const ours = useRef<number | null>(null);
  const done = useRef<{ run: Run; wanted: string } | null>(null);

  const bring = useEffectEvent((canvas: HTMLCanvasElement) => {
    const { clientWidth: width, clientHeight: height } = canvas;
    if (width === 0) return;
    const isFree = ours.current === null || ours.current === octave;
    let reach: Reach;
    let frets = OWN_FRETS;
    if (onKeys) {
      const count = way === 'typing' ? TYPED_KEYS : pianoKeys(width, height, BAND, 0).length;
      reach = { keys: { count, low: isFree ? null : (octave + 1) * 12, only: !isOwn } };
    } else {
      if (!isOwn) ({ frets } = neckShape(width, height, { nut: lengthOf(canvas, '--nut'), band: BAND, below: lengthOf(canvas, '--numbers') }));
      reach = { neck: { open: tuning.map((key) => Math.max(0, Math.min(127, key + transpose))), frets } };
    }
    const wanted = JSON.stringify(reach);
    if (done.current?.run === run && done.current.wanted === wanted) return;
    done.current = { run, wanted };
    const fitted = practice.fit(reach);
    if (fitted && onKeys && isFree) {
      ours.current = fitted.low / 12 - 1;
      keysOctave.set(ours.current);
    }
    setFit({ fitted, frets });
  });
  useLayoutEffect(() => {
    const canvas = root.current?.querySelector<HTMLCanvasElement>('canvas.neck');
    if (!canvas) return;
    bring(canvas);
    const observer = new ResizeObserver(() => bring(canvas));
    observer.observe(canvas);
    return () => observer.disconnect();
  }, [root, run, onKeys, octave, isOwn, way, tuning, transpose]);

  const { fitted, frets } = fit;
  const goal = onKeys ? 'these keys' : isOwn && (way === 'mic' || link.isJamstik) ? 'your guitar' : 'this neck';
  let moved = '';
  if (fitted?.octaves) {
    moved = `${part}, ${OCTAVES[Math.abs(fitted.octaves)]} ${fitted.octaves > 0 ? 'up' : 'down'} to fit ${goal}${fitted.folded ? ', and some notes further' : ''}`;
  } else if (fitted?.folded) moved = `Some notes moved by an octave to fit ${goal}`;
  return { chart: fitted?.chart ?? run.chart, frets, moved };
}

// Keep one pause toggle mounted so resuming does not move the player's target or keyboard focus.
function Performance({ song, artist, run, maxBar, way, practice, paused, busy, error, onPause, onFinish, onSettings, onInputLost }: {
  song: PracticeSong;
  artist: string;
  run: Run;
  maxBar: number;
  way: Way;
  practice: SongPractice;
  paused: boolean;
  busy: boolean;
  error: string;
  onPause: () => void;
  onFinish: (isStopped: boolean) => void;
  onSettings: () => void;
  onInputLost: (reason: string) => void;
}) {
  const { settings, rounds } = run;
  const isRhythm = settings.level === 0;
  const root = useRef<HTMLElement>(null);
  const toggle = useRef<HTMLButtonElement>(null);
  const pad = useRef<HTMLButtonElement>(null);
  const wasPaused = useRef(false);
  const { chart, frets, moved } = useFit(root, run, practice, way, song.parts[settings.part]?.name ?? 'This part');
  const bars = useMemo(() => inBars(chart, song.beats), [chart, song.beats]);
  const due = useDue({ chart, practice, beats: song.beats, frets });
  // Read the practice clock so the position and count-in stay in step with the notes.
  const [now, setNow] = useState(() => practice.time());
  const [progress, setProgress] = useState(INITIAL);
  const onDone = useEffectEvent(() => onFinish(false));
  const onLost = useEffectEvent((reason: string) => onInputLost(reason));
  const { bar, beat, share } = positionIn(run, maxBar, song.beats, practice, now);
  const count = paused ? 0 : Math.ceil((practice.setsIn - now) / (chart.bar / song.beats) - 1e-6);
  const isFirstCount = count > 0 && !rounds && practice.setsIn <= chart.countIn;

  // A pause leads to the button that ends it, and that keeps the focus. Only a beat is tapped with Space, so in Rhythm its pad gets it.
  useLayoutEffect(() => {
    if (paused) toggle.current?.focus({ preventScroll: true });
    else if (wasPaused.current) pad.current?.focus({ preventScroll: true });
    wasPaused.current = paused;
  }, [paused]);

  useLayoutEffect(() => {
    if (paused) return;
    setNow(practice.time());
    let frame = 0;
    let last = -Infinity;
    const update = (stamp: number) => {
      const time = practice.time();
      if (practice.error) { onLost(practice.error); return; }
      if (time >= run.chart.duration) { onDone(); return; }
      if (stamp - last >= 42) {
        setNow(time);
        setProgress(practice.progress());
        last = stamp;
      }
      frame = requestAnimationFrame(update);
    };
    frame = requestAnimationFrame(update);
    return () => cancelAnimationFrame(frame);
  }, [practice, run, paused]);

  const summed = bars.findLast(({ notes }) => practice.isOver(notes.at(-1)!.time));
  const ofRounds = rounds && `last ${rounds.last.accuracy}%, best ${rounds.best}%`;
  let said = ofRounds ? `One round done, ${ofRounds}` : moved;
  if (summed) {
    const ids = summed.notes.flatMap((note) => note.ids);
    said = `Bar ${summed.number}, ${ids.filter((id) => practice.struck.has(id)).length} of ${ids.length}`;
  }

  return (
    <section className="stage-run" aria-labelledby="stage-run-title" ref={root}
      data-paused={paused || undefined} data-counting={count > 0 || undefined} data-rhythm={isRhythm || undefined}>
      <header className="stage-run-header">
        <div className="stage-run-name">
          <h1 id="stage-run-title" tabIndex={-1}>{song.name}</h1>
          {artist && <span className="stage-run-artist stage-subtle">{artist}</span>}
        </div>
        <p className="stage-run-options">{optionWords(settings, maxBar, run.loops, '')}</p>
        <Button ref={toggle} className="stage-toggle" variant={paused ? 'answer' : 'deed'} icon={paused ? 'play' : undefined}
          picture={!paused && <span className="stage-pause-icon" aria-hidden="true" />} aria-disabled={busy || undefined} onClick={onPause}>
          {paused ? 'Resume' : 'Pause'}
        </Button>
      </header>
      <ProgressBar value={share} />
      <div className="stage-run-status">
        <b className="stage-run-position" aria-label={`Bar ${bar}, beat ${beat}`}>{bar}.{beat}</b>
        <span className="stage-verdict">{paused ? 'Paused' : count > 0 ? 'Get ready' : practice.inputHint || progress.feedback || 'Play along'}</span>
        {isFirstCount && moved ? <small className="stage-subtle">{moved}</small>
          : <span className="stage-streak">{progress.streak} <span className="stage-subtle">in a row</span>{ofRounds && <small>{ofRounds}</small>}</span>}
      </div>
      <div className="stage-highway" onPointerDown={isRhythm && !paused ? (event) => { if (event.button === 0) practice.tap(); } : undefined}>
        <SongHighway chart={chart} practice={practice} beats={song.beats} frets={frets} />
        {count > 0 && <output className="stage-count" aria-label="Count-in">{count}</output>}
        {paused && <div className="stage-pause" role="group" aria-label="Paused">
          {error && <p className="problem" role="alert">{error}</p>}
          <div className="stage-timeline-actions">
            <Button onClick={onSettings}>Change settings and start over</Button>
            <Button onClick={() => onFinish(true)}>Finish this run</Button>
          </div>
          {busy && <p role="status">Getting ready…</p>}
          {!isRhythm && <Coming bars={bars} practice={practice} />}
          {moved && <p className="stage-subtle">{moved}</p>}
        </div>}
      </div>
      {isRhythm && <div className="stage-rhythm">
        <Button ref={pad} className="stage-tap" variant="answer" size="large" aria-label="Tap a beat (Space)" disabled={paused}
          onPointerDown={(event) => { if (event.button === 0) practice.tap(); }}
          onClick={(event) => { if (event.detail === 0) practice.tap(); }}
          // Some browsers press a button when Space comes up, whatever became of it going down.
          onKeyUp={(event) => { if (event.key === ' ') event.preventDefault(); }}>Tap a beat</Button>
      </div>}
      <Surface hasLessons={false} focused due={due} />
      <p className="stage-said" aria-live="polite">{said}</p>
    </section>
  );
}

/** The next few notes to read in peace, and all of them for whoever cannot see the lanes. */
function Coming({ bars, practice }: { bars: BarNotes[]; practice: SongPractice }) {
  const open = bars.flatMap(({ number, notes }) => notes.map((note) => ({ ...note, number })))
    .filter(({ time, ids }) => !practice.isOver(time) && ids.some((id) => !practice.struck.has(id)));
  return <>
    {open.length > 0 && <p>Next, from bar {open[0]!.number}: {open.slice(0, 8).map(({ names }) => names).join(', ')}{open.length > 8 && ' …'}</p>}
    <ul className="stage-notes" aria-label="All notes of this run">
      {bars.map(({ number, notes }) => (
        <li key={number}>Bar {number}: {notes.map(({ beat, names }) => `beat ${beat} ${names}`).join(', ')}</li>
      ))}
    </ul>
  </>;
}

function ProgressBar({ value, label = 'Song progress' }: { value: number; label?: string }) {
  return <div className="stage-progress" role="progressbar" aria-label={label} aria-valuenow={Math.round(value * 100)}>
    <span style={{ transform: `scaleX(${value})` }} />
  </div>;
}

/** "Notes · 80% · bars 3–5, repeating" */
const optionWords = (settings: PracticeSettings, maxBar: number, loops: boolean, unit: string): string =>
  [LEVELS[settings.level], `${settings.speed}%${unit}`, loopWords(settings, maxBar, loops)].filter(Boolean).join(' · ');

function Results({ song, result, maxBar, way, onBack, onSettings, onPlay, busy }: {
  song: PracticeSong;
  result: Result;
  maxBar: number;
  way: Way;
  onBack: () => void;
  onSettings: () => void;
  onPlay: (settings: PracticeSettings, from?: PracticeSettings) => void;
  busy: boolean;
}) {
  const { progress: { accuracy, weak, best: streak }, run: { settings, from, loops }, outcome } = result;
  const isCounted = outcome !== 'unplayed' && outcome !== 'silent';
  const [first, last] = barsOf(settings, maxBar);
  const weakest = Math.min(Math.max(weak, first), last);
  const phrase = { ...settings, first: weakest, last: Math.min(last, weakest + 3) };
  const slower = Math.max(50, settings.speed - SLOWER);
  const detour = (next: PracticeSettings) => onPlay(next, from ?? settings);
  return (
    <section className="stage-page stage-results" aria-labelledby="stage-result-title">
      <header className="stage-page-header">
        <Button icon="left" onClick={onBack}>Songs</Button>
      </header>
      <div className="stage-results-title">
        <h1 id="stage-result-title" tabIndex={-1}>{song.name}</h1>
        {isCounted && <ProgressBar label="Accuracy" value={accuracy / 100} />}
        <p className="stage-subtle">{optionWords(settings, maxBar, loops, ' speed')}</p>
      </div>
      <div className="stage-results-score">
        {isCounted && <>
          <strong>{accuracy}%</strong>
          <span className="stage-subtle">accuracy</span>
          <small>{outcomeWords(result)}</small>
          <b>{streak} in a row</b>
        </>}
        {outcome === 'unplayed' && <>
          <b>Stopped before the first note</b>
          <p className="stage-subtle">Nothing was counted.</p>
        </>}
        {outcome === 'silent' && <>
          <b>Roadie heard no notes</b>
          <p className="stage-subtle">“Play with” is set to {WAYS[way]}. If you play something else, change it in Song settings.</p>
        </>}
      </div>
      {isCounted && <div className="stage-turn-options">
        {accuracy < 100 && (phrase.first > first || phrase.last < last) && <Button icon="redo" disabled={busy}
          onClick={() => detour(phrase)}>Practise {barWords(phrase, maxBar)}</Button>}
        {accuracy < 80 && slower < settings.speed && <Button disabled={busy}
          onClick={() => detour({ ...settings, speed: slower })}>Play at {slower}%</Button>}
        {accuracy < 80 && settings.level > 0 && <Button disabled={busy}
          onClick={() => detour({ ...settings, level: 0 })}>Switch to Rhythm</Button>}
        {accuracy >= 85 && outcome !== 'stopped' && settings.speed + FASTER <= 110 && <Button disabled={busy}
          onClick={() => onPlay({ ...settings, speed: settings.speed + FASTER }, from)}>Play at {settings.speed + FASTER}%</Button>}
      </div>}
      {busy && <p role="status">Getting ready…</p>}
      <div className="stage-actions">
        {outcome === 'silent' ? <>
          <Button variant="second" disabled={busy} onClick={() => onPlay(settings, from)}>Play again</Button>
          <Button variant="answer" onClick={onSettings}>Song settings</Button>
        </> : <>
          <Button variant="second" onClick={onSettings}>Song settings</Button>
          <Button variant={from ? 'second' : 'answer'} disabled={busy} onClick={() => onPlay(settings, from)}>Play again</Button>
          {from && <Button variant="answer" disabled={busy} onClick={() => onPlay(from)}>Back to {aimWords(settings, from, maxBar)}</Button>}
        </>}
      </div>
    </section>
  );
}

function outcomeWords({ outcome, bar, best, run: { rounds } }: Result): string {
  if (outcome === 'stopped') return `Stopped at bar ${bar}`;
  if (rounds) return rounds.count === 1 ? `One round, best ${rounds.best}%` : `Last of ${rounds.count} rounds, best ${rounds.best}%`;
  return best?.improved ? 'Best run so far' : `Personal best ${Math.round(best?.accuracy ?? 0)}%`;
}

/** What a detour was made for. */
function aimWords(settings: PracticeSettings, from: PracticeSettings, maxBar: number): string {
  const bars = barWords(from, maxBar);
  if (bars !== barWords(settings, maxBar)) return bars || 'the whole song';
  return from.level === settings.level ? `${from.speed}%` : LEVELS[from.level]!;
}

function simplify(text: string): string {
  return text.toLowerCase().replace(/[^a-z0-9]/g, '');
}
