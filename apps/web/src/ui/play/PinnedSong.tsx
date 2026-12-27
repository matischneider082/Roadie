import { useStudio } from '../../core/react';
import type { Patch } from '../../core/model';
import { download, fileName } from '../../core/download';
import { presetJson } from '../../core/presetShare';
import { Button, Icon, IconButton } from '../controls';
import { useStatus } from '../frame/useStatus';
import { DrummerButton } from './DrummerButton';
import { currentPart, isDrummer, isSearching, letGo, playPart, previewSong, stopPreview, type Pinned } from './songs';

/** The song being played along with: its parts, what to do with the current one, and a drummer. */
export function PinnedSong({ pinned, sound }: { pinned: Pinned; sound: Patch }) {
  const studio = useStudio();
  const { song } = pinned;
  const part = currentPart(pinned, sound);
  const drums = isDrummer(sound);
  const playing = useStatus((status) => status.previewingGroove || studio.demoIsPlaying);
  const stopped = useStatus((status) => status.state === 'stopped');
  const preview = playing ? 'Stop preview' : song.groove ? 'Preview tone and groove' : 'Preview tone';
  const original = 'https://music.youtube.com/search?q=' + encodeURIComponent(song.artist + ' ' + song.title);
  const label = 'Find the original on YouTube Music';
  // Keep unofficial-tone disclosure in accessible metadata so the artist line stays untruncated.
  const songLabel = 'Song you are playing along with (unofficial tone)';
  const songTitle = 'Choose another song · Unofficial tone';
  return (
    <section className="pinned" aria-label={songLabel}>
      <button type="button" className="pinned-song" title={songTitle} onClick={() => isSearching.set(true)}>
        <b>{song.title}</b>
        <span>{song.artist}</span>
        <Icon name="search" size={18} />
      </button>
      <div className="pinned-parts chooser normal" role="group" aria-label="Parts">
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
      {song.groove && <DrummerButton groove={song.groove} />}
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
      <a
        className="button radio-original"
        href={original}
        target="_blank"
        rel="noopener noreferrer"
        title={label}
        aria-label={label}
        onClick={() => stopPreview(studio)}
      >
        <Icon name="share" />
        <span>YouTube Music</span>
      </a>
      {!studio.jam && part !== null && !drums && (
        <IconButton
          className="pinned-share"
          icon="share"
          label="Share tone settings only"
          onClick={() => download(fileName(sound.name, 'rhsound.json'), presetJson(sound), 'application/json')}
        />
      )}
      <IconButton icon="close" edge="end" label="Let go of this song" onClick={() => {
        stopPreview(studio);
        letGo(studio);
      }} />
    </section>
  );
}
