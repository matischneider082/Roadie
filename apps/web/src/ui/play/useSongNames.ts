import { useEffect } from 'react';
import { useStudio } from '../../core/react';
import { askedSongs, asName, freeName, songOf } from './songs';

/**
 * A sound that was asked for as a song and is kept takes the song's name, so that the player's own list of
 * songs grows under My sounds.
 */
export function useSongNames(): void {
  const studio = useStudio();
  useEffect(() => {
    const { ai } = studio;
    const named = new Set<string>();
    return ai.subscribe(() => {
      const turns = ai.state.designer?.turns ?? [];
      if (turns.length === 0) named.clear();
      turns.forEach(({ reply }, turn) =>
        reply.sounds.forEach((_, idea) => {
          const place = `${turn}/${idea}`;
          if (named.has(place) || !ai.isKept(turn, idea)) return;
          named.add(place);
          const song = songOf(turns.slice(0, turn + 1).map(({ wish }) => wish), askedSongs.get());
          // Whatever was kept last is at the end of the list.
          const kept = studio.view.mySounds.at(-1);
          if (!song || !kept) return;
          const others = [...studio.catalog.patches, ...studio.view.mySounds].filter(({ id }) => id !== kept.id);
          const name = freeName(asName(song).slice(0, 36), others.map((sound) => sound.name));
          studio.dispatch({ type: 'renameSound', id: kept.id, name });
        }),
      );
    });
  }, [studio]);
}
