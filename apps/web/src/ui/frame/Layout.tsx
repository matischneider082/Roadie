import { useRef, useState, type PointerEvent } from 'react';
import { MACRO_NAMES } from '../../core/music';
import { Button, Popover } from '../controls';
import { ExtraSwitches } from '../extras/ExtraSwitches';
import { COMMANDS } from '../guitar/commands';
import { folded } from './state';
import { docks, readWorkspace, swapControls, workspace } from './workspace';
import './layout.css';

export function Layout() {
  const anchor = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  const close = () => setOpen(false);
  return (
    <>
      <Button ref={anchor} className="layout-button" opens aria-expanded={open} onClick={() => setOpen(!open)}>Layout</Button>
      {open && <Popover anchor={anchor} label="Layout" className="layout-panel" onClose={close}>
        <Editor close={close} />
      </Popover>}
    </>
  );
}

function Editor({ close }: { close: () => void }) {
  const layout = workspace.use();
  const [selected, select] = useState<number>();
  const [midi, showMidi] = useState(false);
  const bank = midi ? 'midi' : 'controls';
  return (
    <>
      {!midi && docks.map(([key, title, first, second]) => {
        const choices = first === 'Bottom' || first === 'Right' ? [second, first] : [first, second];
        const place = (i: number) => workspace.set({ ...layout, [key]: choices[i] === second });
        return (
          <div key={key} className="dock-row">
            <span>{title}</span>
            <Slots label={title} names={choices} selected={choices.indexOf(layout[key] ? second : first)}
              click={place} drop={(_, i) => place(i)} />
          </div>
        );
      })}
      <p>{midi && 'Hands-free MIDI commands. '}Drag controls to swap them, or tap two names.</p>
      <Slots label={midi ? "Move MIDI" : "Move"} names={midi ? layout.midi.map((i) => COMMANDS[i]!.name) : layout.controls.map((i) => MACRO_NAMES[i]!)} selected={selected}
        click={(i) => {
          if (selected === undefined) return select(i);
          swapControls(selected, i, bank);
          select(undefined);
        }}
        drop={(i, j) => { swapControls(i, j, bank); select(undefined); }} />
      {!midi && <ExtraSwitches />}
      <div className="layout-actions">
        <Button onClick={() => { select(undefined); workspace.set(readWorkspace(null)); folded.set('none'); }}>Reset layout</Button>
        <Button onClick={() => { select(undefined); showMidi(!midi); }}>{midi ? 'Sections' : 'MIDI learn'}</Button>
        <Button variant="answer" onClick={close}>Done</Button>
      </div>
    </>
  );
}

/** Pointer capture keeps a drag local to one row. A normal click also works with a keyboard. */
function Slots({ label, names, selected, click, drop }: {
  label: string; names: string[]; selected?: number | undefined;
  click(i: number): void; drop(i: number, j: number): void;
}) {
  const drag = useRef<{ x: number; y: number; moved: boolean } | null>(null);
  const [over, mark] = useState<number>();
  const target = (e: PointerEvent<HTMLButtonElement>) => {
    const slot = document.elementFromPoint(e.clientX, e.clientY)?.closest('button');
    if (!slot || slot.parentElement !== e.currentTarget.parentElement) return;
    return Array.from(slot.parentElement!.children).indexOf(slot);
  };
  return (
    <div className="layout-slots" data-grid={names.length > 6 || undefined} role="group" aria-label={label}>
      {names.map((name, i) => (
        <button type="button" key={i} aria-label={`${label} ${name}`} aria-pressed={selected === i}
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
          onPointerCancel={() => { mark(undefined); drag.current = null; }}
          onClick={(e) => {
            if (!drag.current?.moved || e.detail === 0) click(i);
            drag.current = null;
          }}>
          {name}
        </button>
      ))}
    </div>
  );
}
