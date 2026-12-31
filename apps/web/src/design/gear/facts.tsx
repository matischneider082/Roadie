import { MetadataList, MetadataListItem } from '@astryxdesign/core/MetadataList';
import { ProgressBar } from '@astryxdesign/core/ProgressBar';
import type { CSSProperties } from 'react';
import { Icon } from '../../ui/controls/icons';
import type { AmpEntry } from '../../ui/showroom/catalog';
import type { Finish, Guitar } from '../../ui/showroom/guitars';
import { cssColor } from '../../ui/showroom/renderer';

/** `lowEnd` in the encyclopedia is "Low end" to a reader. */
export const inWords = (key: string): string => key.replace(/([A-Z])/g, (letter) => ` ${letter.toLowerCase()}`).replace(/^./, (first) => first.toUpperCase());

/** What a sound tends to, 0 to 100 each, to compare one with another. Not measurements, and never the only description. */
export function ToneBars({ stats, label = 'Tone comparison' }: { stats: readonly (readonly [name: string, value: number])[]; label?: string }) {
  return (
    <ul className="gear-tone" aria-label={label}>
      {stats.map(([name, value]) => (
        <li key={name}>
          <span>{name}</span>
          {/* Read out, a bar like this is something that still loads. The name and the number say all of it. */}
          <div aria-hidden="true">
            <ProgressBar label={name} value={value} isLabelHidden />
          </div>
          <span>{value}</span>
        </li>
      ))}
    </ul>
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

/**
 * The same for a page without a script. The drops are radio buttons, and gear.css shows what belongs to the chosen one:
 * of everything in a `gear-by-finish` of this card, the first belongs to the first finish, and so on.
 */
export function FinishChoice({ guitar: { id, name, finishes } }: { guitar: Guitar }) {
  return (
    <div className="gear-finishes" role="radiogroup" aria-label={`Finish of ${name}`}>
      <div>
        <span>Finish</span>
        <strong className="gear-by-finish">
          {finishes.map((finish) => (
            <span key={finish.name}>{finish.name}</span>
          ))}
        </strong>
      </div>
      {finishes.map((finish, i) => (
        <label key={finish.name} title={finish.name}>
          <input type="radio" name={`finish-${id}`} aria-label={finish.name} defaultChecked={i === 0} />
          <span className="gear-drop" style={lacquer(finish)}>
            <Icon name="check" size={18} />
          </span>
        </label>
      ))}
    </div>
  );
}

const lacquer = ({ body, edge }: Finish) =>
  ({ '--lit': cssColor(body, 1.32), '--lacquer': cssColor(body), '--edge-tone': cssColor(edge) }) as CSSProperties;
