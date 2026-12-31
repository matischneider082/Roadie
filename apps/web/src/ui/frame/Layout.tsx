import { useRef, useState, type PointerEvent } from 'react';
import { MACRO_NAMES } from '../../core/music';
import { Button, Popover } from '../controls';
import { ExtraSwitches } from '../extras/ExtraSwitches';
import { COMMANDS } from '../guitar/commands';
import { folded } from './state';
import { dockGroups, docks, isDefaultWorkspace, readWorkspace, setDock, swapControls, workspace, type Dock } from './workspace';
import './layout.css';

/** Lookup table from dock key to its tuple metadata for grouped rendering. */
const DOCK_BY_KEY = Object.fromEntries(docks.map((entry) => [entry[0], entry])) as Record<Dock, (typeof docks)[number]>;

/** Workstation layout button and anchored popover for arranging bars, panels, sliders and extras. */
export function Layout() {
  const anchor = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  const close = () => setOpen(false);
  return (
    <>
      <Button
        ref={anchor}
        className="layout-button"
        opens
        aria-haspopup="dialog"
        aria-expanded={open}
        title="Arrange workstation bars, panels and controls"
        onClick={() => setOpen(!open)}
      >
        Layout
      </Button>
      {open && (
        <Popover anchor={anchor} label="Layout" className="layout-panel" onClose={close}>
          <LayoutEditor close={close} />
        </Popover>
      )}
    </>
  );
}

/** Grouped workspace layout editor clarifying relationships between bars, panels, sliders and MIDI commands. */
export function LayoutEditor({ close }: { close: () => void }) {
  const layout = workspace.use();
  const foldedPanel = folded.use();
  const [selected, select] = useState<number>();
  const [midi, showMidi] = useState(false);
  const bank = midi ? 'midi' : 'controls';
  const names = midi ? layout.midi.map((i) => COMMANDS[i]!.name) : layout.controls.map((i) => MACRO_NAMES[i]!);
  const selectedName = selected === undefined ? null : names[selected] ?? null;
  const isCustom = !isDefaultWorkspace(layout) || foldedPanel !== 'none';
  return (
    <>
      <div className="layout-head">
        <h2>{midi ? 'MIDI learn' : 'Workspace layout'}</h2>
        <span className="layout-state">{isCustom ? 'Customised' : 'Default'}</span>
      </div>
      {!midi &&
        dockGroups.map((group) => (
          <section key={group.id} className="layout-section" aria-label={group.title}>
            <h3 className="layout-section-title">{group.title}</h3>
            {group.keys.map((key) => {
              const [, title, first, second] = DOCK_BY_KEY[key];
              const choices = first === 'Bottom' || first === 'Right' ? [second, first] : [first, second];
              const floatingPanel = key === 'panelLeft' && layout.agentMode === 'floating';
              const place = (i: number) => setDock(key, choices[i] === second);
              return (
                <div key={key} className="dock-row">
                  <span className="dock-label">
                    <strong>{title}</strong>
                    {floatingPanel && <small className="dock-status">Floating — choose a side to dock</small>}
                  </span>
                  <Slots
                    label={title}
                    names={choices}
                    selected={floatingPanel ? undefined : choices.indexOf(layout[key] ? second : first)}
                    click={place}
                    drop={(_, i) => place(i)}
                  />
                </div>
              );
            })}
          </section>
        ))}
      <section className="layout-section" aria-label={midi ? 'Hands-free MIDI commands' : 'Sound sliders'}>
        <h3 className="layout-section-title">{midi ? 'Hands-free MIDI commands' : 'Sound sliders'}</h3>
        <p className="layout-hint" role={selectedName ? 'status' : undefined} data-picking={selectedName ? '' : undefined}>
          {selectedName
            ? `Tap another slot to swap with ${selectedName}, or tap ${selectedName} again to cancel.`
            : `${midi ? 'Hands-free MIDI commands. ' : ''}Drag controls to swap them, or tap two names.`}
        </p>
        <Slots
          label={midi ? 'Move MIDI' : 'Move'}
          names={names}
          selected={selected}
          click={(i) => {
            if (selected === undefined) return select(i);
            if (selected === i) return select(undefined);
            swapControls(selected, i, bank);
            select(undefined);
          }}
          drop={(i, j) => {
            swapControls(i, j, bank);
            select(undefined);
          }}
        />
      </section>
      {!midi && (
        <section className="layout-section" aria-label="Extras">
          <h3 className="layout-section-title">Extras</h3>
          <ExtraSwitches />
        </section>
      )}
      <div className="layout-actions">
        <Button
          onClick={() => {
            select(undefined);
            workspace.set(readWorkspace(null));
            folded.set('none');
          }}
        >
          Reset layout
        </Button>
        <Button
          onClick={() => {
            select(undefined);
            showMidi(!midi);
          }}
        >
          {midi ? 'Controls' : 'MIDI learn'}
        </Button>
        <Button variant="answer" onClick={close}>
          Done
        </Button>
      </div>
    </>
  );
}

/** Pointer capture keeps a drag local to one row. A normal click also works with a keyboard. */
function Slots({
  label,
  names,
  selected,
  click,
  drop,
}: {
  label: string;
  names: string[];
  selected?: number | undefined;
  click(i: number): void;
  drop(i: number, j: number): void;
}) {
  const drag = useRef<{ x: number; y: number; moved: boolean } | null>(null);
  const [over, mark] = useState<number>();
  /** Resolve the hovered sibling slot index under the current pointer coordinates. */
  const target = (e: PointerEvent<HTMLButtonElement>) => {
    const slot = document.elementFromPoint(e.clientX, e.clientY)?.closest('button');
    if (!slot || slot.parentElement !== e.currentTarget.parentElement) return;
    return Array.from(slot.parentElement!.children).indexOf(slot);
  };
  return (
    <div className="layout-slots" data-grid={names.length > 6 || undefined} role="group" aria-label={label}>
      {names.map((name, i) => (
        <button
          type="button"
          key={i}
          aria-label={`${label} ${name}`}
          aria-pressed={selected === i}
          data-drop={over === i || undefined}
          onPointerDown={(e) => {
            if (!e.isPrimary || e.button !== 0) return;
            e.currentTarget.setPointerCapture(e.pointerId);
            drag.current = { x: e.clientX, y: e.clientY, moved: false };
          }}
          onPointerMove={(e) => {
            if (!drag.current || !e.currentTarget.hasPointerCapture(e.pointerId)) return;
            if (Math.hypot(e.clientX - drag.current.x, e.clientY - drag.current.y) > 5) drag.current.moved = true;
            if (drag.current.moved) mark(target(e));
          }}
          onPointerUp={(e) => {
            mark(undefined);
            const j = target(e);
            if (drag.current?.moved && j !== undefined) drop(i, j);
          }}
          onPointerCancel={() => {
            mark(undefined);
            drag.current = null;
          }}
          onClick={(e) => {
            if (!drag.current?.moved || e.detail === 0) click(i);
            drag.current = null;
          }}
        >
          {name}
        </button>
      ))}
    </div>
  );
}
