import { useEffect, useRef, useState, type ReactNode } from 'react';
import { barBeat } from '../../core/music';
import type { Quantize, Region, TimeSig } from '../../core/model';
import { useFrame, useStudio } from '../../core/react';
import { Button, Caret, Chooser, Fader, Icon, IconButton, type IconName } from '../controls';
import { deleteRegion, duplicateRegion, endOf, holds, splitAt, type Place } from './commands';

/** What can be done to the selected region. "Tidy timing" and "Transpose" open in its place. */
export function ActionBar({ place, onEdit }: { place: Place; onEdit: () => void }) {
  const studio = useStudio();
  const [panel, setPanel] = useState<'tidy' | 'transpose' | null>(null);
  const { track, region } = place;
  useEffect(() => setPanel(null), [region.id]);

  if (panel === 'tidy') return <TidyPanel region={region} onDone={() => setPanel(null)} />;
  if (panel === 'transpose') return <TransposePanel region={region} onDone={() => setPanel(null)} />;

  return (
    <div className="action-bar" role="toolbar" aria-label={`Region ${region.name}`}>
      <p className="action-what">
        <b>{region.name}</b>
        <small>{barsOf(region, studio.view.project.timeSig)}</small>
      </p>
      <Action icon="pencil" onClick={onEdit}>
        Edit
      </Action>
      <Action icon="duplicate" onClick={() => duplicateRegion(studio, place)}>
        Duplicate
      </Action>
      <SplitAction region={region} />
      <Action icon="clock" opens on={region.quantize.grid > 0} onClick={() => setPanel('tidy')}>
        Tidy timing
      </Action>
      {track.patch.category !== 'drums' && (
        <Action icon="transpose" opens on={region.transpose !== 0} onClick={() => setPanel('transpose')}>
          Transpose
        </Action>
      )}
      <Action
        icon="mute"
        on={region.muted}
        onClick={() => studio.dispatch({ type: 'muteRegion', region: region.id, muted: !region.muted })}
      >
        {region.muted ? 'Unmute' : 'Mute'}
      </Action>
      <Action icon="trash" className="danger" onClick={() => deleteRegion(studio, region)}>
        Delete
      </Action>
    </div>
  );
}

export function barsOf(region: Region, sig: TimeSig): string {
  const from = barBeat(region.start, sig).bar;
  const to = barBeat(endOf(region) - 1, sig).bar;
  return from === to ? `Bar ${from}` : `Bars ${from} to ${to}`;
}

interface ActionProps {
  icon: IconName;
  onClick: () => void;
  /** Something opens in the place of this line. */
  opens?: boolean;
  /** Already applied to the region. */
  on?: boolean;
  dim?: boolean;
  /** Read aloud, when a narrow window shows only a part of it. */
  label?: string;
  className?: string;
  children: ReactNode;
}

export function Action({ icon, onClick, opens, on, dim, label, className = '', children }: ActionProps) {
  return (
    <button type="button" className={`action ${className}`} aria-label={label} data-on={on || undefined} data-dim={dim || undefined} onClick={onClick}>
      <Icon name={icon} size={22} />
      <span>{children}</span>
      {opens && <Caret />}
    </button>
  );
}

/** Dimmed while the playhead is elsewhere. Still a button: tapping it says what is missing. */
function SplitAction({ region }: { region: Region }) {
  const studio = useStudio();
  const [ready, setReady] = useState(false);
  useFrame((_, playhead) => {
    const now = holds(region, playhead);
    if (now !== ready) setReady(now);
  });
  return (
    <Action
      icon="split"
      label="Split at playhead"
      dim={!ready}
      onClick={() => {
        const rolling = studio.status.state !== 'stopped';
        studio.dispatch({ type: 'splitRegion', region: region.id, at: splitAt(studio.playheadTick(), rolling, studio.view) });
      }}
    >
      Split<span data-more> at playhead</span>
    </Action>
  );
}

// ---------------------------------------------------------------- panels

/** Close to the beat, and still played by somebody. */
const FOUND_STRENGTH = 0.8;

const GRIDS = [
  { value: 0, label: 'As played' },
  { value: 960, label: '1/4' },
  { value: 480, label: '1/8' },
  { value: 320, label: '1/8 triplet' },
  { value: 240, label: '1/16' },
  { value: 160, label: '1/16 triplet' },
] as const;

/** Everything done while it is open is one undo step. */
function useOneStep(): void {
  const studio = useStudio();
  useEffect(() => {
    studio.dispatch({ type: 'endGesture' });
    return () => studio.dispatch({ type: 'endGesture' });
  }, [studio]);
}

export function TidyPanel({ region, onDone }: { region: Region; onDone: () => void }) {
  const studio = useStudio();
  useOneStep();
  const { quantize } = region;
  const set = (change: Partial<Quantize>) =>
    studio.dispatch({ type: 'quantizeRegion', region: region.id, quantize: { ...quantize, ...change } });
  const off = quantize.grid === 0;
  /** Roadie listens to what was played, and picks the grid and the swing. */
  const fix = () => {
    const track = studio.view.project.tracks.find(({ regions }) => regions.some(({ id }) => id === region.id));
    if (track) studio.dispatch({ type: 'fixTiming', track: track.id, region: region.id, strength: FOUND_STRENGTH });
  };
  return (
    <div className="action-bar panel-bar" role="group" aria-label="Tidy timing">
      <IconButton icon="left" label="Back" edge="start" onClick={onDone} />
      <Button className="tidy-fix" title="Find the rhythm this was played in" onClick={fix}>
        Fix it
      </Button>
      <Chooser label="Snap notes to" size="dense" options={GRIDS} value={quantize.grid} onChange={(grid) => set({ grid })} />
      <Slider label="Strength" value={quantize.strength} disabled={off} onChange={(strength) => set({ strength })} />
      <Slider label="Swing" value={quantize.swing} disabled={off} onChange={(swing) => set({ swing })} />
      <Button className="panel-done" variant="answer" onClick={onDone}>
        Done
      </Button>
    </div>
  );
}

interface SliderProps {
  label: string;
  value: number;
  disabled: boolean;
  onChange: (value: number) => void;
}

function Slider({ label, value, disabled, onChange }: SliderProps) {
  return (
    <div className="panel-slider" data-disabled={disabled || undefined}>
      <span>
        {label} <b>{Math.round(value * 100)} %</b>
      </span>
      <Fader label={label} orientation="horizontal" value={value} step={0.01} bubble={false} disabled={disabled} onChange={onChange} />
    </div>
  );
}

export function transposeText(semitones: number): string {
  if (semitones === 0) return 'As played';
  const size = Math.abs(semitones);
  const amount = size % 12 === 0 ? `${size / 12} octave${size === 12 ? '' : 's'}` : `${size} semitone${size === 1 ? '' : 's'}`;
  return `${amount} ${semitones > 0 ? 'up' : 'down'}`;
}

function TransposePanel({ region, onDone }: { region: Region; onDone: () => void }) {
  const studio = useStudio();
  useOneStep();
  const latest = useRef(region);
  latest.current = region;
  const by = (n: number) => {
    const semitones = Math.max(-48, Math.min(48, latest.current.transpose + n));
    studio.dispatch({ type: 'transposeRegion', region: region.id, semitones });
  };
  return (
    <div className="action-bar panel-bar" role="group" aria-label="Transpose">
      <IconButton icon="left" label="Back" edge="start" onClick={onDone} />
      <Button onClick={() => by(-12)}>Octave down</Button>
      <Button icon="minus" onClick={() => by(-1)}>
        Semitone
      </Button>
      <output className="panel-value" aria-live="polite">
        {transposeText(region.transpose)}
      </output>
      <Button icon="plus" onClick={() => by(1)}>
        Semitone
      </Button>
      <Button onClick={() => by(12)}>Octave up</Button>
      <Button className="panel-done" variant="answer" onClick={onDone}>
        Done
      </Button>
    </div>
  );
}
