/**
 * The six footswitches as pads that can be hit with a foot, each with its lamp, its name and what stands there. An empty
 * place offers what it can have, and everything else about the sound is one tap away under Tone and rig.
 */
import { useState } from 'react';
import type { Patch, Track } from '../../core/model';
import { useJam, useStudio } from '../../core/react';
import { isEmptyPlace, PEDALS } from '../board/pedals';
import { Button, Icon, Lamp } from '../controls';
import { AddKind, type EmptyPlace } from './AddKind';
import { haptic, pedalSubtitle, whyStopped } from './logic';
import { useNumberKeys, usePress } from './press';
import { ToneAndRig } from './ToneAndRig';

export interface PedalsDeckProps {
  track: Track;
}

export function PedalsDeck({ track }: PedalsDeckProps) {
  const studio = useStudio();
  const isStopped = whyStopped(useJam()) !== null;
  const [open, setOpen] = useState<EmptyPlace | 'rig' | null>(null);
  // Nothing in a sheet would work now, and it would cover the words that say why.
  if (isStopped && open) setOpen(null);
  const sound = track.patch;

  const press = (index: number) => {
    const unit = PEDALS[index];
    if (!unit) return;
    if (isEmptyPlace(sound, unit.pedal)) return setOpen(unit.pedal as EmptyPlace);
    haptic(14);
    studio.dispatch({ type: 'runRemote', command: unit.command });
  };
  useNumberKeys(press);

  return (
    <div className="ctrl-pedals">
      <div className="ctrl-stomps" role="group" aria-label="Footswitches">
        {PEDALS.map((unit, index) => (
          <div key={unit.pedal} className="ctrl-place">
            <Stomp unit={unit} number={index + 1} sound={sound} onPress={() => press(index)} />
          </div>
        ))}
      </div>
      <Button icon="sliders" className="ctrl-to-rig" aria-haspopup="dialog" aria-expanded={open === 'rig'} onClick={() => setOpen('rig')}>
        Tone and rig
      </Button>
      {open === 'rig' && <ToneAndRig track={track} onClose={() => setOpen(null)} />}
      {open && open !== 'rig' && <AddKind place={open} track={track} onClose={() => setOpen(null)} />}
    </div>
  );
}

interface StompProps {
  unit: (typeof PEDALS)[number];
  number: number;
  sound: Patch;
  onPress: () => void;
}

function Stomp({ unit: { pedal, name }, number, sound, onPress }: StompProps) {
  const isEmpty = isEmptyPlace(sound, pedal);
  const isOn = !isEmpty && !sound.bypass[pedal];
  const kind = pedalSubtitle(sound, pedal);
  const pad = usePress(onPress);
  // One button for both, so that the focus is still on it once the place has something.
  const role = isEmpty
    ? {
        'aria-haspopup': 'dialog' as const,
        'aria-label': `${name} is empty. ${kind}`,
        // Not before the finger is off, or its click would hit the sheet that has come under it.
        onClick: (event: { currentTarget: HTMLButtonElement }) => {
          // Not every browser gives a button the focus with a tap, and the sheet gives it back to where it was.
          event.currentTarget.focus({ preventScroll: true });
          onPress();
        },
      }
    : { role: 'switch', 'aria-checked': isOn, 'aria-label': `${name}: ${kind}`, ...pad };
  return (
    <button
      type="button"
      className="ctrl-stomp"
      data-on={isOn || undefined}
      data-empty={isEmpty || undefined}
      aria-keyshortcuts={String(number)}
      {...role}
    >
      <span className="ctrl-stomp-num" aria-hidden="true">
        {number}
      </span>
      <span className="ctrl-stomp-state">{isEmpty ? 'Empty' : isOn ? 'On' : 'Off'}</span>
      <span className="ctrl-stomp-ring" aria-hidden="true">
        {isEmpty ? <Icon name="plus" /> : <Lamp on={isOn} />}
      </span>
      <span className="ctrl-stomp-name">{name}</span>
      <span className="ctrl-stomp-kind">{kind}</span>
    </button>
  );
}
