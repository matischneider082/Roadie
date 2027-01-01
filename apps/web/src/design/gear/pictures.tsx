import type { InstrumentEntry } from '../../ui/showroom/catalog';
import type { Guitar } from '../../ui/showroom/guitars';
import { frameOf } from './frames';

interface GuitarPictureProps {
  guitar: Guitar;
  /** Which of its finishes. */
  finish?: number;
  /** It is there for a choice that may come. On a slow line, what is seen goes first. */
  isUnseen?: boolean;
}

/**
 * A guitar as it hangs in front of a player who faces you, low E on top. Pictures of the models in the Showroom, taken by
 * site/tools/gear.mjs, so they are on the website only: the app has the model itself.
 */
export function GuitarPicture({ guitar, finish = 0, isUnseen }: GuitarPictureProps) {
  return (
    <img
      className="gear-picture"
      src={`pictures/guitars/${guitar.id}-${finish}.webp`}
      width={1600}
      height={468}
      alt={`${guitar.name} in ${guitar.finishes[finish]!.name.toLowerCase()}`}
      loading="lazy"
      decoding="async"
      fetchPriority={isUnseen ? 'low' : undefined}
    />
  );
}

/** Any other instrument, as it stands in the Showroom. */
export function InstrumentPicture({ entry }: { entry: InstrumentEntry }) {
  const { width, height } = frameOf(entry);
  return <img className="gear-picture" src={`pictures/gear/${entry.id}.webp`} width={width} height={height} alt={`${entry.name}, a model from the Showroom`} loading="lazy" decoding="async" />;
}
