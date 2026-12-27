import { useEffect } from 'react';
import { useStudio, useView } from '../../core/react';
import type { Track } from '../../core/model';
import { Pedalboard } from '../board/Pedalboard';
import { playShows } from '../board/pedals';
import { Button } from '../controls';
import { folded, surface } from '../frame/state';
import { useIsPhone } from '../mobile/viewport';
import { Learn } from './Learn';
import { Macros } from './Macros';
import { PhonePlay } from './PhonePlay';
import { PinnedSong } from './PinnedSong';
import './play.css';
import { isSearching, pinnedSong, stopPreview } from './songs';
import { SongSearch } from './SongSearch';
import { SoundPicker } from './SoundPicker';
import { SoundTitle } from './SoundTitle';
import { Surface } from './Surface';
import { useSongNames } from './useSongNames';

/** For playing: the sound, its six sliders or its pedalboard, and an instrument to touch. On a phone each is a pedal of its own. */
export function PlayView() {
  const track = useView((view) => view.project.tracks.find((t) => t.id === view.armed));
  const shown = surface.use();
  const isPhone = useIsPhone();
  useSongNames();
  if (track && isPhone) return <PhonePlay track={track} />;
  if (track && shown === 'learn') return <Learn />;
  return (
    <div className="play">
      {track ? <Sound track={track} /> : <NoTrack />}
      <Surface />
    </div>
  );
}

function Sound({ track }: { track: Track }) {
  const studio = useStudio();
  useEffect(() => () => {
    if (pinnedSong.get()) stopPreview(studio);
  }, [studio]);
  const shows = playShows.use();
  const pinned = pinnedSong.use();
  const searching = isSearching.use();
  const closed = folded.use() === 'sounds';
  if (searching) return <SongSearch />;
  return (
    <div className="sound" data-folded={closed || undefined} data-shows={shows} data-pinned={pinned ? '' : undefined}>
      {pinned && <PinnedSong pinned={pinned} sound={track.patch} />}
      <SoundTitle track={track} />
      {!closed && (shows === 'board' ? (
        <Pedalboard track={track} />
      ) : (
        <div className="sound-body">
          <SoundPicker track={track} />
          <Macros track={track} />
        </div>
      ))}
    </div>
  );
}

function NoTrack() {
  const studio = useStudio();
  return (
    <div className="no-track">
      <h1>Nothing to play yet</h1>
      <p>Add a track and it gets a sound.</p>
      <Button
        size="large"
        variant="answer"
        icon="plus"
        onClick={() => studio.dispatch({ type: 'addTrack', preset: studio.catalog.patches[0]!.id })}
      >
        Add a track
      </Button>
    </div>
  );
}
