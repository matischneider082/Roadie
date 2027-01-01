import { useEffect, useLayoutEffect, useRef } from 'react';
import { useJam, useStudio } from '../../core/react';
import type { Track } from '../../core/model';
import { Pedalboard } from '../board/Pedalboard';
import { playShows } from '../board/pedals';
import { RoadiePick } from '../ai/Pick';
import { BackCloses, Button } from '../controls';
import { goAsk, surface } from '../frame/state';
import { phonePart } from '../mobile/state';
import { Lesson, useLesson } from './Learn';
import { Macros } from './Macros';
import { PinnedSong } from './PinnedSong';
import { Practice } from './Practice';
import { isSearching, pinnedSong, stopPreview } from './songs';
import { SongSearch, WhichSong } from './SongSearch';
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
  const learning = useLesson(surface.use() === 'learn' && pane === 'play');
  const isLearning = !!learning;
  useEffect(() => () => {
    if (pinnedSong.get()) stopPreview(studio);
  }, [studio, isLearning]);
  const play = useRef<HTMLDivElement>(null);
  // In a very low window the pedal scrolls, and the next one begins at its top.
  useLayoutEffect(() => {
    play.current?.scrollTo(0, 0);
  }, [pane]);
  // Whoever leaves the pedal has left the search. It would wait there with the old words in it, instead of the sounds.
  useLayoutEffect(() => () => isSearching.set(false), [pane]);
  if (searching && (pane === 'sounds' || pane === 'play')) {
    return (
      <>
        <BackCloses onClose={() => isSearching.set(false)} />
        <SongSearch />
      </>
    );
  }
  const hasSong = pinned && !isLearning && (pane === 'sounds' || pane === 'play');
  return (
    <div ref={play} className={isLearning ? 'play learning' : 'play'} data-pane={pane}>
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
      {pane === 'play' && (
        <Surface>
          {learning && (
            <div className="lesson-and-chart">
              <Lesson learning={learning} />
              <Practice learning={learning} />
            </div>
          )}
        </Surface>
      )}
    </div>
  );
}

/** Two ways to a sound without knowing its name. */
function Ways() {
  const studio = useStudio();
  const jam = useJam();
  return (
    <div className="sound-ways">
      <WhichSong edge="start" />
      {!jam && (
        <Button picture={<RoadiePick size={34} />} onClick={() => goAsk(studio)}>
          Roadie
        </Button>
      )}
    </div>
  );
}
