import type { CSSProperties } from 'react';
import type { JamPlayer } from '../../core/jam';
import { useJam } from '../../core/react';
import './jam.css';

interface PlayerDotProps {
  player: Pick<JamPlayer, 'name' | 'color' | 'link'>;
  /** From 26 px on there is room for a letter. */
  size?: number;
}

/**
 * Somebody: the first letter of their name in a thin ring of their colour, and without the letter where it is small.
 * Always beside their name, which is what a screen reader says. The ring is dashed while they are away.
 */
export function PlayerDot({ player, size = 14 }: PlayerDotProps) {
  const style = { width: size, height: size, '--player': player.color } as CSSProperties;
  return (
    <span className="player-dot" data-away={player.link === 'away' || undefined} style={style} aria-hidden="true">
      {size >= 26 && [...player.name][0]?.toUpperCase()}
    </span>
  );
}

/** Who plays on this track, in a session. */
export function usePlayerOn(track: number): JamPlayer | null {
  return useJam()?.players.find((player) => player.track === track) ?? null;
}
