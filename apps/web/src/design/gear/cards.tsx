import { Card } from '@astryxdesign/core/Card';
import { Heading } from '@astryxdesign/core/Heading';
import { Link } from '@astryxdesign/core/Link';
import { Text } from '@astryxdesign/core/Text';
import { VStack } from '@astryxdesign/core/VStack';
import type { ReactNode } from 'react';
import type { AmpEntry, InstrumentEntry, SourceRef } from '../../ui/showroom/catalog';
import type { Guitar } from '../../ui/showroom/guitars';
import { AmpDrawing } from './AmpDrawing';
import { FinishNames, inWords, SpecList, ToneBars } from './facts';
import { GuitarPicture, InstrumentPicture } from './pictures';

interface GearCardProps {
  name: string;
  /** Under the name: when, and what line it comes from. */
  origin: string;
  picture: ReactNode;
  /** One sentence for a player. */
  about?: string;
  /** Where the facts can be looked up. */
  source?: SourceRef;
  children?: ReactNode;
}

/** One piece of gear among others: a picture on the bare sheet, its name, and what tells it from the next. No box. */
export function GearCard({ name, origin, picture, about, source, children }: GearCardProps) {
  return (
    <Card className="gear-card" padding={0}>
      <VStack gap={4}>
        {picture}
        <div>
          <Heading level={3}>{name}</Heading>
          <Text type="supporting" color="secondary" as="p" display="block">
            {origin}
          </Text>
        </div>
        {about && (
          <Text as="p" display="block">
            {about}
          </Text>
        )}
        {children}
        {source && (
          <Text type="supporting" color="secondary" as="p" display="block">
            Source: <Link type="inherit" color="inherit" href={source.url}>{source.label}</Link>
          </Text>
        )}
      </VStack>
    </Card>
  );
}

/** An amplifier with the cabinet it is matched to. */
export function AmpCard({ amp, about }: { amp: AmpEntry; about?: string }) {
  return (
    <GearCard name={amp.name} origin={`${amp.era} · ${amp.maker}`} picture={<AmpDrawing amp={amp} />} about={about} source={amp.source}>
      <ToneBars stats={Object.entries(amp.stats).map(([key, value]) => [inWords(key), value])} />
    </GearCard>
  );
}

/** A guitar in its first finish. */
export function GuitarCard({ guitar, source }: { guitar: Guitar; source?: SourceRef }) {
  return (
    <GearCard name={guitar.name} origin={guitar.family} picture={<GuitarPicture guitar={guitar} />} source={source}>
      <ToneBars stats={Object.entries(guitar.stats)} />
      <SpecList rows={Object.entries(guitar.specs)} />
      <FinishNames finishes={guitar.finishes} />
    </GearCard>
  );
}

/** Any other instrument. `sound` is the name of the factory sound that comes closest to it. */
export function InstrumentCard({ entry, sound }: { entry: InstrumentEntry; sound?: string }) {
  return (
    <GearCard name={entry.name} origin={`${entry.era} · ${entry.maker}`} picture={<InstrumentPicture entry={entry} />} source={entry.source}>
      <ToneBars stats={Object.entries(entry.stats).map(([key, value]) => [inWords(key), value])} />
      <SpecList rows={[...Object.entries(entry.specs), ...(sound ? [['Closest sound', sound] as const] : [])]} />
    </GearCard>
  );
}
