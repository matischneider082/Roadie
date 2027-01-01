import { useRef, useState } from 'react';
import { MACRO_NAMES } from '../../core/music';
import { Button, Chooser, Popover } from '../controls';
import { ExtraSwitches } from '../extras/ExtraSwitches';
import { folded, openHandsFree } from './state';
import { Swaps } from './Swaps';
import { BARS } from './words';
import { dockGroups, docks, isDefaultWorkspace, resetLayout, setDock, swapControls, workspace, type Dock, type Workspace } from './workspace';
import './layout.css';

/** Lookup table from dock key to its tuple metadata for grouped rendering. */
const DOCK_BY_KEY = Object.fromEntries(docks.map((entry) => [entry[0], entry])) as Record<Dock, (typeof docks)[number]>;

/** Workstation layout button and anchored popover for arranging bars, panels, sliders and extras. */
export function Layout() {
  const anchor = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  // The panel gives way to the bars that it moves.
  workspace.use();
  const close = () => setOpen(false);
  return (
    <>
      <Button
        ref={anchor}
        className="layout-button"
        opens
        aria-haspopup="dialog"
        aria-expanded={open}
        title={BARS.Layout}
        onClick={() => setOpen(!open)}
      >
        Layout
      </Button>
      {open && (
        <Popover anchor={anchor} keepsFree=".top-bar, .second-row" label="Layout" className="layout-panel" onClose={close}>
          <LayoutEditor close={close} />
        </Popover>
      )}
    </>
  );
}

/** How the bars, the panels and the sliders are arranged, and the extras. What is chosen shows at once, behind the panel. */
export function LayoutEditor({ close }: { close: () => void }) {
  const layout = workspace.use();
  const foldedPanel = folded.use();
  /** What a reset has taken, for as long as the panel is open. */
  const [before, keep] = useState<{ layout: Workspace; foldedPanel: typeof foldedPanel } | null>(null);
  const isCustom = !isDefaultWorkspace(layout) || foldedPanel !== 'none';

  const reset = () => {
    keep({ layout, foldedPanel });
    resetLayout();
    folded.set('none');
  };
  const putBack = () => {
    workspace.set(before!.layout);
    folded.set(before!.foldedPanel);
    keep(null);
  };
  return (
    <>
      <div className="layout-head">
        <h2>Layout</h2>
        <span className="layout-state" role="status">
          {isCustom ? 'Customised' : 'Default'}
        </span>
      </div>
      <div className="layout-body scrolls">
        {dockGroups.map((group) => (
          <section key={group.id} aria-label={group.title}>
            <h3>{group.title}</h3>
            {group.keys.map((key) => (
              <Side key={key} dock={key} layout={layout} />
            ))}
          </section>
        ))}
        <section aria-label="Order of the sliders">
          <h3>Order of the sliders</h3>
          {/* A reset also lets go of a name that was picked. */}
          <Swaps
            key={before ? 'reset' : 'own'}
            label="Order of the sliders"
            names={layout.controls.map((i) => MACRO_NAMES[i]!)}
            onSwap={(a, b) => swapControls(a, b, 'controls')}
          />
        </section>
        <section aria-label="Extras">
          <h3>Extras</h3>
          <ExtraSwitches />
        </section>
      </div>
      <div className="layout-actions">
        {/* One button, so that it keeps the focus. */}
        <Button edge="start" disabled={!before && !isCustom} onClick={before ? putBack : reset}>
          {before ? 'Put my layout back' : 'Reset layout'}
        </Button>
        <Button
          onClick={() => {
            close();
            openHandsFree();
          }}
        >
          Teach a pedal or knob
        </Button>
        <Button variant="answer" onClick={close}>
          Done
        </Button>
      </div>
    </>
  );
}

/** Which edge one of them stands at. */
function Side({ dock, layout }: { dock: Dock; layout: Workspace }) {
  const [, title, first, second] = DOCK_BY_KEY[dock];
  const isFloating = dock === 'panelLeft' && layout.agentMode === 'floating';
  const sides = first === 'Bottom' || first === 'Right' ? [second, first] : [first, second];
  return (
    <div className="dock-row">
      <span className="dock-label">
        <strong>{title}</strong>
        {isFloating && <small>Floating — choose a side to dock</small>}
      </span>
      <Chooser<string>
        label={title}
        options={sides.map((side) => ({ value: side, label: side }))}
        value={isFloating ? '' : layout[dock] ? second : first}
        onChange={(side) => setDock(dock, side === second)}
      />
    </div>
  );
}
