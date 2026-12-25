import { useEffect, useState } from 'react';
import type { Patch } from '../../core/model';
import { useStudio } from '../../core/react';
import { Button, IconButton, Lamp } from '../controls';

/** As long as `studio.playDemo` takes, with the last note dying away. */
const PHRASE_MS = 3000;

/** One sound of an answer. A tap puts it on the track; the one that is there has a lamp. */
export function Idea({ sound, turn, idea, current }: { sound: Patch; turn: number; idea: number; current: boolean }) {
  const studio = useStudio();
  const [playing, setPlaying] = useState(false);
  const kept = studio.ai.isKept(turn, idea);
  const isPlaying = playing && current;
  useEffect(() => {
    if (!isPlaying) return;
    const timer = setTimeout(() => setPlaying(false), PHRASE_MS);
    return () => {
      clearTimeout(timer);
      studio.stopDemo();
    };
  }, [isPlaying, studio]);

  const choose = () => {
    if (!current) studio.ai.preview(turn, idea);
  };
  const play = () => {
    if (isPlaying) return setPlaying(false);
    choose();
    studio.playDemo();
    setPlaying(true);
  };
  return (
    <div className="idea" data-current={current || undefined}>
      <button type="button" className="idea-name" aria-pressed={current} onClick={choose}>
        {current && <Lamp on />}
        <b>{sound.name}</b>
        <span>{sound.blurb}</span>
      </button>
      <IconButton
        icon={isPlaying ? 'stop' : 'play'}
        label={isPlaying ? 'Stop' : `Play a phrase with ${sound.name}`}
        onClick={play}
      />
      <Button
        icon={kept ? 'check' : undefined}
        disabled={kept}
        aria-label={kept ? `${sound.name} is in My sounds` : `Keep ${sound.name} in My sounds`}
        onClick={() => studio.ai.keep(turn, idea)}
      >
        {kept ? 'Kept' : 'Keep'}
      </Button>
    </div>
  );
}
