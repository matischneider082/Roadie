/**
 * Stomp Deck surface: giant 6-stompbox tactile grid (`Leveler`, `Dirt`, `Amp`, `Motion`, `Echo`, `Space`)
 * with warm status lamps, live kind labels, single-tap bypass via `runRemote`, and an expandable Tone & Rig Drawer.
 */
import { useState } from 'react';
import type { Patch, Track } from '../../core/model';
import { MACRO_NAMES } from '../../core/music';
import { useStudio } from '../../core/react';
import { AMPS, DIRTS, MOTIONS, type Kind } from '../board/kinds';
import { isEmptyPlace, PEDALS, switchedOff, withAmp, withDirt, withMotion } from '../board/pedals';
import { Button, Lamp, Slider } from '../controls';
import { useUsual } from '../play/useUsual';
import { haptic, pedalSubtitle } from './logic';

export interface PedalsDeckProps {
  track: Track;
}

/** Giant 6-stompbox grid plus an expandable Tone & Rig Drawer for macros and quick Dirt/Amp/Motion selection. */
export function PedalsDeck({ track }: PedalsDeckProps) {
  const studio = useStudio();
  const [drawerOpen, setDrawerOpen] = useState(false);
  const usual = useUsual(track.patch);
  const sound = track.patch;

  /** Dispatch a sound edit (dirt, amp, or motion kind change) as one clean undo step. */
  const setSound = (patch: Patch) => {
    haptic(10);
    studio.dispatch({ type: 'setSound', track: track.id, patch });
    studio.dispatch({ type: 'endGesture' });
  };

  return (
    <div className="ctrl-pedals">
      <div className="ctrl-stomp-grid" role="group" aria-label="Pedalboard footswitches">
        {PEDALS.map((unit, index) => {
          const empty = isEmptyPlace(sound, unit.pedal);
          const on = !empty && !sound.bypass[unit.pedal];
          const subtitle = pedalSubtitle(sound, unit.pedal);
          const stateText = empty ? 'Empty' : on ? 'On' : 'Off';
          const press = () => {
            haptic(14);
            if (empty) {
              setDrawerOpen(true);
              return;
            }
            studio.dispatch({ type: 'runRemote', command: unit.command });
          };
          return (
            <button
              key={unit.pedal}
              type="button"
              role="switch"
              aria-checked={on}
              aria-label={`${unit.name}: ${subtitle}, ${stateText}`}
              className="ctrl-stomp"
              data-on={on || undefined}
              data-empty={empty || undefined}
              onClick={press}
            >
              <span className="ctrl-stomp-top">
                <span className="ctrl-stomp-num" aria-hidden="true">
                  {index + 1}
                </span>
                <span className="ctrl-stomp-state">{stateText}</span>
              </span>
              <span className="ctrl-stomp-ring" aria-hidden="true">
                <Lamp on={on} />
              </span>
              <span className="ctrl-stomp-name">{unit.name}</span>
              <span className="ctrl-stomp-kind">{subtitle}</span>
            </button>
          );
        })}
      </div>

      <div className="ctrl-drawer-bar">
        <Button
          icon="sliders"
          opens
          here={drawerOpen}
          aria-expanded={drawerOpen}
          className="ctrl-drawer-toggle"
          onClick={() => {
            haptic(8);
            setDrawerOpen((open) => !open);
          }}
        >
          Tone &amp; Rig
        </Button>
      </div>

      {drawerOpen && (
        <section className="ctrl-drawer" aria-label="Tone and rig controls">
          <div className="ctrl-macro-row" role="group" aria-label="Six tone sliders">
            {MACRO_NAMES.map((name, i) => {
              const off = switchedOff(sound, i);
              return (
                <Slider
                  key={name}
                  className="ctrl-macro"
                  name={name}
                  value={sound.macros[i] ?? 0}
                  usual={usual?.macros[i]}
                  onChange={(value) => studio.dispatch({ type: 'setMacro', track: track.id, index: i, value })}
                  onEnd={() => studio.dispatch({ type: 'endGesture' })}
                  onSwitchOn={
                    off
                      ? () => {
                          haptic(12);
                          studio.dispatch({ type: 'runRemote', command: off.command });
                        }
                      : undefined
                  }
                />
              );
            })}
          </div>

          <div className="ctrl-kind-rows">
            <KindRow
              label="Dirt"
              kinds={DIRTS}
              value={sound.dirt.kind}
              onChoose={(kind) => setSound(withDirt(sound, kind))}
            />
            <KindRow
              label="Amp"
              kinds={AMPS}
              value={sound.shape.amp}
              onChoose={(amp) => setSound(withAmp(sound, amp))}
            />
            <KindRow
              label="Motion"
              kinds={MOTIONS}
              value={sound.motion}
              onChoose={(motion) => setSound(withMotion(sound, motion))}
            />
          </div>
        </section>
      )}
    </div>
  );
}

interface KindRowProps<T extends string> {
  label: string;
  kinds: readonly Kind<T>[];
  value: T;
  onChoose: (value: T) => void;
}

/** Inline scrollable kind selector with ivory underline on the active choice (`look.md` Rule 3). */
function KindRow<T extends string>({ label, kinds, value, onChoose }: KindRowProps<T>) {
  return (
    <div className="ctrl-kind-row" role="radiogroup" aria-label={`${label} kind`}>
      <span className="ctrl-kind-label">{label}</span>
      <div className="ctrl-kind-list scrolls">
        {kinds.map((item) => {
          const active = item.value === value;
          return (
            <button
              key={item.value}
              type="button"
              role="radio"
              aria-checked={active}
              className="ctrl-kind-choice"
              data-active={active || undefined}
              title={item.about}
              onClick={() => !active && onChoose(item.value)}
            >
              {item.name}
            </button>
          );
        })}
      </div>
    </div>
  );
}
