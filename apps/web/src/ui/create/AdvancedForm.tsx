import { useEffect, useMemo, type ReactNode } from 'react';
import type { Brief, Length, Part } from '../../core/compose';
import type { Category } from '../../core/model';
import { useStudio } from '../../core/react';
import { Chooser } from '../controls';
import { description, fields, withStyle } from './state';

const KEYS = ['C', 'C# / Db', 'D', 'Eb', 'E', 'F', 'F#', 'G', 'G# / Ab', 'A', 'Bb', 'B'];
const MODES = [
  { value: 'major', label: 'Major' },
  { value: 'minor', label: 'Minor' },
] as const;
const LENGTHS: readonly { value: Length; label: string }[] = [
  { value: 'loop', label: 'Loop, 8 bars' },
  { value: 'short', label: 'Short, 24 bars' },
  { value: 'full', label: 'Full, 52 bars' },
];
/** Who can play, and which sounds suit them. The drummer brings the kit that belongs to the style. */
const PLAYERS: readonly { part: Part; name: string; sounds: readonly Category[] }[] = [
  { part: 'drums', name: 'Drums', sounds: [] },
  { part: 'bass', name: 'Bass', sounds: ['bass'] },
  { part: 'chords', name: 'Chords', sounds: ['keys', 'organ', 'guitar'] },
  { part: 'pad', name: 'Pad', sounds: ['pads'] },
  { part: 'lead', name: 'Lead', sounds: ['leads', 'guitar', 'keys'] },
];

/** Every wish as a field of its own. It begins with what the words of the simple form meant. */
export function AdvancedForm() {
  const studio = useStudio();
  const written = fields.use();
  const styles = useMemo(() => studio.styles(), [studio]);
  useEffect(() => {
    if (!fields.get()) fields.set(studio.understand(description.get())!.brief);
  }, [studio]);
  if (!written) return null;
  const change = (wish: Partial<Brief>) => fields.set({ ...written, ...wish });
  const toggle = (part: Part) => {
    const parts = PLAYERS.map((player) => player.part).filter((p) => (p === part) !== written.parts.includes(p));
    // Nobody at all is not a band.
    if (parts.length > 0) change({ parts });
  };

  return (
    <div className="create-fields">
      <Labelled label="Name" of="create-name">
        <input
          id="create-name"
          className="text-field"
          maxLength={80}
          spellCheck={false}
          value={written.name}
          onChange={(event) => change({ name: event.currentTarget.value })}
        />
      </Labelled>

      <Labelled label="Style">
        <Chooser
          label="Style"
          className="create-chips"
          options={styles.map(({ id, name }) => ({ value: id, label: name }))}
          value={written.style}
          onChange={(id) => fields.set(withStyle(written, styles.find((style) => style.id === id)!))}
        />
      </Labelled>

      <div className="create-pair">
        <Labelled label="Key" of="create-key">
          <select
            id="create-key"
            className="text-field"
            value={written.root}
            onChange={(event) => change({ root: Number(event.currentTarget.value) })}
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
            value={written.minor ? 'minor' : 'major'}
            onChange={(mode) => change({ minor: mode === 'minor' })}
          />
        </Labelled>
      </div>

      <Labelled label="Tempo" of="create-tempo" end={`${written.tempo} bpm`}>
        <input
          id="create-tempo"
          type="range"
          min={40}
          max={240}
          value={written.tempo}
          aria-valuetext={`${written.tempo} beats per minute`}
          onChange={(event) => change({ tempo: Number(event.currentTarget.value) })}
        />
      </Labelled>

      <Labelled label="Length">
        <Chooser label="Length" options={LENGTHS} value={written.length} onChange={(length) => change({ length })} />
      </Labelled>

      <Labelled label="Who plays">
        <ul className="create-players">
          {PLAYERS.map(({ part, name, sounds }) => {
            const isIn = written.parts.includes(part);
            return (
              <li key={part}>
                <label>
                  <input type="checkbox" checked={isIn} onChange={() => toggle(part)} />
                  {name}
                </label>
                {sounds.length > 0 && (
                  <select
                    className="text-field"
                    aria-label={`Sound of the ${name.toLowerCase()}`}
                    disabled={!isIn}
                    value={written.sounds[part] ?? ''}
                    onChange={(event) => {
                      const { [part]: _, ...others } = written.sounds;
                      const id = event.currentTarget.value;
                      change({ sounds: id ? { ...others, [part]: id } : others });
                    }}
                  >
                    <option value="">What suits the style</option>
                    {studio.catalog.patches
                      .filter(({ category }) => sounds.includes(category))
                      .map(({ id, name: sound }) => (
                        <option key={id} value={id}>
                          {sound}
                        </option>
                      ))}
                  </select>
                )}
              </li>
            );
          })}
        </ul>
      </Labelled>
    </div>
  );
}

interface LabelledProps {
  label: string;
  /** Id of the field. Choosers have a label of their own, so for them this one is only seen. */
  of?: string;
  end?: string;
  children: ReactNode;
}

function Labelled({ label, of, end, children }: LabelledProps) {
  return (
    <div className="create-field">
      <div className="create-label">
        {of ? <label htmlFor={of}>{label}</label> : <span aria-hidden="true">{label}</span>}
        {end && <output htmlFor={of}>{end}</output>}
      </div>
      {children}
    </div>
  );
}
