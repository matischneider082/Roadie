import type { InstrumentEntry } from '../../ui/showroom/catalog';
import type { Guitar } from '../../ui/showroom/guitars';
import { frameOf } from './frames';

interface GuitarPictureProps {
  guitar: Guitar;
  /** Which of its finishes. */
  finish?: number;
  /** The way from the page to the top of the website, when a script draws it. site/build.mjs does it for the others. */
  from?: string;
}

/**
 * A guitar as it hangs in front of a player who faces you, low E on top. Pictures of the models in the Showroom, taken by
 * site/tools/gear.mjs, so they are on the website only: the app has the model itself.
 */
export function GuitarPicture({ guitar, finish = 0, from = '' }: GuitarPictureProps) {
  return (
    <img
      className="gear-picture"
      src={`${from}pictures/guitars/${guitar.id}-${finish}.webp`}
      width={1600}
      height={468}
      alt={`${guitar.name} in ${guitar.finishes[finish]!.name.toLowerCase()}`}
      loading="lazy"
      decoding="async"
    />
  );
}

/** Any other instrument, as it stands in the Showroom. */
export function InstrumentPicture({ entry }: { entry: InstrumentEntry }) {
  const { width, height } = frameOf(entry);
  return <img className="gear-picture" src={`pictures/gear/${entry.id}.webp`} width={width} height={height} alt={`${entry.name}, a model from the Showroom`} loading="lazy" decoding="async" />;
}
