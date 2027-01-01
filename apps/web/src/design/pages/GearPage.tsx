import { proportional, Table } from '@astryxdesign/core/Table';
import { Text } from '@astryxdesign/core/Text';
import type { ReactNode } from 'react';
import lockFile from '../../../../../crates/rh-dsp/presets/lock.json';
import type { Patch } from '../../core/model';
import { AMPS, CABS } from '../../ui/board/kinds';
import { AMPS_HISTORY, ampHistoryOf, boardName, CABS_HISTORY, INSTRUMENTS, instrumentHistoryOf, type CabEntry, type InstrumentEntry } from '../../ui/showroom/catalog';
import { GUITARS } from '../../ui/showroom/guitars';
import { sharedSound } from '../../ui/showroom/putOn';
import { AmpCard, AmpDrawing, Away, GuitarCard, GuitarPicture, InstrumentCard, InstrumentPicture, Room } from '../gear';
import { Chapter, Opening, Said } from './parts';

/** An amplifier that is one. `none` is the way past all of them, and is told in words. */
const heads = AMPS_HISTORY.filter(({ id }) => id !== 'none');
const aboutAmp = (id: string) => AMPS.find(({ value }) => value === id)?.about;
// The pedalboard says "this amp" of its own, and here there is none.
const aboutCab = ({ id }: CabEntry) => (id === 'matched' ? 'Follows the amplifier you choose.' : CABS.find(({ value }) => value === id)?.about);
/** Under its name the one to look for in the app. */
function nameOfCab(cab: CabEntry): ReactNode {
  const onBoard = boardName({ ...cab, kind: 'cab' });
  return (
    <>
      <strong>{cab.name}</strong>
      {onBoard && (
        <Text type="supporting" color="secondary" display="block">
          On the pedalboard: {onBoard}
        </Text>
      )}
    </>
  );
}
const speakersOf = ({ id, specs }: CabEntry) => (id === 'matched' ? 'Depends on the amplifier' : (specs.Drivers ?? specs.Driver));

const factory = (lockFile.derivations as unknown as readonly { config: Patch }[]).map(({ config }) => config);

/** Of all that the encyclopedia knows, only the `facts` one chooses by. They stand in the same order on every card of a kind. */
const cardsOf = (entries: readonly InstrumentEntry[], facts: readonly string[]) =>
  entries.map((entry) => {
    const guitar = GUITARS.find(({ id }) => id === entry.id);
    return guitar ? (
      <GuitarCard key={entry.id} guitar={guitar} source={entry.source} facts={facts} />
    ) : (
      <InstrumentCard key={entry.id} entry={entry} about={sharedSound({ ...entry, kind: 'instrument' }, factory) ?? undefined} facts={facts} />
    );
  });
const of = (...families: InstrumentEntry['family'][]) => INSTRUMENTS.filter(({ family }) => families.includes(family));
const isElectricBass = ({ model }: InstrumentEntry) => model === 'studioBass' || model === 'bass';

interface Kind {
  id: string;
  /** In the list, where a word has to do, and over the part. */
  name: string;
  title?: string;
  lead: string;
  /** How many beside each other on a computer, so that none is left alone at the end. */
  across: 'two' | 'three' | 'four';
  /** In long pictures. */
  lying?: boolean;
  cards: ReactNode[];
}
const KINDS: readonly Kind[] = [
  {
    id: 'guitars',
    name: 'Guitars',
    lead: 'Each has its own pickups, woods and pick attack. The bars compare one with another, from 0 to 100. They are a guide for the ear and not measurements.',
    across: 'three',
    lying: true,
    cards: cardsOf(of('guitar').filter((entry) => !isElectricBass(entry)), ['Best for', 'Pickups', 'Body / top', 'Scale length']),
  },
  {
    id: 'basses',
    name: 'Basses',
    title: 'Electric basses',
    lead: 'With four strings or five. The double bass stands with the strings.',
    across: 'two',
    lying: true,
    cards: cardsOf(INSTRUMENTS.filter(isElectricBass), ['Pickups', 'Scale length']),
  },
  {
    id: 'strings',
    name: 'Strings',
    lead: 'From a violin to a double bass, bowed or plucked.',
    across: 'four',
    cards: cardsOf([...of('strings'), instrumentHistoryOf('uprightDoubleBass')!], ['Tuning', 'Body', 'Technique']),
  },
  {
    id: 'horns',
    name: 'Horns',
    title: 'Horns and winds',
    lead: 'Trumpets, saxophones and a flute.',
    across: 'three',
    cards: cardsOf(of('trumpet', 'saxophone', 'flute'), ['Key', 'Register', 'Bell', 'Mute', 'Reed', 'Length']),
  },
  {
    id: 'keys',
    name: 'Keys',
    title: 'Keys and mallets',
    lead: 'Hammers, tines, reeds, wheels and bars, for whoever comes from a keyboard.',
    across: 'four',
    cards: cardsOf(of('keyboard'), ['Keys', 'Manuals', 'Voices', 'Range', 'Action', 'Source', 'Registration', 'Oscillators', 'Filter', 'Bars', 'Pedal']),
  },
  {
    id: 'drums',
    name: 'Drums',
    lead: 'Kits with sticks and brushes, and a machine.',
    across: 'four',
    cards: cardsOf(of('drums'), ['Kick', 'Snare', 'Playing', 'Voices', 'Grid']),
  },
  {
    id: 'amps',
    name: 'Amplifiers',
    lead: 'Modelled heads, each drawn on the cabinet it is matched to. You can put it on any other, wire most of them three ways, or leave them out and play straight into the desk. Headroom is how loud it stays clean, punch how hard a note hits, and sag how much it gives way when played hard.',
    across: 'three',
    cards: heads.map((amp) => <AmpCard key={amp.id} amp={amp} about={aboutAmp(amp.id)} />),
  },
];
const LIST = [...KINDS.map(({ id, name, cards }) => ({ id, name, count: cards.length })), { id: 'cabinets', name: 'Cabinets', count: CABS_HISTORY.length }];

/** What the website shows at gear/: every instrument, amplifier and cabinet a sound can be built from. */
export function GearPage() {
  return (
    <main id="main">
      <Opening
        title="Instruments and amps"
        picture={
          <div className="gear-row">
            <InstrumentPicture entry={instrumentHistoryOf('hearthCello')!} />
            <InstrumentPicture entry={instrumentHistoryOf('vintageTenorSax')!} />
            <AmpDrawing amp={ampHistoryOf('stack')!} on />
            <GuitarPicture guitar={GUITARS[0]!} />
          </div>
        }
      >
        <p>
          {INSTRUMENTS.length} instruments, {heads.length} amplifiers and {CABS_HISTORY.length} ways out to a speaker or the desk. Put any of
          them together, and change your mind after the take.
        </p>
        <p>In the browser app they all stand in the Showroom, in 3D, with the story behind each.</p>
      </Opening>

      <Room>
        {/* As far as this goes, the way to another kind and the way into the app stay in sight. */}
        <div className="kinds-reach">
          <div className="kinds-line">
            <a href="#kinds">All kinds</a>
            <a href="play/">Play in the browser</a>
          </div>
          <div className="kinds" id="kinds">
            <nav aria-label="Kinds of gear">
              <ul>
                {LIST.map(({ id, name, count }) => (
                  <li key={id}>
                    <a href={`#${id}`}>
                      {name} <span>{count}</span>
                    </a>
                  </li>
                ))}
              </ul>
            </nav>
            <a href="play/">Play in the browser</a>
          </div>

          {KINDS.map(({ id, name, title = name, lead, across, lying, cards }) => (
            <Chapter key={id} id={id} title={title} lead={lead}>
              <div className={`gear-cards by-${across}${lying ? ' lying' : ''}`}>{cards}</div>
            </Chapter>
          ))}

          <Chapter id="cabinets" title="Cabinets" lead="The box shapes a sound as much as the amplifier does.">
            <Table<CabEntry & Record<string, unknown>>
              data={CABS_HISTORY as (CabEntry & Record<string, unknown>)[]}
              idKey="id"
              verticalAlign="top"
              aria-label="Cabinets"
              columns={[
                { key: 'name', header: 'Cabinet', width: proportional(1.2, { minWidth: 130 }), renderCell: nameOfCab },
                { key: 'about', header: 'What it does', width: proportional(1.9, { minWidth: 205 }), renderCell: aboutCab },
                { key: 'speakers', header: 'Speakers', width: proportional(1, { minWidth: 108 }), renderCell: (cab) => <Said what="Speakers">{speakersOf(cab)}</Said> },
                { key: 'era', header: 'From', width: proportional(1, { minWidth: 108 }), renderCell: ({ era }) => <Said what="From">{era}</Said> },
                {
                  key: 'source',
                  header: 'Source',
                  width: proportional(1.4, { minWidth: 150 }),
                  renderCell: ({ source }) => <Away href={source.url}>{source.label}</Away>,
                },
              ]}
            />
          </Chapter>
        </div>

        <Chapter
          id="names"
          title="What the names mean"
          lead="They are ours. Each says what kind of thing it recreates, and the source beside it is where that kind comes from. Nobody named there made or approved it."
        >
          <p className="next">
            <a className="button first" href="play/">Play in the browser</a>
            <a className="button" href="guide/song-tones/">How the pedalboard works</a>
            <a href="#top">Back to the top</a>
          </p>
        </Chapter>
      </Room>
    </main>
  );
}
