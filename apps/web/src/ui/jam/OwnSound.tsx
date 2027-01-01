import { useEffect, useState, type CSSProperties } from 'react';
import type { Track } from '../../core/model';
import { useStudio } from '../../core/react';
import { Button, IconButton, Sheet } from '../controls';
import { SoundPicker } from '../play/SoundPicker';
import '../play/play.css';
import './jam.css';
import { withSound, type Sounds } from './soundsBefore';

/**
 * The sound of a guest on a phone: its name, which opens all of them, the previous and the next one, and the way back to
 * the one they had, because each step replaces a sound together with what was done to it.
 */
export function OwnSound({ track }: { track: Track }) {
  const studio = useStudio();
  const [isChoosing, setChoosing] = useState(false);
  const { patch } = track;
  const before = useSoundsBefore(patch).at(-1);
  const step = (offset: number) => studio.dispatch({ type: 'stepPreset', track: track.id, offset });
  return (
    <>
      {before && (
        <Button
          icon="undo"
          className="pocket-back"
          aria-label={`Back to ${before.name}${before.name === patch.name ? ' as it was' : ''}`}
          title={`Back to ${before.name}`}
          onClick={() => studio.dispatch({ type: 'setSound', track: track.id, patch: before })}
        >
          <small>Back to</small>
          <b>{before.name}</b>
        </Button>
      )}
      <div className="pocket-sound">
        <IconButton icon="left" label="Previous sound" onClick={() => step(-1)} />
        <h1 style={{ '--letters': patch.name.length } as CSSProperties}>
          <Button opens aria-haspopup="dialog" aria-expanded={isChoosing} title="All sounds" onClick={() => setChoosing(true)}>
            {patch.name}
          </Button>
        </h1>
        <IconButton icon="right" label="Next sound" onClick={() => step(1)} />
      </div>
      {isChoosing && (
        <Sheet title="Sounds" onClose={() => setChoosing(false)}>
          <SoundPicker track={track} />
        </Sheet>
      )}
    </>
  );
}

function useSoundsBefore(patch: Track['patch']): Sounds['before'] {
  const [sounds, setSounds] = useState<Sounds>(() => ({ now: patch, since: performance.now(), before: [] }));
  useEffect(() => setSounds((had) => withSound(had, patch, performance.now())), [patch]);
  return sounds.before;
}
