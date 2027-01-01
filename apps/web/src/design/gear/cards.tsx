import { Card } from '@astryxdesign/core/Card';
import { Heading } from '@astryxdesign/core/Heading';
import { Link } from '@astryxdesign/core/Link';
import { Text } from '@astryxdesign/core/Text';
import type { ReactNode } from 'react';
import { ampHistoryOf, cabHistoryOf, type AmpEntry, type InstrumentEntry, type SourceRef } from '../../ui/showroom/catalog';
import type { Guitar } from '../../ui/showroom/guitars';
import { AmpDrawing } from './AmpDrawing';
import { FinishChoice, inWords, SpecList, ToneBars } from './facts';
import { GuitarPicture, InstrumentPicture } from './pictures';

/** Another website, beside this one, so that the place on a long page is not lost. The sign says so before the press. */
export function Away({ href, children }: { href: string; children: ReactNode }) {
  return (
    <Link className="gear-away" type="inherit" color="inherit" href={href} isExternalLink newTabLabel=" (opens a new tab)">
      {children}
    </Link>
  );
}

interface GearCardProps {
  name: string;
  /** Under the name: when, and what kind of thing it recreates. */
  origin: string;
  picture: ReactNode;
  /** What of it can be chosen. */
  choice?: ReactNode;
  /** A sentence or two for a player. */
  about?: string;
  /** Where the facts can be looked up. */
  source?: SourceRef;
  /** `ToneBars`, and a `SpecList` under them. */
  children?: ReactNode;
}

/**
 * One piece of gear among others: a picture on the bare sheet, its name, and what tells it from the next. No box. Those
 * that stand beside each other in `gear-cards` share the lines their parts are on.
 */
export function GearCard({ name, origin, picture, choice, about, source, children }: GearCardProps) {
  return (
    <Card className="gear-card" padding={0}>
      {picture}
      <div className="gear-name">
        <Heading level={3}>{name}</Heading>
        <Text type="supporting" color="secondary" as="p" display="block">
          {origin}
        </Text>
      </div>
      {choice}
      {about && (
        <Text className="gear-about" as="p" display="block">
          {about}
        </Text>
      )}
      {children}
      {source && (
        <Text className="gear-source" type="supporting" color="secondary" as="p" display="block">
          Source: <Away href={source.url}>{source.label}</Away>
        </Text>
      )}
    </Card>
  );
}

/** The encyclopedia ends most of these with "lineage", which nobody says of an instrument. */
const originOf = ({ era, maker }: AmpEntry | InstrumentEntry): string => `${era} · ${maker.replace(/ lineage$/, '')}`;

/** An amplifier with the cabinet it is matched to. */
export function AmpCard({ amp, about }: { amp: AmpEntry; about?: string }) {
  return (
    <GearCard name={amp.name} origin={originOf(amp)} picture={<AmpDrawing amp={amp} />} about={about} source={amp.source}>
      <ToneBars stats={Object.entries(amp.stats).map(([key, value]) => [inWords(key), value])} />
    </GearCard>
  );
}

/** A guitar is no factory sound: it is one of its own, with the amplifier that belongs to it, as soon as it is on a track. */
const ownSound = ({ rig: { amp, cab } }: Guitar): string =>
  `In the Showroom this is a sound of its own. Its amp is ${ampHistoryOf(amp)!.name}, ${cab === 'direct' ? 'straight into the desk' : `through ${cabHistoryOf(cab)!.name}`}.`;

interface FactsProps {
  /** Which of its facts, in this order. Those it does not have are left out. */
  facts?: readonly string[];
}

/** A guitar in any of its finishes. */
export function GuitarCard({ guitar, source, facts }: { guitar: Guitar; source?: SourceRef } & FactsProps) {
  const pictures = <div className="gear-by-finish">{guitar.finishes.map(({ name }, i) => <GuitarPicture key={name} guitar={guitar} finish={i} isUnseen={i > 0} />)}</div>;
  return (
    <GearCard name={guitar.name} origin={guitar.family} picture={pictures} choice={<FinishChoice guitar={guitar} />} about={ownSound(guitar)} source={source}>
      <ToneBars stats={Object.entries(guitar.stats)} />
      <SpecList rows={factsOf(guitar.specs, facts)} />
    </GearCard>
  );
}

/** Any other instrument. `about` says which sound of the app it is. */
export function InstrumentCard({ entry, about, facts }: { entry: InstrumentEntry; about?: string } & FactsProps) {
  return (
    <GearCard name={entry.name} origin={originOf(entry)} picture={<InstrumentPicture entry={entry} />} about={about} source={entry.source}>
      <ToneBars stats={Object.entries(entry.stats).map(([key, value]) => [inWords(key), value])} />
      <SpecList rows={factsOf(entry.specs, facts)} />
    </GearCard>
  );
}

/** Two facts have a second name in the encyclopedia. */
const SAME: Record<string, string> = { Pickup: 'Pickups', Scale: 'Scale length' };

function factsOf(specs: Record<string, string>, facts?: readonly string[]): [name: string, value: string][] {
  const all = Object.entries(specs).map(([name, value]): [string, string] => [SAME[name] ?? name, value]);
  return facts ? facts.flatMap((fact) => all.filter(([name]) => name === fact)) : all;
}
