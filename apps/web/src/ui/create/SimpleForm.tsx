import { useMemo } from 'react';
import { useStudio } from '../../core/react';
import { Icon } from '../controls';
import { describe, description, IDEAS } from './state';

const LONGEST = 400;

/** One field. Under it stands what Roadie makes of the words, so that nobody has to guess what counts. */
export function SimpleForm({ onSubmit }: { onSubmit: () => void }) {
  const studio = useStudio();
  const words = description.use();
  const told = useMemo(() => studio.understand(words), [studio, words]);
  const isEmpty = words.trim() === '';
  return (
    <>
      <label className="create-label" htmlFor="create-words">
        Describe your song
      </label>
      <textarea
        id="create-words"
        className="text-field create-words"
        rows={4}
        maxLength={LONGEST}
        placeholder="Lo-fi for a rainy night with electric piano and trumpet"
        aria-describedby="create-heard"
        value={words}
        onChange={(event) => describe(event.currentTarget.value)}
        onKeyDown={(event) => {
          if (event.key !== 'Enter' || !(event.ctrlKey || event.metaKey)) return;
          event.preventDefault();
          onSubmit();
        }}
      />
      <div id="create-heard" className="create-heard" aria-live="polite">
        {told && told.heard.length > 0 && (
          <>
            <span>Understood</span>
            <ul>
              {told.heard.map((word) => (
                <li key={word}>{word}</li>
              ))}
            </ul>
          </>
        )}
        {told && told.heard.length === 0 && (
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
      </div>
      <h2 className="create-label" id="create-ideas">
        Or start from an idea
      </h2>
      <ul className="create-ideas" aria-labelledby="create-ideas">
        {IDEAS.map((idea) => (
          <li key={idea}>
            <button type="button" aria-pressed={idea === words} onClick={() => describe(idea)}>
              {idea}
            </button>
          </li>
        ))}
      </ul>
    </>
  );
}
