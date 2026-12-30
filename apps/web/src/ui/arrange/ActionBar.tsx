import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode, type Ref } from 'react';
import { barBeat } from '../../core/music';
import type { Quantize, Region, TimeSig } from '../../core/model';
import { useJam, useStudio } from '../../core/react';
import { Button, Caret, Chooser, Fader, Icon, IconButton, Menu, type IconName, type MenuItem } from '../controls';
import { TINY_QUERY, useMediaQuery } from '../mobile/viewport';
import { setSelection, useSelection } from '../selection';
import { deleteRegions, duplicateRegions, endOf, holds, muteRegions, splitAt, type Place } from './commands';
import {
  buildMidiRhythmApply,
  clampGrid,
  clampUnit,
  MIDI_RHYTHM_GRIDS,
  midiRhythmState,
  quantizeEquals,
  type MidiRhythmState,
} from './rhythm';

/** What can be done to the selected region. "Tidy timing" and "Transpose" open in its place. */
export function ActionBar({ place, onEdit }: { place: Place; onEdit: () => void }) {
  const studio = useStudio();
  const isTiny = useIsTiny();
  const [panel, setPanel] = useState<'tidy' | 'transpose' | null>(null);
  const { track, region } = place;
  useEffect(() => setPanel(null), [region.id]);

  if (panel === 'tidy') return <TidyPanel key={region.id} trackId={track.id} region={region} onDone={() => setPanel(null)} />;
  if (panel === 'transpose') return <TransposePanel region={region} onDone={() => setPanel(null)} />;

  const duplicate: MenuItem = { label: 'Duplicate', icon: 'duplicate', onSelect: () => duplicateRegions(studio, [place]) };
  const { grid } = region.quantize;
  const more = (): MenuItem[] => [
    ...(isTiny ? [duplicate] : []),
    {
      label: 'Split at playhead',
      icon: 'split',
      // Choosing it all the same says what is missing.
      detail: holds(region, studio.playheadTick()) ? undefined : 'The playhead is not in this block',
      onSelect: () => {
        const rolling = studio.status.state !== 'stopped';
        studio.dispatch({ type: 'splitRegion', region: region.id, at: splitAt(studio.playheadTick(), rolling, studio.view) });
      },
    },
    {
      label: 'Tidy timing',
      icon: 'clock',
      detail: grid > 0 ? (MIDI_RHYTHM_GRIDS.find(({ value }) => value === grid)?.label ?? 'On') : undefined,
      onSelect: () => setPanel('tidy'),
    },
    ...(track.patch.category === 'drums'
      ? []
      : [
          {
            label: 'Transpose',
            icon: 'transpose',
            detail: region.transpose === 0 ? undefined : transposeText(region.transpose),
            onSelect: () => setPanel('transpose'),
          } satisfies MenuItem,
        ]),
    muteItem(region.muted, () => muteRegions(studio, [place])),
  ];

  return (
    <Actions label={`Block ${region.name}`} title={region.name} detail={barsOf([region], studio.view.project.timeSig)}>
      <Action cell="edit" icon="pencil" onClick={onEdit}>
        Edit
      </Action>
      {!isTiny && (
        <Action cell="duplicate" icon="duplicate" onClick={duplicate.onSelect}>
          Duplicate
        </Action>
      )}
      <SelectAction />
      <MenuAction cell="more" icon="more" label={`More for ${region.name}`} on={grid > 0 || region.transpose !== 0 || region.muted} items={more}>
        More
      </MenuAction>
      <Action cell="delete" icon="trash" className="danger" onClick={() => deleteRegions(studio, [place])}>
        Delete
      </Action>
    </Actions>
  );
}

/** What can be done to several regions together. */
export function GroupBar({ places }: { places: readonly Place[] }) {
  const studio = useStudio();
  const isTiny = useIsTiny();
  const duplicate: MenuItem = { label: 'Duplicate', icon: 'duplicate', onSelect: () => duplicateRegions(studio, places) };
  const isMuted = places.every(({ region }) => region.muted);
  const more = () => [...(isTiny ? [duplicate] : []), muteItem(isMuted, () => muteRegions(studio, places))];
  const title = `${places.length} blocks`;
  return (
    <Actions label={title} title={title} detail={barsOf(places.map(({ region }) => region), studio.view.project.timeSig)} several>
      {!isTiny && (
        <Action cell="duplicate" icon="duplicate" onClick={duplicate.onSelect}>
          Duplicate
        </Action>
      )}
      <SelectAction />
      <MenuAction cell="more" icon="more" label={`More for ${title}`} on={isMuted} items={more}>
        More
      </MenuAction>
      <Action cell="delete" icon="trash" className="danger" onClick={() => deleteRegions(studio, places)}>
        Delete
      </Action>
    </Actions>
  );
}

const muteItem = (isMuted: boolean, onSelect: () => void): MenuItem => ({ label: isMuted ? 'Unmute' : 'Mute', icon: 'mute', onSelect });

/** There Duplicate stands in More, so that every action keeps its 48 px. */
const tiny = globalThis.matchMedia?.(TINY_QUERY) ?? null;
export const useIsTiny = (): boolean => useMediaQuery(tiny);

/** From the first bar that any of them is in to the last. */
export function barsOf(regions: readonly Region[], sig: TimeSig): string {
  const from = barBeat(Math.min(...regions.map(({ start }) => start)), sig).bar;
  const to = barBeat(Math.max(...regions.map(endOf)) - 1, sig).bar;
  return from === to ? `Bar ${from}` : `Bars ${from} to ${to}`;
}

/**
 * The places of the line at the foot. They are always in this order, and in a narrow window each stays where it is when
 * others are missing, so that a finger finds it again.
 */
export type Cell = 'edit' | 'copy' | 'paste' | 'duplicate' | 'select' | 'more' | 'delete';

interface ActionsProps {
  label: string;
  title: string;
  detail: string;
  several?: boolean;
  children: ReactNode;
}

/** What is selected, and what can be done with it. */
function Actions({ label, title, detail, several, children }: ActionsProps) {
  const isGuest = useJam() !== null;
  return (
    <div className="action-bar" role="toolbar" aria-label={label} data-cells={isGuest ? 'guest' : 'own'} data-several={several}>
      <p className="action-what">
        <b>{title}</b>
        <small>{detail}</small>
      </p>
      {children}
    </div>
  );
}

interface ActionProps {
  icon: IconName;
  onClick: () => void;
  /** Its place in the line, if that has places. */
  cell?: Cell;
  /** Something opens next to it, or in the place of this line. */
  opens?: boolean;
  /** For what a button opens, as in `aria-expanded`. */
  isOpen?: boolean;
  /** Already applied to the region, or switched on. */
  on?: boolean;
  /** It is a switch. */
  isSwitch?: boolean;
  dim?: boolean;
  disabled?: boolean;
  title?: string;
  /** Read aloud, where the word alone says too little. */
  'aria-label'?: string;
  className?: string;
  ref?: Ref<HTMLButtonElement>;
  children: ReactNode;
}

export function Action({ icon, onClick, cell, opens, isOpen, on, isSwitch, dim, className = '', children, ...rest }: ActionProps) {
  return (
    <button
      type="button"
      {...rest}
      className={`action ${className}`}
      style={cell && { gridArea: cell }}
      aria-haspopup={isOpen === undefined ? undefined : 'menu'}
      aria-expanded={isOpen}
      aria-pressed={isSwitch ? Boolean(on) : undefined}
      data-on={on || undefined}
      data-dim={dim || undefined}
      onClick={onClick}
    >
      <Icon name={icon} size={22} />
      <span>{children}</span>
      {opens && <Caret />}
    </button>
  );
}

/** For choosing several by finger, as in the note editor. Guests change one region at a time, so they have none. */
export function SelectAction() {
  const isGuest = useJam() !== null;
  const on = useSelection((s) => s.selecting);
  if (isGuest) return null;
  return (
    <Action cell="select" icon="select" isSwitch on={on} onClick={() => setSelection({ selecting: !on })}>
      Select
    </Action>
  );
}

interface MenuActionProps extends Pick<ActionProps, 'icon' | 'cell' | 'on'> {
  /** Read aloud for the menu. */
  label: string;
  /** Asked for when it opens, and then they stay as they are. */
  items: () => readonly MenuItem[];
  children: string;
}

/** A place in the line that opens a list. `on`: something in there is applied. */
export function MenuAction({ label, items, children, ...look }: MenuActionProps) {
  const button = useRef<HTMLButtonElement>(null);
  const [shown, show] = useState<readonly MenuItem[] | null>(null);
  return (
    <>
      <Action {...look} ref={button} opens isOpen={shown !== null} onClick={() => show(shown ? null : items())}>
        {children}
      </Action>
      {shown && <Menu label={label} items={shown} anchor={button} onClose={() => show(null)} />}
    </>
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

/** "Tidy timing" for the selected region: live non-destructive preview plus one-step Apply or Cancel. */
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

/** Props for the presentational "Tidy timing" toolbar so it can be SSR-tested independently. */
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

/** Accessible "Tidy timing" toolbar: grid chooser, strength/swing sliders, MIDI status, Cancel and Apply. */
export function MidiRhythmBar({ quantize, state, onPreview, onFind, onCancel, onApply, onKeyDown }: MidiRhythmBarProps) {
  // Per-option disabled flags match ChooserProps and prevent changes on empty or muted regions.
  const gridOptions = MIDI_RHYTHM_GRIDS.map((option) => ({ ...option, disabled: !state.canEdit }));

  return (
    <div className="action-bar panel-bar tidy-bar" role="group" aria-label="Tidy timing" onKeyDown={onKeyDown}>
      <IconButton icon="left" label="Cancel tidy timing" edge="start" onClick={onCancel} />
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
    <div className="action-bar panel-bar transpose-bar" role="group" aria-label="Transpose">
      <IconButton icon="left" label="Back" edge="start" onClick={onDone} />
      <Action icon="down" onClick={() => by(-12)}>
        Octave down
      </Action>
      <Action icon="minus" aria-label="Semitone down" onClick={() => by(-1)}>
        Semitone
      </Action>
      <output className="panel-value" aria-live="polite">
        {transposeText(region.transpose)}
      </output>
      <Action icon="plus" aria-label="Semitone up" onClick={() => by(1)}>
        Semitone
      </Action>
      <Action icon="up" onClick={() => by(12)}>
        Octave up
      </Action>
      <Button className="panel-done" variant="answer" onClick={onDone}>
        Done
      </Button>
    </div>
  );
}
