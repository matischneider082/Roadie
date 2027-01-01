import { useEffect, useEffectEvent, useRef, useState, type KeyboardEvent } from 'react';
import { barBeat, barTicks, MAX_TRACKS } from '../../core/music';
import { useJam, useStudio, useView } from '../../core/react';
import type { Category, GrooveInfo, Project } from '../../core/model';
import { Button, Chooser, Icon, Row, Sheet, type Option } from '../controls';
import { useStatus } from '../frame/useStatus';
import { useListKeys } from '../play/useListKeys';
import { CATEGORIES, CATEGORY_NAMES } from './CategoryIcon';
import { drummerRow, songEnd, whatGoes } from './commands';
import { useInstrument } from './useInstrument';

const FULL = `A song can hold ${MAX_TRACKS} tracks. Delete one to make room.`;

type Kind = Category | 'mine';
const KINDS: readonly Option<Kind>[] = [
  ...CATEGORIES.map((value) => ({ value, label: CATEGORY_NAMES[value] })),
  { value: 'mine', label: 'My sounds', apart: true },
];

/** A new track begins with something the song does not have yet. */
const missingIn = ({ tracks }: Project): Kind =>
  (['keys', 'bass', 'pads', 'guitar'] as const).find((kind) => !tracks.some(({ patch }) => patch.category === kind)) ?? 'keys';

interface SoundSheetProps {
  /** Null for a new one. */
  track: number | null;
  onClose: () => void;
  onAdded?: (track: number) => void;
}

/**
 * Choose a sound: for the track given, or for a new one. The first tap adds that, and the sheet stays open, so that one
 * sound after the other can be tried.
 */
export function SoundSheet({ track, onClose, onAdded }: SoundSheetProps) {
  const studio = useStudio();
  const jam = useJam();
  const [added, setAdded] = useState<number | null>(null);
  const id = track ?? added;
  const current = useView((view) => view.project.tracks.find((t) => t.id === id));
  const isFull = useView((view) => view.project.tracks.length >= MAX_TRACKS);
  useInstrument(track);
  // Those of a guest are not in the host's Roadie.
  const mySounds = useView((view) => view.mySounds);
  const own = jam ? [] : mySounds;
  const [kind, setKind] = useState<Kind>(() => {
    if (!current) return missingIn(studio.view.project);
    return own.some((sound) => sound.id === current.patch.id) ? 'mine' : current.patch.category;
  });
  // A track without a name of its own is called after each sound it gets. The sheet keeps the name it opened with.
  const [title] = useState(track === null ? 'Add a track' : `Sound for ${current?.name ?? 'this track'}`);
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const chosen = list.current?.querySelector('[aria-pressed=true]');
    // Braces matter: some browsers return a promise here, which React would take for a clean-up.
    if (chosen) void chosen.scrollIntoView({ block: 'center' });
    else list.current?.closest('.sheet-body')?.scrollTo(0, 0);
  }, [kind]);

  const choose = (preset: string) => {
    if (id !== null) return studio.dispatch({ type: 'setPreset', track: id, preset });
    const before = new Set(studio.view.project.tracks.map((one) => one.id));
    studio.dispatch({ type: 'addTrack', preset });
    const made = studio.view.project.tracks.find((one) => !before.has(one.id));
    // To a guest the host gives it a moment later.
    if (!made) return onClose();
    setAdded(made.id);
    onAdded?.(made.id);
  };
  const close = () => {
    if (id !== null) studio.dispatch({ type: 'endGesture' });
    onClose();
  };
  const sounds = kind === 'mine' ? own : studio.catalog.patches.filter((patch) => patch.category === kind);
  const { stop, keys } = useListKeys(sounds.map((sound) => sound.id), current?.patch.id ?? '');
  const footer = (
    <div className="sheet-answer">
      {!jam && <HearIt />}
      <p role="status">{added !== null && current ? `${current.name} is added. Another sound takes its place.` : ''}</p>
      <Button variant="answer" onClick={close}>
        Done
      </Button>
    </div>
  );
  return (
    <Sheet
      title={title}
      side="left"
      size="min(860px, 100%)"
      onClose={close}
      footer={id === null ? undefined : footer}
    >
      {id === null && isFull ? (
        <p className="sheet-note">{FULL}</p>
      ) : (
        <>
          <Chooser
            className="sound-kinds"
            label="Kind of sound"
            options={own.length > 0 ? KINDS : KINDS.filter(({ value }) => value !== 'mine')}
            value={kind}
            onChange={setKind}
          />
          <div className="sound-list" ref={list} {...keys}>
            {sounds.map((patch) => (
              <Row
                key={patch.id}
                data-id={patch.id}
                tabIndex={patch.id === stop ? 0 : -1}
                className="choice"
                aria-pressed={id === null ? undefined : current?.patch.id === patch.id}
                current={id === null ? undefined : current?.patch.id === patch.id}
                detail={patch.blurb}
                onClick={() => choose(patch.id)}
              >
                {patch.name}
              </Row>
            ))}
          </div>
        </>
      )}
    </Sheet>
  );
}

/** A few notes with the sound, for whoever has no guitar in their hands. */
function HearIt() {
  const studio = useStudio();
  const isPlaying = useStatus(() => studio.demoIsPlaying);
  useEffect(() => () => studio.stopDemo(), [studio]);
  return (
    <Button className="hear-it" icon={isPlaying ? 'stop' : 'play'} onClick={() => (isPlaying ? studio.stopDemo() : studio.playDemo())}>
      {isPlaying ? 'Stop' : 'Hear it'}
    </Button>
  );
}

const LENGTHS = [2, 4, 8, 16, 32] as const;
/** In beats a minute: as far from its own tempo a pattern still feels the same. */
const CLOSE = 12;

/** Patterns can be heard as long as the song is silent, one at a time. */
function usePreview(): { canHear: boolean; playing: string | null; play: (groove: string | null) => void } {
  const studio = useStudio();
  const isSilent = useStatus((status) => status.state === 'stopped');
  const canHear = isSilent && !studio.jam && !studio.view.tuner;
  const [playing, setPlaying] = useState<string | null>(null);
  const sounding = useRef(false);
  const request = useRef(0);
  const play = (groove: string | null) => {
    const mine = ++request.current;
    setPlaying(groove);
    if (groove === null) {
      // Once only: every action takes away what the last one had to say.
      if (sounding.current) studio.dispatch({ type: 'previewGroove', groove });
      sounding.current = false;
      return;
    }
    const start = () => {
      if (mine !== request.current || studio.audio.state !== 'running') return;
      studio.dispatch({ type: 'previewGroove', groove });
      sounding.current = true;
    };
    if (studio.audio.state === 'running') start();
    else void studio.start().then(start);
  };
  const stop = useEffectEvent(() => play(null));
  useEffect(() => {
    if (!canHear) stop();
  }, [canHear]);
  useEffect(() => () => stop(), []);
  return { canHear, playing, play };
}

/** Lay down a drummer pattern: along the cycle, or from the bar the playhead is in. */
export function DrummerSheet({ onClose, onAdded }: { onClose: () => void; onAdded: (start: number) => void }) {
  const studio = useStudio();
  const { sig, tempo, tracks, row, hasRoom } = useView((view) => {
    const row = drummerRow(view);
    const { timeSig, tempo, tracks } = view.project;
    return { sig: timeSig, tempo, tracks, row, hasRoom: row >= 0 || tracks.length < MAX_TRACKS };
  });
  const bar = barTicks(sig);
  const [{ start, rest, isCycle }] = useState(() => {
    const { cycle } = studio.view.project;
    const start = Math.floor((cycle.on ? cycle.start : studio.playheadTick()) / bar) * bar;
    const end = cycle.on ? cycle.end : songEnd(studio.view.project);
    return { start, rest: Math.round((end - start) / bar), isCycle: cycle.on };
  });
  // Enough to go with what is there already.
  const [bars, setBars] = useState<number>(() => (rest > 0 ? (LENGTHS.find((n) => n >= rest) ?? LENGTHS.at(-1)!) : 8));
  const [close, others] = useState(() => {
    const away = (groove: GrooveInfo) => Math.abs(groove.tempo - tempo);
    const { grooves } = studio.catalog;
    const close = grooves.filter((groove) => away(groove) <= CLOSE).sort((a, b) => away(a) - away(b));
    return [close, grooves.filter((groove) => !close.includes(groove))] as const;
  })[0];
  const all = [...close, ...others];
  const [groove, setGroove] = useState(all[0]?.id ?? '');
  const preview = usePreview();
  const choose = (next: string) => {
    if (preview.canHear) preview.play(next === groove && preview.playing === next ? null : next);
    setGroove(next);
  };
  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[event.key];
    if (!step) return;
    event.preventDefault();
    event.stopPropagation();
    const next = all[(all.findIndex(({ id }) => id === groove) + step + all.length) % all.length];
    if (!next) return;
    choose(next.id);
    event.currentTarget.querySelector<HTMLElement>(`[data-value="${next.id}"]`)?.focus();
  };
  const add = () => {
    preview.play(null);
    studio.dispatch({ type: 'addGroove', groove, start, bars });
    onAdded(start);
    onClose();
  };
  const from = barBeat(start, sig).bar;
  const goes = whatGoes(tracks, [{ row, start, len: bars * bar }], new Set());
  const list = (grooves: readonly GrooveInfo[]) => (
    <div className="sound-list">
      {grooves.map((g) => {
        const isChosen = g.id === groove;
        const isPlaying = isChosen && preview.playing === g.id;
        return (
          <Row
            key={g.id}
            role="radio"
            className="choice"
            data-value={g.id}
            aria-checked={isChosen}
            tabIndex={isChosen ? 0 : -1}
            current={isChosen}
            detail={
              <>
                {g.blurb}
                <span>Best near {Math.round(g.tempo)} bpm</span>
              </>
            }
            end={isChosen && preview.canHear ? <Icon name={isPlaying ? 'stop' : 'play'} /> : undefined}
            onClick={() => choose(g.id)}
          >
            {g.name}
          </Row>
        );
      })}
    </div>
  );
  return (
    <Sheet
      title="Add a drummer"
      side="left"
      size="min(860px, 100%)"
      onClose={onClose}
      footer={
        <div className="sheet-answer">
          <span>Bars</span>
          <Chooser
            label="Length in bars"
            options={LENGTHS.map((n) => ({ value: n, label: String(n) }))}
            value={bars}
            onChange={setBars}
          />
          <p role="status">
            {hasRoom ? `Plays bars ${from} to ${from + bars - 1}, where the ${isCycle ? 'cycle' : 'playhead'} is.` : FULL}
            {goes && <b> {goes.replace('r', 'R')}.</b>}
          </p>
          <Button variant="answer" disabled={!hasRoom} onClick={add}>
            Add drummer
          </Button>
        </div>
      }
    >
      <div className="sound-groups" role="radiogroup" aria-label="Pattern" onKeyDown={onKeyDown}>
        {close.length > 0 && (
          <section className="sound-group">
            <h3>Close to your tempo, {Math.round(tempo)} bpm</h3>
            {list(close)}
          </section>
        )}
        <section className="sound-group">
          <h3>{close.length > 0 ? 'Other tempos' : `None is close to your tempo, ${Math.round(tempo)} bpm`}</h3>
          {list(others)}
        </section>
      </div>
    </Sheet>
  );
}
