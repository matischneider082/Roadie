import { useEffect } from 'react';
import { useJam, useStudio, useView } from '../../core/react';
import type { Track } from '../../core/model';
import { Pedalboard } from '../board/Pedalboard';
import { playShows } from '../board/pedals';
import { RoadiePick } from '../ai/Pick';
import { Button, Chooser } from '../controls';
import { folded, goAsk, surface } from '../frame/state';
import { mobilePlayTab, surfaceExpanded, type MobilePlayTab } from '../mobile/state';
import { useIsPhone } from '../mobile/viewport';
import { askPanel } from '../store';
import { Learn } from './Learn';
import { Macros } from './Macros';
import { PinnedSong } from './PinnedSong';
import './play.css';
import { isSearching, pinnedSong, stopPreview } from './songs';
import { SongSearch } from './SongSearch';
import { SoundPicker } from './SoundPicker';
import { SoundTitle } from './SoundTitle';
import { Surface } from './Surface';
import { useSongNames } from './useSongNames';

/** Segmented phone switcher between browsing sounds and shaping the six macro sliders. */
const MOBILE_PLAY_TABS: readonly { value: MobilePlayTab; label: string }[] = [
  { value: 'sounds', label: 'Sounds' },
  { value: 'sliders', label: 'Sliders' },
];

/** For playing: the sound, its six sliders or its pedalboard, and an instrument to touch. */
export function PlayView() {
  const track = useView((view) => view.project.tracks.find((t) => t.id === view.armed));
  const shown = surface.use();
  const isPhone = useIsPhone();
  const expanded = surfaceExpanded.use() && isPhone;
  useSongNames();
  if (track && shown === 'learn') return <Learn />;
  return (
    <div className="play" data-expanded={expanded || undefined}>
      {track ? <Sound track={track} expanded={expanded} /> : <NoTrack />}
      <Surface />
    </div>
  );
}

/** Upper Play workspace: pinned song, sound title, and either Pedalboard, desktop split, or mobile segmented switcher. */
function Sound({ track, expanded }: { track: Track; expanded: boolean }) {
  const studio = useStudio();
  const jam = useJam();
  const isPhone = useIsPhone();
  useEffect(() => () => {
    if (pinnedSong.get()) stopPreview(studio);
  }, [studio]);
  const shows = playShows.use();
  const pinned = pinnedSong.use();
  const searching = isSearching.use();
  const tab = mobilePlayTab.use();
  const asking = askPanel.use();
  const closed = folded.use() === 'sounds';
  if (searching) return <SongSearch />;
  return (
    <div className="sound" data-folded={closed || undefined} data-shows={shows} data-pinned={pinned ? '' : undefined} data-expanded={expanded || undefined}>
      {pinned && !expanded && <PinnedSong pinned={pinned} sound={track.patch} />}
      <SoundTitle track={track} />
      {!expanded && !closed &&
        (shows === 'board' ? (
          <Pedalboard track={track} />
        ) : isPhone ? (
          <>
            <div className="mobile-play-switch">
              <Chooser label="Play controls" size="dense" options={MOBILE_PLAY_TABS} value={tab} onChange={mobilePlayTab.set} />
              <div className="mobile-play-actions">
                {studio.catalog.songs.length > 0 && (
                  <Button icon="search" className="mobile-which-song" onClick={() => isSearching.set(true)}>
                    Which song?
                  </Button>
                )}
                {!jam && (
                  <Button
                    className="icon-button"
                    picture={<RoadiePick size={34} />}
                    aria-label="Roadie"
                    aria-pressed={asking}
                    onClick={() => asking ? askPanel.set(false) : goAsk(studio)}
                  />
                )}
              </div>
            </div>
            <div className="sound-body mobile-sound-body" data-tab={tab}>
              {tab === 'sounds' ? <SoundPicker track={track} /> : <Macros track={track} />}
            </div>
          </>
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
