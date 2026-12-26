import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from 'react';
import { barBeat } from '../../core/music';
import type { Quantize, Region, TimeSig } from '../../core/model';
import { useFrame, useStudio } from '../../core/react';
import { Button, Caret, Chooser, Fader, Icon, IconButton, type IconName } from '../controls';
import { deleteRegion, duplicateRegion, endOf, holds, splitAt, type Place } from './commands';
import {
  buildMidiRhythmApply,
  clampGrid,
  clampUnit,
  MIDI_RHYTHM_GRIDS,
  midiRhythmState,
  quantizeEquals,
  type MidiRhythmState,
} from './rhythm';

/** What can be done to the selected region. "MIDI rhythm" and "Transpose" open in its place. */
export function ActionBar({ place, onEdit }: { place: Place; onEdit: () => void }) {
  const studio = useStudio();
  const [panel, setPanel] = useState<'tidy' | 'transpose' | null>(null);
  const { track, region } = place;
  useEffect(() => setPanel(null), [region.id]);

  if (panel === 'tidy') return <TidyPanel key={region.id} trackId={track.id} region={region} onDone={() => setPanel(null)} />;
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
      <Action icon="clock" opens on={region.quantize.grid > 0} label="MIDI rhythm fix" onClick={() => setPanel('tidy')}>
        MIDI rhythm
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

/** Everything done while it is open is one undo step. */
function useOneStep(): void {
  const studio = useStudio();
  useEffect(() => {
    studio.dispatch({ type: 'endGesture' });
    return () => studio.dispatch({ type: 'endGesture' });
  }, [studio]);
}

/** Selected-region MIDI rhythm panel: live non-destructive preview plus one-step Apply or Cancel. */
export function TidyPanel({
  trackId,
  region,
  onDone,
}: {
  trackId?: number;
  region: Region;
  onDone: () => void;
}) {
  const studio = useStudio();
  // Scope initial and latest quantize snapshots by region id so switching regions never leaks preview state.
  const initialRef = useRef<{ id: number; quantize: Quantize }>({
    id: region.id,
    quantize: { ...region.quantize },
  });
  const latestRef = useRef<{ id: number; quantize: Quantize }>({
    id: region.id,
    quantize: { ...region.quantize },
  });
  const committedRef = useRef(false);
  if (latestRef.current.id === region.id) {
    latestRef.current.quantize = region.quantize;
  }

  // Start a clean gesture on open, and revert any uncommitted live preview on unmount or region switch.
  useEffect(() => {
    const regionId = region.id;
    const initial = initialRef.current.id === regionId ? { ...initialRef.current.quantize } : { ...region.quantize };
    initialRef.current = { id: regionId, quantize: { ...initial } };
    latestRef.current = { id: regionId, quantize: { ...region.quantize } };
    committedRef.current = false;
    studio.dispatch({ type: 'endGesture' });
    return () => {
      if (!committedRef.current && latestRef.current.id === regionId && !quantizeEquals(latestRef.current.quantize, initial)) {
        studio.dispatch({ type: 'quantizeRegion', region: regionId, quantize: initial });
      }
      studio.dispatch({ type: 'endGesture' });
    };
  }, [studio, region.id]);

  const { quantize } = region;
  const initialQuantize = initialRef.current.id === region.id ? initialRef.current.quantize : quantize;
  const state = midiRhythmState(region, initialQuantize);

  // Preview bounded MIDI quantize changes non-destructively so playback updates immediately.
  const preview = (change: Partial<Quantize>) => {
    if (!state.canEdit) return;
    const next: Quantize = {
      grid: change.grid === undefined ? quantize.grid : clampGrid(change.grid),
      strength: change.strength === undefined ? quantize.strength : clampUnit(change.strength, quantize.strength),
      swing: change.swing === undefined ? quantize.swing : clampUnit(change.swing, quantize.swing),
    };
    studio.dispatch({ type: 'quantizeRegion', region: region.id, quantize: next });
  };

  // Roadie finds the grid and the swing this was played in. It is a preview like any other: Apply keeps it, Cancel does not.
  const find = () => {
    if (!state.canEdit) return;
    const owner = trackId ?? studio.view.project.tracks.find((track) => track.regions.some((item) => item.id === region.id))?.id;
    if (owner !== undefined) studio.dispatch({ type: 'fixTiming', track: owner, region: region.id, strength: FOUND_STRENGTH });
  };

  // Revert live preview back to the starting quantize state and close without creating an undo step.
  const cancel = () => {
    if (committedRef.current) return;
    committedRef.current = true;
    const initial = initialRef.current.id === region.id ? initialRef.current.quantize : quantize;
    const latest = latestRef.current.id === region.id ? latestRef.current.quantize : quantize;
    if (!quantizeEquals(latest, initial)) {
      studio.dispatch({ type: 'quantizeRegion', region: region.id, quantize: initial });
    }
    onDone();
  };
  const cancelRef = useRef(cancel);
  cancelRef.current = cancel;

  // Capture Escape at window level before bubbling/app shortcuts while yielding to open sheets and popovers.
  useEffect(() => {
    if (typeof window === 'undefined') return;
    const onWindowKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.defaultPrevented || event.key !== 'Escape') return;
      if (typeof document !== 'undefined' && document.querySelector('.sheet, .popover')) return;
      event.preventDefault();
      event.stopPropagation();
      cancelRef.current();
    };
    window.addEventListener('keydown', onWindowKeyDown, { capture: true });
    return () => window.removeEventListener('keydown', onWindowKeyDown, { capture: true });
  }, []);

  // Commit the previewed MIDI timing into the selected region as one undoable edit.
  const apply = () => {
    if (committedRef.current || !state.canApply) return;
    if (state.clearingLegacy) {
      committedRef.current = true;
      onDone();
      return;
    }
    const owner =
      trackId ?? studio.view.project.tracks.find((track) => track.regions.some((item) => item.id === region.id))?.id;
    if (owner === undefined) return;
    const action = buildMidiRhythmApply(owner, region, quantize);
    if (!action) return;
    committedRef.current = true;
    studio.dispatch(action);
    onDone();
  };

  // Fallback Escape handler when MidiRhythmBar receives synthetic React keydown events without window dispatch.
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== 'Escape' || event.defaultPrevented) return;
    if (typeof document !== 'undefined' && document.querySelector('.sheet, .popover')) return;
    event.preventDefault();
    event.stopPropagation();
    cancel();
  };

  return (
    <MidiRhythmBar
      quantize={quantize}
      state={state}
      onPreview={preview}
      onFind={find}
      onCancel={cancel}
      onApply={apply}
      onKeyDown={onKeyDown}
    />
  );
}

/** Props for the presentational MIDI rhythm toolbar so it can be SSR-tested independently. */
export interface MidiRhythmBarProps {
  quantize: Quantize;
  state: MidiRhythmState;
  onPreview: (change: Partial<Quantize>) => void;
  /** Lets Roadie find the rhythm, as a preview. */
  onFind?: () => void;
  onCancel: () => void;
  onApply: () => void;
  onKeyDown?: (event: KeyboardEvent) => void;
}

/** Accessible MIDI rhythm toolbar: grid chooser, strength/swing sliders, MIDI status, Cancel and Apply. */
export function MidiRhythmBar({ quantize, state, onPreview, onFind, onCancel, onApply, onKeyDown }: MidiRhythmBarProps) {
  // Per-option disabled flags match ChooserProps and prevent changes on empty or muted regions.
  const gridOptions = MIDI_RHYTHM_GRIDS.map((option) => ({ ...option, disabled: !state.canEdit }));

  return (
    <div className="action-bar panel-bar" role="group" aria-label="MIDI rhythm fix" onKeyDown={onKeyDown}>
      <IconButton icon="left" label="Cancel MIDI rhythm fix" edge="start" onClick={onCancel} />
      {onFind && (
        <Button className="tidy-fix" title="Find the rhythm this was played in" disabled={!state.canEdit} onClick={onFind}>
          Fix it
        </Button>
      )}
      <Chooser
        label="MIDI grid"
        size="dense"
        options={gridOptions}
        value={quantize.grid}
        onChange={(grid) => onPreview({ grid })}
      />
      <Slider label="Strength" value={quantize.strength} disabled={!state.canAdjust} onChange={(strength) => onPreview({ strength })} />
      <Slider label="Swing" value={quantize.swing} disabled={!state.canAdjust} onChange={(swing) => onPreview({ swing })} />
      <output className="panel-note" aria-live="polite">
        {state.statusText}
      </output>
      <div className="panel-actions">
        <Button onClick={onCancel}>Cancel</Button>
        <Button variant="answer" aria-label={state.applyAriaLabel} disabled={!state.canApply} onClick={onApply}>
          {state.applyLabel}
        </Button>
      </div>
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
