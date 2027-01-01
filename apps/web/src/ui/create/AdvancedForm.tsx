import { useMemo, useRef, type DOMAttributes, type ReactNode } from 'react';
import type { Part } from '../../core/compose';
import type { Category } from '../../core/model';
import { useStudio } from '../../core/react';
import { Button, Chooser, Stepper } from '../controls';
import {
  bringChoicesBack, choose, choosePlayer, chooseSound, chosen, dropChoices, earlier, forgetName, isAny, KEYS, LENGTHS, plain, PLAYERS,
} from './choices';
import { CreateNote } from './CreateNote';
import { useWish } from './useWish';

const MODES = [
  { value: 'major', label: 'Major' },
  { value: 'minor', label: 'Minor' },
] as const;
const SLOWEST = 40;
const FASTEST = 240;
/** As they are called above the sounds of the Play view. */
const KINDS: Record<Category, string> = {
  keys: 'Keys', organ: 'Organ', guitar: 'Guitar', bass: 'Bass', pads: 'Pads', leads: 'Leads', drums: 'Drums',
};

/** Every wish as a field of its own. They show what the words of the simple form mean, until somebody chooses. */
export function AdvancedForm() {
  const studio = useStudio();
  const { choices, told, wish } = useWish();
  const before = earlier.use();
  const untouched = useRef(choices);
  const styles = useMemo(() => studio.styles(), [studio]);
  if (!told || !wish) return null;
  const soundsOf = (kind: Category) =>
    studio.catalog.patches.filter(({ category }) => category === kind).map(({ id, name }) => (
      <option key={id} value={id}>
        {name}
      </option>
    ));
  /** Where there are sounds for a part. The words may have named one of another kind: an organ that has the tune. */
  const kindsFor = (part: Part, usual: readonly Category[]) => {
    const named = [plain(told, choices.style).sounds[part], wish.sounds[part]];
    const theirs = studio.catalog.patches.filter(({ id }) => named.includes(id)).map(({ category }) => category);
    return [...new Set([...usual, ...theirs])];
  };

  return (
    <div className="create-fields">
      <Labelled label="Name" of="create-name">
        <input
          id="create-name"
          className="text-field"
          maxLength={80}
          spellCheck={false}
          placeholder="Named after its style and key"
          value={wish.name}
          onChange={(event) => choose(told, 'name', event.currentTarget.value)}
          onBlur={() => wish.name.trim() === '' && forgetName()}
        />
      </Labelled>

      <Labelled label="Style">
        <Chooser
          label="Style"
          className="create-chips"
          options={styles.map(({ id, name }) => ({ value: id, label: name }))}
          value={wish.style}
          onChange={(id) => choose(told, 'style', id)}
        />
      </Labelled>

      <div className="create-pair">
        <Labelled label="Key" of="create-key">
          <select
            id="create-key"
            className="text-field"
            value={wish.root}
            onChange={(event) => choose(told, 'root', Number(event.currentTarget.value))}
          >
            {KEYS.map((name, root) => (
              <option key={name} value={root}>
                {name}
              </option>
            ))}
          </select>
        </Labelled>
        <Labelled label="Mode">
          <Chooser
            label="Mode"
            options={MODES}
            value={wish.minor ? 'minor' : 'major'}
            onChange={(mode) => choose(told, 'minor', mode === 'minor')}
          />
        </Labelled>
      </div>

      <Labelled
        label="Tempo"
        of="create-tempo"
        end={
          <Stepper
            label="Tempo"
            value={wish.tempo}
            min={SLOWEST}
            max={FASTEST}
            format={(bpm) => `${bpm} bpm`}
            onChange={(bpm) => choose(told, 'tempo', bpm)}
          />
        }
        // Slider and buttons have moved by the time the browser finds out that a finger on them only scrolls.
        onPointerDownCapture={() => (untouched.current = chosen.get())}
        onPointerCancel={() => chosen.set(untouched.current)}
      >
        <input
          id="create-tempo"
          type="range"
          min={SLOWEST}
          max={FASTEST}
          value={wish.tempo}
          aria-valuetext={`${wish.tempo} beats per minute`}
          onChange={(event) => choose(told, 'tempo', Number(event.currentTarget.value))}
        />
      </Labelled>

      <Labelled label="Length">
        <Chooser label="Length" options={LENGTHS} value={wish.length} onChange={(length) => choose(told, 'length', length)} />
      </Labelled>

      <Labelled label="Who plays">
        <ul className="create-players">
          {PLAYERS.map(({ part, name, sounds }) => {
            const kinds = kindsFor(part, sounds);
            const plays = wish.parts.includes(part);
            const isLast = plays && wish.parts.length === 1;
            return (
              <li key={part}>
                <label>
                  <input
                    type="checkbox"
                    checked={plays}
                    disabled={isLast}
                    aria-describedby={isLast ? 'create-last' : undefined}
                    onChange={() => choosePlayer(told, part, !plays)}
                  />
                  {name}
                </label>
                {sounds.length === 0 ? (
                  <span>The kit of the style</span>
                ) : (
                  <select
                    className="text-field"
                    aria-label={`Sound of the ${name.toLowerCase()}`}
                    disabled={!plays}
                    value={wish.sounds[part] ?? ''}
                    onChange={(event) => chooseSound(told, part, event.currentTarget.value)}
                  >
                    <option value="">What suits the style</option>
                    {kinds.length === 1
                      ? soundsOf(kinds[0]!)
                      : kinds.map((kind) => (
                          <optgroup key={kind} label={KINDS[kind]}>
                            {soundsOf(kind)}
                          </optgroup>
                        ))}
                  </select>
                )}
              </li>
            );
          })}
        </ul>
        {wish.parts.length === 1 && (
          <p id="create-last" className="create-note">
            One has to play, so the last one stays.
          </p>
        )}
      </Labelled>

      {isAny(choices) ? (
        <Button icon="reset" edge="start" onClick={dropChoices}>
          Drop my choices
        </Button>
      ) : (
        before &&
        isAny(before.choices) && (
          <Button icon="undo" edge="start" onClick={bringChoicesBack}>
            Put my choices back
          </Button>
        )
      )}
      <CreateNote />
    </div>
  );
}

interface LabelledProps extends Pick<DOMAttributes<HTMLElement>, 'onPointerDownCapture' | 'onPointerCancel'> {
  label: string;
  /** Id of the field. Choosers have a label of their own, so for them this one is only seen. */
  of?: string;
  end?: ReactNode;
  children: ReactNode;
}

function Labelled({ label, of, end, children, ...onPointer }: LabelledProps) {
  return (
    <div className="create-field" {...onPointer}>
      <div className="create-label">
        {of ? <label htmlFor={of}>{label}</label> : <span aria-hidden="true">{label}</span>}
        {end}
      </div>
      {children}
    </div>
  );
}
