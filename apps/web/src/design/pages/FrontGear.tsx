import { Button } from '@astryxdesign/core/Button';
import { ampHistoryOf, instrumentHistoryOf } from '../../ui/showroom/catalog';
import { GUITARS } from '../../ui/showroom/guitars';
import { AmpDrawing, GuitarPicture, InstrumentPicture, Room } from '../gear';

const AMPS = ['smallStudio', 'chime', 'stack', 'bass'];
const PLAYED = ['parlourViolin', 'vintageTenorSax', 'concertGrand', 'midnightVibes'];

/** A part of the front page: a few of them, and the way to all. */
export function FrontGear() {
  return (
    <section className="part">
      <Room>
        <h2>Instruments and amps</h2>
        <p className="lead">Guitars, strings, horns, keys and drums, and the amplifiers to play them through, from a five watt practice amp to a wall of speakers. See what each is good at, and where it comes from.</p>
        <div className="gear-shelf">
          {PLAYED.map((id) => (
            <figure key={id}>
              <InstrumentPicture entry={instrumentHistoryOf(id)!} />
              <figcaption>{instrumentHistoryOf(id)!.name}</figcaption>
            </figure>
          ))}
          {AMPS.map((id) => (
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
