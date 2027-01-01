import { useEffect } from 'react';
import { useStudio, useView } from '../../core/react';
import type { Track } from '../../core/model';
import { playShows } from '../board/pedals';
import { Chooser, LargeGlyph } from '../controls';
import { Fold } from './Fold';
import { folded, surface } from '../frame/state';
import { TrackMenu } from '../frame/TrackMenu';
import { ViewLine } from '../frame/ViewLine';
import { useIsPhone } from '../mobile/viewport';
import { chooseSound } from './chooseSound';
import { lessonOn } from './Learn';
import { aboutSound, roundOf, shownSounds, soundAfter, type Stock } from './shelves';
import { SoundLine } from './SoundLine';
import { useStationPart } from './SoundPicker';
import { currentPart, hasSteps, isDrummer, partAfter, pinnedSong, playPart } from './songs';
import { WhichSong } from './SongSearch';
import { useFitting } from './useFitting';
import { useIsFixed } from './useIsFixed';

const SHOWS = [
  { value: 'sounds', label: 'Sounds' },
  { value: 'board', label: 'Pedalboard' },
] as const;

const THE_DRUMMER = 'The drummer. Choose another track to play a part.';

/** The patch display. It stays where it is, whatever is shown below it. */
export function SoundTitle({ track }: { track: Track }) {
  const studio = useStudio();
  const pinned = pinnedSong.use();
  const { name } = track.patch;
  const heading = useFitting(name);
  const stock: Stock = { catalog: studio.catalog, mySounds: useView((view) => view.mySounds) };
  const open = shownSounds.use();
  useEffect(() => {
    studio.goRound(roundOf(open));
  }, [studio, open]);
  const step = (offset: 1 | -1) => {
    if (hasSteps(pinned, track.patch)) playPart(studio, pinned.song, partAfter(pinned, track.patch, offset));
    else chooseSound(studio, track, soundAfter(track.patch, offset, open, stock));
  };
  const thing = hasSteps(pinned, track.patch) ? 'part' : 'sound';
  const part = currentPart(pinned, track.patch);
  const hint = pinned && isDrummer(track.patch) ? THE_DRUMMER : part === null ? null : pinned!.song.parts[part]!.hint;
  const stationPart = useStationPart(track.patch);
  const about = (pinned ? null : stationPart) ?? aboutSound(track.patch, stock);
  const isFixed = useIsFixed(track.id);
  const isPhone = useIsPhone();
  return (
    <div className="sound-title">
      <div className="patch-display">
        <h1 ref={heading} title={name}>{name}</h1>
        {!isPhone && !pinned && <WhichSong disabled={isFixed} />}
        {!isPhone && <Fold panel="sounds" />}
      </div>
      <div className="sound-steps">
        <button type="button" aria-label={`Previous ${thing}`} title={`Previous ${thing}`} disabled={isFixed} onClick={() => step(-1)}>
          <LargeGlyph name="previous" />
        </button>
        <button type="button" aria-label={`Next ${thing}`} title={`Next ${thing}`} disabled={isFixed} onClick={() => step(1)}>
          <LargeGlyph name="next" />
        </button>
      </div>
      <SoundLine track={track} text={about} hint={hint} />
      <TrackMenu edge="end" />
      <Ways />
    </div>
  );
}

/** What to show below the name: in the second line of the frame. */
function Ways() {
  const shows = playShows.use();
  // Then neither can be seen, and each of them is a way back.
  const isLesson = surface.use() === 'learn';
  return (
    <ViewLine>
      <Chooser<(typeof SHOWS)[number]['value'] | 'lesson'> label="What to show" options={SHOWS} value={isLesson ? 'lesson' : shows} onChange={(next) => {
        if (next === 'lesson') return;
        if (folded.get() === 'sounds') folded.set('none');
        if (isLesson) surface.set(lessonOn.get());
        playShows.set(next);
      }} />
    </ViewLine>
  );
}
