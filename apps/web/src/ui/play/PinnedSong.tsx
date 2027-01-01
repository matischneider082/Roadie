import { useEffect, useRef, useSyncExternalStore } from 'react';
import { useStudio } from '../../core/react';
import type { Patch } from '../../core/model';
import { download, fileName } from '../../core/download';
import { presetJson } from '../../core/presetShare';
import { Button, Icon, IconButton, MenuButton, type MenuItem } from '../controls';
import { useStatus } from '../frame/useStatus';
import { DrummerButton, useDrummer } from './DrummerButton';
import { reveal } from './reveal';
import { focusSong } from './SongSearch';
import { currentPart, isDrummer, letGo, openSearch, pinnedSong, playPart, previewSong, stopPreview, type Pinned } from './songs';

/** A small phone held sideways has a single line for all of it, and the title needs the room of a button. */
const tight = globalThis.matchMedia?.('(max-height: 559px) and (min-width: 584px) and (max-width: 743px)');
const watchTight = (onChange: () => void) => {
  tight?.addEventListener('change', onChange);
  return () => tight?.removeEventListener('change', onChange);
};

/** The song being played along with: its parts, what to do with the current one, and a drummer. */
export function PinnedSong({ pinned, sound }: { pinned: Pinned; sound: Patch }) {
  const studio = useStudio();
  const { song } = pinned;
  const part = currentPart(pinned, sound);
  const drums = isDrummer(sound);
  const parts = useRef<HTMLDivElement>(null);
  useEffect(() => {
    // The arrows beside the name may have brought it from beyond the edge.
    reveal(parts.current!, parts.current!.querySelector('[aria-pressed="true"]'));
  }, [song, part]);
  const playing = useStatus((status) => status.previewingGroove || studio.demoIsPlaying);
  const stopped = useStatus((status) => status.state === 'stopped');
  const preview = playing ? 'Stop preview' : song.groove ? 'Preview tone and groove' : 'Preview tone';
  const drummer = useDrummer(song.groove);
  const isTight = useSyncExternalStore(watchTight, () => tight?.matches ?? false);
  useEffect(() => () => {
    if (!pinnedSong.get()) focusSong();
  }, []);
  const findOriginal = () => {
    stopPreview(studio);
    window.open(`https://music.youtube.com/search?q=${encodeURIComponent(`${song.artist} ${song.title}`)}`, '_blank', 'noopener,noreferrer');
  };
  const more: MenuItem[] = [{ label: 'YouTube Music', icon: 'play', detail: 'Look for the original, on another site', onSelect: findOriginal }];
  if (isTight && drummer) more.unshift({ ...drummer, onSelect: drummer.add });
  if (!studio.jam && part !== null && !drums) {
    more.push({
      label: 'Share this tone',
      icon: 'share',
      detail: 'Its settings as a file',
      onSelect: () => download(fileName(sound.name, 'rhsound.json'), presetJson(sound), 'application/json'),
    });
  }
  return (
    <section className="pinned" aria-label="Song you are playing along with">
      <button type="button" className="pinned-song" title="Choose another song" onClick={() => openSearch('songs')}>
        <b>{song.title}</b>
        <small>
          <span>{song.artist}</span> <i>Unofficial tone</i>
        </small>
        <Icon name="search" size={18} />
      </button>
      <div ref={parts} className="pinned-parts chooser normal" role="group" aria-label="Parts">
        {song.parts.map(({ name }, i) => (
          <button key={name} type="button" aria-pressed={i === part} disabled={drums} onClick={() => playPart(studio, song, i)}>
            <span>{name}</span>
          </button>
        ))}
      </div>
      <p>
        {drums
          ? 'This is the drummer. Choose another track to play a part.'
          : part === null
            ? 'Another sound is on. Tap a part to go back.'
            : song.parts[part]!.hint}
      </p>
      {!isTight && song.groove && <DrummerButton groove={song.groove} />}
      {!studio.jam && (
        <Button
          className="radio-preview"
          icon={playing ? 'stop' : 'play'}
          title={preview}
          aria-label={preview}
          data-playing={playing || undefined}
          disabled={!playing && (drums || !stopped)}
          onClick={() => playing ? stopPreview(studio) : void previewSong(studio, song)}
        >
          {playing ? 'Stop preview' : 'Preview'}
        </Button>
      )}
      <MenuButton className="more-for-song" icon="more" label="More for this song" items={more} />
      <IconButton icon="close" edge="end" label="Let go of this song" onClick={() => {
        stopPreview(studio);
        letGo(studio);
      }} />
    </section>
  );
}
