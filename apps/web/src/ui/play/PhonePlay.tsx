import { useEffect } from 'react';
import { useJam, useStudio } from '../../core/react';
import type { Track } from '../../core/model';
import { Pedalboard } from '../board/Pedalboard';
import { playShows } from '../board/pedals';
import { RoadiePick } from '../ai/Pick';
import { BackCloses, Button } from '../controls';
import { goAsk, surface } from '../frame/state';
import { phonePart } from '../mobile/state';
import { Learn } from './Learn';
import { Macros } from './Macros';
import { PinnedSong } from './PinnedSong';
import { isSearching, pinnedSong, stopPreview } from './songs';
import { SongSearch } from './SongSearch';
import { SoundPicker } from './SoundPicker';
import { SoundTitle } from './SoundTitle';
import { Surface } from './Surface';

/** The four pedals of a sound. Its name stands in the same place on each, so a swipe changes only what is below it. */
export function PhonePlay({ track }: { track: Track }) {
  const studio = useStudio();
  const part = phonePart.use();
  const pane = playShows.use() === 'board' ? 'board' : part;
  const pinned = pinnedSong.use();
  const searching = isSearching.use();
  const shown = surface.use();
  const isLearning = pane === 'play' && shown === 'learn';
  useEffect(() => () => {
    if (pinnedSong.get()) stopPreview(studio);
  }, [studio, isLearning]);
  if (pane === 'sounds' && searching) {
    return (
      <>
        <BackCloses onClose={() => isSearching.set(false)} />
        <SongSearch />
      </>
    );
  }
  if (isLearning) return <Learn />;
  const hasSong = pinned && (pane === 'sounds' || pane === 'play');
  return (
    <div className="play" data-pane={pane}>
      <div className="sound" data-shows={pane === 'board' ? 'board' : 'sounds'} data-pinned={hasSong ? '' : undefined}>
        {hasSong && <PinnedSong pinned={pinned} sound={track.patch} />}
        <SoundTitle track={track} />
        {pane === 'sounds' && (
          <>
            <Ways />
            <SoundPicker track={track} />
          </>
        )}
        {pane === 'sliders' && <Macros track={track} />}
        {pane === 'board' && <Pedalboard track={track} />}
      </div>
      {pane === 'play' && <Surface />}
    </div>
  );
}

/** Two ways to a sound without knowing its name. */
function Ways() {
  const studio = useStudio();
  const jam = useJam();
  return (
    <div className="sound-ways">
      {studio.catalog.songs.length > 0 && (
        <Button icon="search" edge="start" onClick={() => isSearching.set(true)}>
          Which song?
        </Button>
      )}
      {!jam && (
        <Button picture={<RoadiePick size={34} />} onClick={() => goAsk(studio)}>
          Roadie
        </Button>
      )}
    </div>
  );
}
