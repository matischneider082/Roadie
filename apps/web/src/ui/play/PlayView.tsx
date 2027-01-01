import { useEffect, type ReactNode } from 'react';
import { useJam, useStudio, useView } from '../../core/react';
import type { Track } from '../../core/model';
import { Pedalboard } from '../board/Pedalboard';
import { playShows } from '../board/pedals';
import { Button } from '../controls';
import { folded, surface } from '../frame/state';
import { useIsPhone } from '../mobile/viewport';
import { Lesson, useLesson } from './Learn';
import { usePlayedLately } from './lately';
import { Macros } from './Macros';
import { NoTrack } from './NoTrack';
import { PhonePlay } from './PhonePlay';
import { PinnedSong } from './PinnedSong';
import { Practice } from './Practice';
import './play.css';
import { isSearching, openSearch, pinnedSong, stopPreview } from './songs';
import { SongSearch, WhichSong } from './SongSearch';
import { SoundPicker } from './SoundPicker';
import { SoundTitle } from './SoundTitle';
import { Surface } from './Surface';
import { useIsFixed } from './useIsFixed';
import { useSongNames } from './useSongNames';

/** For playing: the sound, its six sliders or its pedalboard, and an instrument to touch. On a phone each is a pedal of its own. */
export function PlayView() {
  const track = useView((view) => view.project.tracks.find((t) => t.id === view.armed));
  const isPhone = useIsPhone();
  const jam = useJam();
  useSongNames();
  usePlayedLately(jam ? undefined : track?.patch.id);
  return track && isPhone ? <PhonePlay track={track} /> : <WidePlay track={track} />;
}

function WidePlay({ track }: { track: Track | undefined }) {
  const learning = useLesson(surface.use() === 'learn');
  const lesson = learning && <Lesson learning={learning} />;
  return (
    <div className={learning ? 'play learning' : 'play'}>
      {track ? <Sound track={track} lesson={lesson} /> : lesson ? (
        <div className="sound">
          <NoTrack isLine />
          {lesson}
        </div>
      ) : <NoTrack />}
      <Surface>{learning && <Practice learning={learning} />}</Surface>
    </div>
  );
}

/** The pedalboard goes sideways with the wheel. Where it can also move up or down, that comes first, and not both at once. */
function goUpOrDownFirst(area: HTMLElement | null) {
  if (!area) return;
  const wheel = (event: WheelEvent) => {
    const { scrollTop, scrollHeight, clientHeight } = area;
    const rest = event.deltaY < 0 ? scrollTop : scrollHeight - clientHeight - scrollTop;
    if (event.deltaY && !event.ctrlKey && rest > 1) event.stopPropagation();
  };
  // Were it passive, as those of React are, the browser could move the area before this hears of it, and nothing would be left.
  const options = { capture: true, passive: false };
  area.addEventListener('wheel', wheel, options);
  return () => area.removeEventListener('wheel', wheel, options);
}

/** `lesson` stands in the place of the sounds and the pedalboard while there is one. */
function Sound({ track, lesson }: { track: Track; lesson: ReactNode }) {
  const studio = useStudio();
  const isLesson = !!lesson;
  useEffect(() => () => {
    if (pinnedSong.get()) stopPreview(studio);
  }, [studio, isLesson]);
  const shows = playShows.use();
  const song = pinnedSong.use();
  // Its parts are for a guest's own track.
  const isFixed = useIsFixed(track.id);
  const pinned = isLesson || isFixed ? null : song;
  const searching = isSearching.use();
  const closed = folded.use() === 'sounds';
  if (searching) return <SongSearch />;
  return (
    <div
      className="sound"
      data-folded={closed || undefined}
      data-shows={isLesson ? 'sounds' : shows}
      data-pinned={pinned ? '' : undefined}
      ref={goUpOrDownFirst}
    >
      {pinned && <PinnedSong pinned={pinned} sound={track.patch} />}
      <SoundTitle track={track} />
      {!closed && (lesson ?? (shows === 'board' ? (
        <Pedalboard track={track} />
      ) : (
        <div className="sound-body">
          {!pinned && <Ways />}
          <SoundPicker track={track} />
          <Macros track={track} />
        </div>
      )))}
    </div>
  );
}

/** Where a panel beside the view leaves no room for the sounds, or for the way to them beside the name. */
function Ways() {
  return (
    <div className="sound-ways narrow">
      <WhichSong edge="start" />
      <Button icon="note" onClick={() => openSearch('sounds')}>
        All sounds
      </Button>
    </div>
  );
}
