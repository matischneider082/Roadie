import { useStudio } from '../../core/react';
import type { Patch } from '../../core/model';
import { Icon, IconButton } from '../controls';
import { DrummerButton } from './DrummerButton';
import { currentPart, isDrummer, isSearching, letGo, playPart, type Pinned } from './songs';

/** The song being played along with: its parts, what to do with the current one, and a drummer. */
export function PinnedSong({ pinned, sound }: { pinned: Pinned; sound: Patch }) {
  const studio = useStudio();
  const { song } = pinned;
  const part = currentPart(pinned, sound);
  const drums = isDrummer(sound);
  return (
    <section className="pinned" aria-label="Song you are playing along with">
      <button type="button" className="pinned-song" title="Choose another song" onClick={() => isSearching.set(true)}>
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
      <IconButton icon="close" edge="end" label="Let go of this song" onClick={() => letGo(studio)} />
    </section>
  );
}
