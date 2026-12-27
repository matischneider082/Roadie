import { MetadataList, MetadataListItem } from '@astryxdesign/core/MetadataList';
import { ProgressBar } from '@astryxdesign/core/ProgressBar';
import type { CSSProperties } from 'react';
import { Icon } from '../../ui/controls/icons';
import type { AmpEntry } from '../../ui/showroom/catalog';
import type { Finish } from '../../ui/showroom/guitars';
import { cssColor } from '../../ui/showroom/renderer';

/** `lowEnd` in the encyclopedia is "Low end" to a reader. */
export const inWords = (key: string): string => key.replace(/([A-Z])/g, (letter) => ` ${letter.toLowerCase()}`).replace(/^./, (first) => first.toUpperCase());

/** What a sound tends to, 0 to 100 each, to compare one with another. Not measurements, and never the only description. */
export function ToneBars({ stats, label = 'Tone comparison' }: { stats: readonly (readonly [name: string, value: number])[]; label?: string }) {
  return (
    <div className="gear-tone" role="group" aria-label={label}>
      {stats.map(([name, value]) => (
        <ProgressBar key={name} label={name} value={value} hasValueLabel formatValueLabel={String} />
      ))}
    </div>
  );
}

/** Names and what they are. */
export function SpecList({ rows, label }: { rows: readonly (readonly [name: string, value: string])[]; label?: string }) {
  return (
    <MetadataList className="gear-specs" aria-label={label}>
      {rows.map(([name, value]) => (
        <MetadataListItem key={name} label={name}>
          {value}
        </MetadataListItem>
      ))}
    </MetadataList>
  );
}

/** The three ways the head of an amplifier can be wired, and what each does to the sound. */
export const CircuitMods = ({ mods }: { mods: AmpEntry['mods'] }) => (
  <SpecList label="Circuit voicings" rows={[['Stock', mods.stock], ['Boost', mods.preampBoost], ['Hot rod', mods.hotRod]]} />
);

interface FinishesProps {
  finishes: readonly Finish[];
  /** Which one is shown. */
  chosen: number;
  onChoose: (index: number) => void;
}

/** The finishes of a guitar as drops of lacquer, with the name of the one that is shown. */
export function FinishPicker({ finishes, chosen, onChoose }: FinishesProps) {
  return (
    <div className="gear-finishes" role="group" aria-label="Finish">
      <div>
        <span>Finish</span>
        <strong aria-live="polite">{finishes[chosen]?.name}</strong>
      </div>
      {finishes.map((finish, i) => (
        <button key={finish.name} type="button" aria-label={finish.name} title={finish.name} aria-pressed={chosen === i} onClick={() => onChoose(i)}>
          <span className="gear-drop" style={lacquer(finish)}>
            {chosen === i && <Icon name="check" size={18} />}
          </span>
        </button>
      ))}
    </div>
  );
}

/** The same drops where there is nothing to choose, with all of their names. */
export function FinishNames({ finishes }: { finishes: readonly Finish[] }) {
  return (
    <ul className="gear-finish-names">
      {finishes.map((finish) => (
        <li key={finish.name}>
          <span className="gear-drop" style={lacquer(finish)} />
          {finish.name}
        </li>
      ))}
    </ul>
  );
}

const lacquer = ({ body, edge }: Finish) =>
  ({ '--lit': cssColor(body, 1.32), '--lacquer': cssColor(body), '--edge-tone': cssColor(edge) }) as CSSProperties;
