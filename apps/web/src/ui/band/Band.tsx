/**
 * The band: one roadie for each track, with the instrument of its sound. You are the one at the track that you play,
 * and a tap on another one takes you there, as its name in Mix does. They move to the tempo, their hands as loud as the
 * track is, and whoever is muted sleeps.
 */
import { useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import type { Track } from '../../core/model';
import { useFrame, useStudio, useView } from '../../core/react';
import { Button } from '../controls';
import { useStatus } from '../frame/useStatus';
import { usePlayerOn } from '../jam/PlayerDot';
import { useIsPhone } from '../mobile/viewport';
import { Figure, Head } from './Figure';
import { INSTRUMENTS, instrumentFor } from './instruments';
import { castOf, myInstrument, useMyLook, type Look } from './looks';
import { Maker } from './Maker';

export function Band() {
  const tracks = useView((view) => view.project.tracks);
  const armed = useView((view) => view.armed);
  const tempo = useView((view) => view.project.tempo);
  const playing = useStatus((status) => status.state) !== 'stopped';
  const isPhone = useIsPhone();
  const [making, make] = useState(false);
  const look = useMyLook();
  const stage = useLoudness();
  const cast = useMemo(() => castOf(tracks.map(({ id }) => id), look.skin), [tracks, look.skin]);
  // Whoever you become comes into sight when there are more than fit. By hand, so that only the stage scrolls.
  useEffect(() => {
    const [box, you] = [stage.current, stage.current?.querySelector<HTMLElement>('[aria-pressed=true]')];
    if (!box || !you) return;
    const [left, right] = [you.offsetLeft - box.offsetLeft, you.offsetLeft - box.offsetLeft + you.offsetWidth];
    if (left < box.scrollLeft || right > box.scrollLeft + box.clientWidth) box.scrollLeft = (left + right - box.clientWidth) / 2;
  }, [armed, stage]);
  if (tracks.length === 0) return null;
  return (
    <section className="band" aria-label="The band" data-playing={playing || undefined} style={{ '--beat': `${60 / tempo}s` } as CSSProperties}>
      {/* Most mouse wheels have one direction, and there is only one way to go here. */}
      <div className="band-stage" ref={stage} onWheel={(event) => event.deltaX === 0 && (event.currentTarget.scrollLeft += event.deltaY)}>
        {tracks.map((track) => <Member key={track.id} track={track} look={track.id === armed ? look : cast.get(track.id)!} isYou={track.id === armed} />)}
      </div>
      <Button className="band-you" picture={<Head look={look} size={34} />} aria-label="Your roadie" title="Change how you look" onClick={() => make(true)}>
        {isPhone ? undefined : 'Your roadie'}
      </Button>
      {making && <Maker onClose={() => make(false)} />}
    </section>
  );
}

function Member({ track, look, isYou }: { track: Track; look: Look; isYou: boolean }) {
  const studio = useStudio();
  const player = usePlayerOn(track.id);
  const plays = myInstrument.use();
  const instrument = isYou && plays !== 'track' ? plays : instrumentFor(track.patch);
  const name = player && !isYou ? player.name : track.name;
  return (
    <button
      type="button"
      className="band-member"
      data-track={track.id}
      aria-pressed={isYou}
      aria-label={`${name}, ${INSTRUMENTS[instrument].label.toLowerCase()}${track.mix.mute ? ', muted' : ''}`}
      title={isYou ? 'You play this track' : 'Play this track'}
      onClick={() => studio.dispatch({ type: 'armTrack', track: track.id })}
    >
      <Figure look={look} instrument={instrument} asleep={track.mix.mute} />
      <span>{name}</span>
    </button>
  );
}

/** Tells every member how loud its track is, as `--loud` from 0 to 1. In tenths, so that little has to be drawn anew. */
function useLoudness() {
  const stage = useRef<HTMLDivElement>(null);
  const told = useRef(new Map<Element, number>());
  useFrame((status) => {
    for (const member of stage.current?.children ?? []) {
      const id = Number((member as HTMLElement).dataset.track);
      const peak = status.tracks.find((meter) => meter.id === id)?.peak ?? 0;
      // The root, because a peak half as high still sounds nearly as loud.
      const loud = Math.round(Math.min(1, Math.sqrt(peak) * 1.2) * 10) / 10;
      if (told.current.get(member) === loud) continue;
      told.current.set(member, loud);
      (member as HTMLElement).style.setProperty('--loud', String(loud));
    }
  });
  return stage;
}
