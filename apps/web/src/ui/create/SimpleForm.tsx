import type { RefObject } from 'react';
import { useStudio } from '../../core/react';
import { Button, Icon, isKeyboardUser } from '../controls';
import { bringBack, dropChoices, earlier, inWords, isAny, takeIdea } from './choices';
import { description, EXAMPLE, IDEAS, IDEAS_SHOWN, ideasFrom } from './state';
import { useWish } from './useWish';

const LONGEST = 400;
/** From here on the field counts. */
const NEARLY = 350;

interface FieldProps {
  field: RefObject<HTMLTextAreaElement | null>;
}

/** One field. Under it stands what Roadie makes of the words, so that nobody has to guess what counts. */
export function SimpleForm({ field }: FieldProps) {
  const studio = useStudio();
  const { choices, told, words, wish } = useWish();
  const before = earlier.use();
  const hasChoices = isAny(choices);
  const isEmpty = words.trim() === '';
  // The button that was pressed goes, so the keyboard goes on in the field.
  const handOn = () => isKeyboardUser() && field.current?.focus();
  return (
    <div className="create-wish">
      <div className="create-line">
        <label htmlFor="create-words">Describe your song</label>
        {before && (before.words !== undefined || !hasChoices) && (
          <Button icon="undo" onClick={() => (bringBack(), handOn())}>
            {before.words?.trim() ? 'Put my words back' : 'Put my choices back'}
          </Button>
        )}
      </div>
      <textarea
        ref={field}
        id="create-words"
        className="text-field create-words"
        rows={4}
        maxLength={LONGEST}
        placeholder={hasChoices ? 'What you chose in Advanced is enough. Words can add to it.' : EXAMPLE}
        aria-describedby="create-heard"
        value={words}
        onChange={(event) => description.set(event.currentTarget.value)}
        onKeyDown={(event) => {
          if (event.key.toLowerCase() !== 'z' || !(event.ctrlKey || event.metaKey) || event.shiftKey) return;
          // The browser takes back what was typed, but an idea was not.
          if (before?.words === undefined || !IDEAS.includes(words)) return;
          event.preventDefault();
          bringBack();
        }}
      />
      <div id="create-heard" className="create-heard" aria-live="polite">
        {told && told.heard.length > 0 && <Said title="Understood" words={told.heard} />}
        {told && told.heard.length + told.missing.length === 0 && (
          <p>
            {isEmpty
              ? 'Name a style, a mood, an instrument, a key or a tempo.'
              : 'None of these words tell Roadie anything yet. Try a style such as jazz, or an instrument.'}
          </p>
        )}
        {told?.missing.map((sentence) => (
          <p key={sentence} className="create-missing">
            <Icon name="warning" size={20} />
            {sentence}
          </p>
        ))}
        {words.length >= LONGEST && <p>That is as much as Roadie reads: {LONGEST} letters. Anything after them is left out.</p>}
      </div>
      {words.length >= NEARLY && words.length < LONGEST && (
        <p className="create-count">
          {words.length} of {LONGEST} letters
        </p>
      )}
      {/* Their fields are out of sight here, and they count all the same. */}
      {hasChoices && wish && (
        <div className="create-chosen">
          <Said title="Chosen in Advanced" words={inWords(choices, wish, studio.styles(), studio.catalog.patches)} />
          <Button icon="reset" onClick={() => (dropChoices(), handOn())}>
            Drop my choices
          </Button>
        </div>
      )}
    </div>
  );
}

function Said({ title, words }: { title: string; words: readonly string[] }) {
  return (
    <div className="create-said">
      <span>{title}</span>
      <ul>
        {words.map((word) => (
          <li key={word}>{word}</li>
        ))}
      </ul>
    </div>
  );
}

/** A few at a time, so that they are read. */
export function Ideas({ field }: FieldProps) {
  const words = description.use();
  const from = ideasFrom.use();
  const take = (idea: string) => {
    takeIdea(idea);
    // On a phone the field may have left the window at the top. It has changed, and over it stands the way back.
    field.current?.parentElement?.scrollIntoView({ block: 'nearest' });
  };
  return (
    <section>
      <div className="create-line">
        <h2 id="create-ideas">Or start from an idea</h2>
        <Button icon="right" onClick={() => ideasFrom.set((from + IDEAS_SHOWN) % IDEAS.length)}>
          Other ideas
        </Button>
      </div>
      <ul className="create-ideas" aria-labelledby="create-ideas">
        {IDEAS.slice(from, from + IDEAS_SHOWN).map((idea) => (
          <li key={idea}>
            <button type="button" aria-pressed={idea === words} onClick={() => take(idea)}>
              {idea}
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}
