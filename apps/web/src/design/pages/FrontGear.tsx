import { Button } from '@astryxdesign/core/Button';
import { ampHistoryOf } from '../../ui/showroom/catalog';
import { GUITARS } from '../../ui/showroom/guitars';
import { AmpDrawing, GuitarPicture, Room } from '../gear';

const SHOWN = ['smallStudio', 'chime', 'stack', 'bass'];

/** A part of the front page: a few of them, and the way to all. */
export function FrontGear() {
  return (
    <section className="part">
      <Room>
        <h2>Amps and guitars</h2>
        <p className="lead">From a five watt practice amp to a wall of speakers, and ten guitars to play through them. See what each is good at, and where it comes from.</p>
        <div className="gear-shelf">
          {SHOWN.map((id) => (
            <figure key={id}>
              <AmpDrawing amp={ampHistoryOf(id)!} />
              <figcaption>{ampHistoryOf(id)!.name}</figcaption>
            </figure>
          ))}
          {[GUITARS[0]!, GUITARS[2]!].map((guitar) => (
            <figure key={guitar.id} className="long">
              <GuitarPicture guitar={guitar} />
              <figcaption>{guitar.name}</figcaption>
            </figure>
          ))}
        </div>
        <p className="more">
          <Button label="See all of them" href="gear/" />
        </p>
      </Room>
    </section>
  );
}
