import { Button } from '@astryxdesign/core/Button';
import { Grid } from '@astryxdesign/core/Grid';
import { Link } from '@astryxdesign/core/Link';
import { proportional, Table } from '@astryxdesign/core/Table';
import { AMPS, CABS } from '../../ui/board/kinds';
import { AMPS_HISTORY, ampHistoryOf, CABS_HISTORY, instrumentHistoryOf, type CabEntry } from '../../ui/showroom/catalog';
import { GUITARS } from '../../ui/showroom/guitars';
import { AmpCard, AmpDrawing, GuitarCard, GuitarPicture, Room } from '../gear';
import { Chapter, Opening } from './parts';

/** An amplifier that is one. `none` is the way past all of them, and is told in words. */
const heads = AMPS_HISTORY.filter(({ id }) => id !== 'none');
const aboutAmp = (id: string) => AMPS.find(({ value }) => value === id)?.about;
const aboutCab = (id: string) => CABS.find(({ value }) => value === id)?.about;

/** What the website shows at gear/: every guitar, amplifier and cabinet a sound can be built from. */
export function GearPage() {
  return (
    <main id="main">
      <Opening
        title="Amps and guitars"
        picture={
          <div className="gear-row">
            <AmpDrawing amp={ampHistoryOf('stack')!} on />
            <GuitarPicture guitar={GUITARS[0]!} />
          </div>
        }
      >
        <p>
          {GUITARS.length} guitars, {heads.length} amplifiers and {CABS_HISTORY.length} ways out to a speaker or the desk. Put any
          of them together, and change your mind after the take.
        </p>
        <p className="go">
          <Button variant="primary" label="Play in the browser" href="play/" />
          <Button label="How the pedalboard works" href="guide/song-tones/" />
        </p>
      </Opening>

      <Room>
        <Chapter id="guitars" title="Guitars" lead="Each has its own pickups, woods and pick attack. They are shown to one scale, so the bass is longer.">
          <Grid columns={{ minWidth: 380, max: 2 }} columnGap={10} rowGap={10}>
            {GUITARS.map((guitar) => (
              <GuitarCard key={guitar.id} guitar={guitar} source={instrumentHistoryOf(guitar.id)?.source} />
            ))}
          </Grid>
        </Chapter>

        <Chapter
          id="amps"
          title="Amplifiers"
          lead="Modelled heads, each drawn on the cabinet it is matched to. You can put it on any other, wire most of them three ways, or leave them out and play straight into the desk."
        >
          <Grid columns={{ minWidth: 270, max: 3 }} columnGap={10} rowGap={10}>
            {heads.map((amp) => (
              <AmpCard key={amp.id} amp={amp} about={aboutAmp(amp.id)} />
            ))}
          </Grid>
        </Chapter>

        <Chapter id="cabinets" title="Cabinets" lead="The box shapes a sound as much as the amplifier does.">
          <Table<CabEntry & Record<string, unknown>>
            data={CABS_HISTORY as (CabEntry & Record<string, unknown>)[]}
            idKey="id"
            verticalAlign="top"
            columns={[
              { key: 'name', header: 'Cabinet', width: proportional(1.2, { minWidth: 190 }), renderCell: ({ name }) => <strong>{name}</strong> },
              { key: 'speakers', header: 'Speakers', width: proportional(1, { minWidth: 130 }), renderCell: ({ specs }) => specs.Drivers ?? specs.Driver ?? 'As the amplifier' },
              { key: 'about', header: 'What it does', width: proportional(2, { minWidth: 250 }), renderCell: ({ id }) => aboutCab(id) },
              { key: 'era', header: 'From', width: proportional(1, { minWidth: 140 }) },
              {
                key: 'source',
                header: 'Source',
                width: proportional(1.2, { minWidth: 190 }),
                renderCell: ({ source }) => <Link color="inherit" href={source.url}>{source.label}</Link>,
              },
            ]}
          />
        </Chapter>

        <Chapter
          id="names"
          title="What the names mean"
          lead="They are ours. Each says what kind of thing it recreates, and the source beside it is where that kind comes from. Nobody named there made or approved it."
        >
          <p>The bars compare one with another. They are a guide for the ear and not measurements. In the app, the Showroom turns every guitar in 3D and tells the story behind it.</p>
        </Chapter>
      </Room>
    </main>
  );
}
