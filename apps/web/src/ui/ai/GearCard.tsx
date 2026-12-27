/**
 * Interactive generative Amp Head & Stompbox Pedal cards inside Roadie Web.
 * Driven by live AG-UI `CUSTOM` (`roadie.ui.card`) events or built locally from any `Patch`.
 * Every control dispatches directly onto the armed track through `studio.dispatch`.
 */
import { useState } from 'react';
import { formatDeltaChip, type GenerativeCard, type JsonPatchOp, type PedalSlot } from '../../core/ai/agui';
import type { AmpMod, Patch } from '../../core/model';
import { useStudio, useView } from '../../core/react';
import { Lamp } from '../controls';

// ---------------------------------------------------------------- helper labels

const AMP_MODS: readonly { id: AmpMod; label: string }[] = [
  { id: 'stock', label: 'Stock' },
  { id: 'preampBoost', label: 'Boost' },
  { id: 'hotRod', label: 'Hot Rod' },
];

const PEDAL_SLOTS: readonly { slot: PedalSlot; label: string }[] = [
  { slot: 'comp', label: 'Leveler' },
  { slot: 'dirt', label: 'Dirt' },
  { slot: 'motion', label: 'Motion' },
  { slot: 'echo', label: 'Echo' },
  { slot: 'space', label: 'Space' },
];

/** Turn camelCase identifiers into readable labels. */
function labelize(id: string): string {
  return id.replace(/([A-Z])/g, ' $1').replace(/^./, (c) => c.toUpperCase());
}

/** Toggle a single pedalboard bypass switch while keeping the rest intact. */
function toggleBypass(patch: Patch, slot: PedalSlot): Patch {
  const b = { ...patch.bypass };
  if (slot === 'comp') b.leveler = !b.leveler;
  else if (slot === 'dirt') b.dirt = !b.dirt;
  else if (slot === 'motion') b.motion = !b.motion;
  else if (slot === 'echo') b.echo = !b.echo;
  else if (slot === 'space') b.space = !b.space;
  return { ...patch, bypass: b };
}

/** Read whether a pedal slot is currently active (not bypassed and non-empty). */
function slotActive(patch: Patch, slot: PedalSlot): boolean {
  if (slot === 'gate') return patch.shape.gate > 0.01;
  if (slot === 'comp') return patch.shape.squash > 0.01 && !patch.bypass.leveler;
  if (slot === 'dirt') return patch.dirt.kind !== 'none' && !patch.bypass.dirt;
  if (slot === 'motion') return patch.motion !== 'none' && (patch.macros[2] ?? 0) > 0 && !patch.bypass.motion;
  if (slot === 'echo') return (patch.macros[4] ?? 0) > 0 && !patch.bypass.echo;
  return ((patch.macros[3] ?? 0) > 0 || patch.shape.room > 0.01) && !patch.bypass.space;
}

/** Render the active model name for a stompbox slot. */
function slotKind(patch: Patch, slot: PedalSlot): string {
  if (slot === 'gate') return 'Gate';
  if (slot === 'comp') return labelize(patch.shape.comp);
  if (slot === 'dirt') return labelize(patch.dirt.kind);
  if (slot === 'motion') return labelize(patch.motion);
  if (slot === 'echo') return labelize(patch.shape.echoKind);
  return labelize(patch.shape.spaceKind);
}

// ---------------------------------------------------------------- component

/** Collapsible interactive Amp Head & Pedalboard cards bound directly to the armed track. */
export function GearCard({
  sound,
  cards,
  deltas,
}: {
  sound: Patch;
  cards?: readonly GenerativeCard[];
  deltas?: readonly JsonPatchOp[];
}) {
  const studio = useStudio();
  const track = useView((v) => v.project.tracks.find((t) => t.id === v.armed));
  const [open, setOpen] = useState(false);

  // Reflect live edits on the armed track when it holds this sound.
  const live = track && track.patch.id === sound.id ? track.patch : sound;
  const ampCard = cards?.find((c) => c.kind === 'amp');
  const prov = ampCard?.provenance ?? null;

  const update = (next: Patch) => {
    if (!track) return;
    studio.dispatch({ type: 'setSound', track: track.id, patch: next });
  };

  const setMacro = (index: number, pct: number) => {
    if (!track) return;
    studio.dispatch({ type: 'setMacro', track: track.id, index, value: Math.max(0, Math.min(1, pct / 100)) });
  };

  return (
    <div className="gear-card">
      <button
        type="button"
        className="gear-card-toggle"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      >
        <span className="gear-card-summary">
          <Lamp on={!live.bypass.amp} />
          <b>{labelize(live.shape.amp)}</b>
          <span>
            {labelize(live.shape.cab)} · {PEDAL_SLOTS.filter((s) => slotActive(live, s.slot)).length} pedals
          </span>
        </span>
        <span className="gear-card-action">{open ? 'Hide rig' : 'Tune rig'}</span>
      </button>

      {deltas && deltas.length > 0 && (
        <div className="gear-delta-row" aria-label="AG-UI state changes">
          {deltas.slice(0, 4).map((op) => (
            <span key={op.path} className="gear-delta-chip">
              {formatDeltaChip(op)}
            </span>
          ))}
        </div>
      )}

      {open && (
        <div className="gear-card-body">
          <section className="gear-amp" aria-label="Interactive amp card">
            <div className="gear-amp-head">
              <span className="gear-kicker">Amp head</span>
              <div className="gear-seg" role="group" aria-label="Amp circuit mod">
                {AMP_MODS.map((mod) => (
                  <button
                    key={mod.id}
                    type="button"
                    aria-pressed={live.shape.ampMod === mod.id}
                    onClick={() => update({ ...live, shape: { ...live.shape, ampMod: mod.id } })}
                  >
                    {mod.label}
                  </button>
                ))}
              </div>
            </div>
            <div className="gear-sliders">
              <label className="gear-slider">
                <span>Drive {Math.round((live.macros[1] ?? 0) * 100)}</span>
                <input
                  type="range"
                  min={0}
                  max={100}
                  value={Math.round((live.macros[1] ?? 0) * 100)}
                  onChange={(e) => setMacro(1, Number(e.target.value))}
                />
              </label>
              <label className="gear-slider">
                <span>Tone {Math.round((live.macros[0] ?? 0.5) * 100)}</span>
                <input
                  type="range"
                  min={0}
                  max={100}
                  value={Math.round((live.macros[0] ?? 0.5) * 100)}
                  onChange={(e) => setMacro(0, Number(e.target.value))}
                />
              </label>
              <label className="gear-slider">
                <span>Room {Math.round(live.shape.room * 100)}</span>
                <input
                  type="range"
                  min={0}
                  max={100}
                  value={Math.round(live.shape.room * 100)}
                  onChange={(e) => update({ ...live, shape: { ...live.shape, room: Number(e.target.value) / 100 } })}
                />
              </label>
            </div>
            {prov && prov.history && (
              <p className="gear-plaque">
                <strong>{prov.name} ({prov.era})</strong> — {prov.history}{' '}
                {prov.sourceUrl.startsWith('https://') && (
                  <a href={prov.sourceUrl} target="_blank" rel="noopener noreferrer">
                    {prov.sourceLabel}
                  </a>
                )}
              </p>
            )}
          </section>

          <section className="gear-pedals" aria-label="Interactive pedal cards">
            <span className="gear-kicker">Stompboxes</span>
            <div className="gear-pedal-grid">
              {PEDAL_SLOTS.map(({ slot, label }) => {
                const active = slotActive(live, slot);
                return (
                  <button
                    key={slot}
                    type="button"
                    className="gear-pedal"
                    data-active={active || undefined}
                    aria-pressed={active}
                    onClick={() => update(toggleBypass(live, slot))}
                  >
                    <span className="gear-pedal-top">
                      <span>{label}</span>
                      <Lamp on={active} />
                    </span>
                    <b>{slotKind(live, slot)}</b>
                  </button>
                );
              })}
            </div>
          </section>
        </div>
      )}
    </div>
  );
}
