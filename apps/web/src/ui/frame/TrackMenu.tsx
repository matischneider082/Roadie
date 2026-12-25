import { useJam, useStudio, useView } from '../../core/react';
import { MenuButton, type MenuItem } from '../controls';

/** "Track 1 of 4": which one the guitar plays. A tap lists the others. A guest has only one. */
export function TrackMenu({ edge }: { edge?: 'start' | 'end' }) {
  const studio = useStudio();
  const jam = useJam();
  const { tracks, armed } = useView((view) => ({ tracks: view.project.tracks, armed: view.armed }));
  if (jam) return null;
  const at = tracks.findIndex((track) => track.id === armed);
  const current = tracks[at];

  const items: MenuItem[] = tracks.map((track) => ({
    label: track.name,
    detail: track.name === track.patch.name ? undefined : track.patch.name,
    checked: track.id === armed,
    onSelect: () => studio.dispatch({ type: 'armTrack', track: track.id }),
  }));
  items.push({
    label: 'Add a track',
    checked: false,
    disabled: tracks.length >= 16,
    onSelect: () => studio.dispatch({ type: 'addTrack', preset: studio.catalog.patches[0]!.id }),
  });
  const place = `${at + 1} of ${tracks.length}`;
  return (
    <MenuButton className="track-menu" edge={edge} label="Track you are playing" items={items}>
      {/* The name of the sound stands beside it already. */}
      {!current ? 'No track yet' : current.name === current.patch.name ? `Track ${place}` : `${current.name}, ${place}`}
    </MenuButton>
  );
}
