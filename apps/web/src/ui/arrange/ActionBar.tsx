import { useEffect, useEffectEvent, useRef, useState, type KeyboardEvent, type ReactNode, type Ref } from 'react';
import type { Chosen, ClipInfo, Quantize, Region, SectionSpan, TimeSig } from '../../core/model';
import { useFrame, useJam, useStudio, useView } from '../../core/react';
import { Button, Caret, Chooser, Fader, Icon, Menu, type IconName, type MenuItem } from '../controls';
import { setSelection, useSelection } from '../selection';
import {
  allOf,
  barAt,
  clipLands,
  clipName,
  copyChosen,
  cutChosen,
  deleteChosen,
  deleteRegions,
  duplicateChosen,
  duplicateRegions,
  endOf,
  holds,
  muteRegions,
  pasteAt,
  splitAt,
  type Place,
} from './commands';
import { askToDelete, askToDuplicate } from './question';
import { useIsCompact, useIsTiny } from './room';
import {
  buildMidiRhythmApply,
  clampGrid,
  clampUnit,
  MIDI_RHYTHM_GRIDS,
  midiRhythmState,
  quantizeEquals,
  type MidiRhythmState,
} from './rhythm';

interface Made {
  /** Called once Paste or Duplicate have selected what they made, so that it can be brought into sight. */
  onMade?: () => void;
}

/** What can be done to the selected region. "Tidy timing" and "Transpose" open in its place. */
export function ActionBar({ place, onEdit, onMade }: { place: Place; onEdit: () => void } & Made) {
  const studio = useStudio();
  const isGuest = useJam() !== null;
  // There Duplicate stands in More, so that every action keeps its 48 px.
  const isTiny = useIsTiny();
  const [panel, setPanel] = useState<'tidy' | 'transpose' | null>(null);
  const { track, region } = place;
  useEffect(() => setPanel(null), [region.id]);

  if (panel === 'tidy') return <TidyPanel key={region.id} trackId={track.id} region={region} onDone={() => setPanel(null)} />;
  if (panel === 'transpose') return <TransposePanel key={region.id} region={region} onDone={() => setPanel(null)} />;

  const what = allOf([place]);
  const duplicate = duplicateItem(() => askToDuplicate(studio, [place], onMade));
  const { grid } = region.quantize;
  const more = (): MenuItem[] => [
    ...(isTiny ? [duplicate] : []),
    ...(isGuest ? [] : [cutItem(() => cutChosen(studio, what))]),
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
      <CopyAction what={what} />
      <PasteAction onMade={onMade} />
      {!isTiny && (
        <Action cell="duplicate" icon="duplicate" onClick={duplicate.onSelect}>
          Duplicate
        </Action>
      )}
      <SelectAction />
      <MenuAction cell="more" icon="more" label={`More for ${region.name}`} on={grid > 0 || region.transpose !== 0 || region.muted} items={more}>
        More
      </MenuAction>
      <Action cell="delete" icon="trash" className="danger" onClick={() => askToDelete(studio, [place])}>
        Delete
      </Action>
    </Actions>
  );
}

/** What can be done to several regions together. */
export function GroupBar({ places, onMade }: { places: readonly Place[] } & Made) {
  const studio = useStudio();
  const isTiny = useIsTiny();
  const what = allOf(places);
  const duplicate = duplicateItem(() => duplicateRegions(studio, places), onMade);
  const isMuted = places.every(({ region }) => region.muted);
  const more = () => [
    ...(isTiny ? [duplicate] : []),
    cutItem(() => cutChosen(studio, what)),
    muteItem(isMuted, () => muteRegions(studio, places)),
  ];
  const title = `${places.length} blocks`;
  return (
    <Actions label={title} title={title} detail={barsOf(places.map(({ region }) => region), studio.view.project.timeSig)}>
      <CopyAction what={what} />
      <PasteAction onMade={onMade} />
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

/**
 * What can be done to a section. Duplicate, Cut and Delete move the rest of the song here, while for a block they leave
 * it alone. So that is written there before the tap: below their words, or beside the name of the section where a word
 * stands under its icon.
 */
export function SectionBar({ span, onRename, onMade }: { span: SectionSpan; onRename: (button: HTMLElement) => void } & Made) {
  const studio = useStudio();
  const isCompact = useIsCompact();
  const isTiny = useIsTiny();
  const what: Chosen = { type: 'section', id: span.id };
  const duplicate = duplicateItem(() => duplicateChosen(studio, what), onMade);
  const more = () => [
    ...(isTiny ? [{ ...duplicate, detail: LATER }] : []),
    { ...cutItem(() => cutChosen(studio, what)), detail: EARLIER },
  ];
  return (
    <Actions
      label={`Section ${span.name}`}
      title={span.name}
      detail={barsFrom(span.start, span.end, studio.view.project.timeSig)}
      warning={!isCompact ? undefined : isTiny ? 'Delete moves the rest' : 'Duplicate and Delete move the rest'}
    >
      <Action cell="edit" icon="pencil" aria-haspopup="dialog" onClick={onRename}>
        Rename
      </Action>
      <CopyAction what={what} />
      <PasteAction onMade={onMade} />
      {!isTiny && (
        <Action cell="duplicate" icon="duplicate" aria-label={`Duplicate. ${LATER}`} onClick={duplicate.onSelect}>
          Duplicate
        </Action>
      )}
      {!isCompact && <Below cell="duplicate">makes room</Below>}
      <SelectAction />
      <MenuAction cell="more" icon="more" label={`More for ${span.name}`} items={more}>
        More
      </MenuAction>
      <Action cell="delete" icon="trash" className="danger" aria-label={`Delete. ${EARLIER}`} onClick={() => deleteChosen(studio, what)}>
        Delete
      </Action>
      {!isCompact && <Below cell="delete">closes the gap</Below>}
    </Actions>
  );
}

/** Read aloud, and in More. */
const LATER = 'Moves the rest of the song later';
const EARLIER = 'Moves the rest of the song earlier';

/** A second line for a button, which says that itself to a screen reader. */
const Below = ({ cell, children }: { cell: Cell; children: string }) => (
  <p className="action-line" style={{ gridArea: cell }} aria-hidden="true">
    {children}
  </p>
);

const duplicateItem = (duplicate: () => void, onMade?: () => void): MenuItem => ({
  label: 'Duplicate',
  icon: 'duplicate',
  onSelect: () => {
    duplicate();
    onMade?.();
  },
});
const cutItem = (onSelect: () => void): MenuItem => ({ label: 'Cut', icon: 'cut', onSelect });
const muteItem = (isMuted: boolean, onSelect: () => void): MenuItem => ({ label: isMuted ? 'Unmute' : 'Mute', icon: 'mute', onSelect });

/** From the bar in which something begins to the one in which it ends. */
export function barsFrom(start: number, end: number, sig: TimeSig): string {
  const [from, to] = [barAt(start, sig), barAt(end - 1, sig)];
  return from === to ? `Bar ${from}` : `Bars ${from} to ${to}`;
}
/** From the first bar that any of them is in to the last. */
export const barsOf = (regions: readonly Region[], sig: TimeSig): string =>
  barsFrom(Math.min(...regions.map(({ start }) => start)), Math.max(...regions.map(endOf)), sig);

/**
 * The places of the line at the foot. They are always in this order, and in a narrow window each stays where it is when
 * others are missing, so that a finger finds it again.
 */
export type Cell = 'edit' | 'copy' | 'paste' | 'duplicate' | 'select' | 'more' | 'delete';

interface ActionsProps {
  label: string;
  title: string;
  detail: string;
  /** What to know before a tap. The buttons say it themselves to a screen reader. */
  warning?: string;
  children: ReactNode;
}

/** What is selected, and what can be done with it. */
function Actions({ label, title, detail, warning, children }: ActionsProps) {
  return (
    <div className="action-bar" role="toolbar" aria-label={label} {...useCells()} data-warns={warning !== undefined || undefined}>
      <p className="action-what">
        <b>{title}</b>
        {warning === undefined ? (
          <small>{detail}</small>
        ) : (
          <span className="action-warning">
            <small>{detail}</small>
            <small aria-hidden="true">{warning}</small>
          </span>
        )}
      </p>
      {children}
    </div>
  );
}

/** Which places the line has, for the styles: guests have fewer, and Paste needs a line of its own words. */
export function useCells() {
  const isGuest = useJam() !== null;
  const hasClip = useView((view) => view.clip !== null);
  return { 'data-cells': isGuest ? 'guest' : 'own', 'data-clip': hasClip || undefined };
}

interface ActionProps {
  icon: IconName;
  onClick: (button: HTMLButtonElement) => void;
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
  /** It has nothing to do as long as nothing is chosen, and keeps its place. */
  dim?: boolean;
  disabled?: boolean;
  title?: string;
  /** Read aloud, where the word alone says too little. */
  'aria-label'?: string;
  'aria-description'?: string;
  'aria-haspopup'?: 'dialog';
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
      aria-haspopup={isOpen === undefined ? rest['aria-haspopup'] : 'menu'}
      aria-expanded={isOpen}
      aria-pressed={isSwitch ? Boolean(on) : undefined}
      aria-disabled={dim || undefined}
      data-on={on || undefined}
      onClick={(event) => onClick(event.currentTarget)}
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

/** Guests do not copy: what they see of the song is the host's. */
function CopyAction({ what }: { what: Chosen }) {
  const studio = useStudio();
  const isGuest = useJam() !== null;
  if (isGuest) return null;
  return (
    <Action cell="copy" icon="copy" onClick={() => copyChosen(studio, what)}>
      Copy
    </Action>
  );
}

/** There once something was copied. */
export function PasteAction({ onMade }: Made) {
  const clip = useView((view) => view.clip);
  return clip && <Paste clip={clip} onMade={onMade} />;
}

/** Where it goes is on the button, and beside it what it does to the rest of the song. */
function Paste({ clip, onMade }: { clip: ClipInfo } & Made) {
  const studio = useStudio();
  const isCompact = useIsCompact();
  const bar = usePlayheadBar();
  const where = `Paste at bar ${bar}`;
  const [name, lands] = [clipName(clip), clipLands(clip)];
  const paste = () => {
    // The bar that is written there, even if the song has played on since.
    pasteAt(studio, bar);
    onMade?.();
  };
  return (
    <>
      <Action cell="paste" icon="paste" aria-label={where} aria-description={`${name}, ${lands}`} onClick={paste}>
        {isCompact ? 'Paste' : where}
      </Action>
      <p className="paste-line" aria-hidden="true">
        {isCompact && `${where}: `}
        <span>
          <span>{name}</span>
          {`, ${lands}`}
        </span>
      </p>
    </>
  );
}

/** Goes along with the playhead, and draws again only when that is in another bar. */
function usePlayheadBar(): number {
  const studio = useStudio();
  const sig = useView((view) => view.project.timeSig);
  const [bar, setBar] = useState(() => barAt(studio.playheadTick(), sig));
  useFrame((_, playhead) => {
    const now = barAt(playhead, sig);
    if (now !== bar) setBar(now);
  });
  return bar;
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

/** Escape leaves a panel as its Cancel does, and nothing else with it. What is open above the panel comes first. */
function useEscape(cancel: () => void): void {
  const leave = useEffectEvent(cancel);
  useEffect(() => {
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.defaultPrevented || event.key !== 'Escape' || document.querySelector('.sheet, .popover')) return;
      event.preventDefault();
      event.stopPropagation();
      leave();
    };
    window.addEventListener('keydown', onKeyDown, { capture: true });
    return () => window.removeEventListener('keydown', onKeyDown, { capture: true });
  }, []);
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
  useEscape(cancel);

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

/** Give it a `key` per region. */
export function TransposePanel({ region, onDone }: { region: Region; onDone: () => void }) {
  const studio = useStudio();
  useOneStep();
  const [before] = useState(region.transpose);
  const latest = useRef(region);
  latest.current = region;
  const to = (semitones: number) => studio.dispatch({ type: 'transposeRegion', region: region.id, semitones });
  const by = (n: number) => to(Math.max(-48, Math.min(48, latest.current.transpose + n)));
  const cancel = () => {
    if (latest.current.transpose !== before) to(before);
    onDone();
  };
  useEscape(cancel);
  return (
    <div className="action-bar panel-bar transpose-bar" role="group" aria-label="Transpose">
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
      <div className="panel-actions">
        <Button onClick={cancel}>Cancel</Button>
        <Button variant="answer" onClick={onDone}>
          Done
        </Button>
      </div>
    </div>
  );
}
