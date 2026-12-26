import type { Guitar } from '../../ui/showroom/guitars';

interface GuitarPictureProps {
  guitar: Guitar;
  /** Which of its finishes. */
  finish?: number;
  /** The way from the page to the top of the website, when a script draws it. site/build.mjs does it for the others. */
  from?: string;
}

/**
 * A guitar as it hangs in front of a player who faces you, low E on top. Pictures of the models in the Showroom, taken by
 * site/tools/guitars.mjs, so they are on the website only: the app has the model itself.
 */
export function GuitarPicture({ guitar, finish = 0, from = '' }: GuitarPictureProps) {
  return (
    <img
      className="gear-guitar"
      src={`${from}pictures/guitars/${guitar.id}-${finish}.webp`}
      width={1600}
      height={468}
      alt={`${guitar.name} in ${guitar.finishes[finish]!.name.toLowerCase()}`}
      loading="lazy"
      decoding="async"
    />
  );
}
