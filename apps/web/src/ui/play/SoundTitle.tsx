import { useSyncExternalStore, type CSSProperties, type ReactNode } from 'react';
import { useJam, useStudio, useView } from '../../core/react';
import type { Action, Patch, Track } from '../../core/model';
import { playShows } from '../board/pedals';
import { Button, Chooser, LargeGlyph } from '../controls';
import { Fold } from './Fold';
import { folded } from '../frame/state';
import { TrackMenu } from '../frame/TrackMenu';
import { ViewLine } from '../frame/ViewLine';
import { recordingsIn } from './shelves';
import { useStationPart } from './SoundPicker';
import { currentPart, hasSteps, isDrummer, partAfter, pinnedSong, playPart } from './songs';
import { useFitting } from './useFitting';
import { useLoading } from './useLoading';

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
  const step = (offset: 1 | -1) => {
    if (hasSteps(pinned, track.patch)) playPart(studio, pinned.song, partAfter(pinned, track.patch, offset));
    else studio.dispatch({ type: 'stepPreset', track: track.id, offset });
  };
  const thing = hasSteps(pinned, track.patch) ? 'part' : 'sound';
  const part = currentPart(pinned, track.patch);
  const hint = pinned && isDrummer(track.patch) ? THE_DRUMMER : part === null ? null : pinned!.song.parts[part]!.hint;
  const stationPart = useStationPart(track.patch);
  return (
    <div className="sound-title">
      <div className="patch-display">
        <h1 ref={heading} title={name}>{name}</h1>
        <Fold panel="sounds" />
      </div>
      <div className="sound-steps">
        <button type="button" aria-label={`Previous ${thing}`} title={`Previous ${thing}`} onClick={() => step(-1)}>
          <LargeGlyph name="previous" />
        </button>
        <button type="button" aria-label={`Next ${thing}`} title={`Next ${thing}`} onClick={() => step(1)}>
          <LargeGlyph name="next" />
        </button>
      </div>
      <Below track={track}>
        <Blurb sound={track.patch} text={(pinned ? null : stationPart) ?? track.patch.blurb} hint={hint} />
      </Below>
      <TrackMenu edge="end" />
      <Ways />
    </div>
  );
}

/** What to show below the name: in the second line of the frame. */
function Ways() {
  const shows = playShows.use();
  return (
    <ViewLine>
      <Chooser label="What to show" options={SHOWS} value={shows} onChange={(next) => {
        if (folded.get() === 'sounds') folded.set('none');
        playShows.set(next);
      }} />
    </ViewLine>
  );
}

/** Why nothing is heard of this track whatever one plays, and the way out. */
export function unheard(tracks: readonly Track[], track: Track): { why: string; way: string; deeds: Action[] } | null {
  const changed = ({ id, mix }: Track, change: Partial<Track['mix']>): Action => ({ type: 'setMix', track: id, mix: { ...mix, ...change } });
  if (track.mix.mute) return { why: 'This track is muted.', way: 'Unmute', deeds: [changed(track, { mute: false })] };
  const alone = tracks.filter(({ mix }) => mix.solo);
  if (!alone.length || track.mix.solo) return null;
  return {
    why: `${alone[0]!.name} is on solo, so this track is silent.`,
    way: 'End solo',
    deeds: alone.map((one) => changed(one, { solo: false })),
  };
}

/** Under the name: usually about the sound, but first of all why it cannot be heard. */
function Below({ track, children }: { track: Track; children: ReactNode }) {
  const studio = useStudio();
  const jam = useJam();
  const silent = unheard(useView((view) => view.project.tracks), track);
  if (!silent) return children;
  // Whose track is on solo is for the host to say.
  const mine = !jam || track.mix.mute;
  const act = () => [...silent.deeds, { type: 'endGesture' } as const].forEach((deed) => studio.dispatch(deed));
  return (
    <p className="sound-unheard" role="status">
      <span>{silent.why}</span>
      {mine && <Button onClick={act}>{silent.way}</Button>}
    </p>
  );
}

/**
 * What the sound is for, or what to play with it. While its recordings are on their way it says that instead, in the same place.
 * `hint` is what to do with it in the pinned song, for when there is no room for that further up.
 */
function Blurb({ sound, text, hint }: { sound: Patch; text: string; hint: string | null }) {
  // A missing or completed layer can hand off to another without changing the percentage.
  const studio = useStudio();
  const share = useLoading(sound, true);
  const loading = useSyncExternalStore(studio.subscribe, () =>
    recordingsIn(sound).find((id) => studio.instruments.get(id)?.state === 'loading'));
  if (share === null) {
    return (
      <p>
        <span className="sound-blurb">{text}</span>
        {hint && <span className="sound-hint">{hint}</span>}
      </p>
    );
  }
  // Keep the full instrument name available even when a narrow screen shows only progress.
  const name = studio.catalog.instruments.find((one) => one.id === loading)?.name;
  const detail = `Loading ${name ?? 'the recordings'}. You can play a stand-in now.`;
  const percent = Math.round(share * 100);
  return (
    <p className="sound-loading" role="progressbar" aria-valuenow={percent} aria-label={detail} title={detail}>
      <span className="loading-detail">{detail}</span>
      <span className="loading-progress">Loading {percent}%</span>
      <i style={{ '--share': share } as CSSProperties} />
    </p>
  );
}
