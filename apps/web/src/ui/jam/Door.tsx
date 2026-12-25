import { useId, useState, type FormEvent } from 'react';
import type { Jam } from '../../core/jam';
import { LONGEST_NAME } from '../../core/jam/visit';
import { useJam } from '../../core/react';
import { Button, Field } from '../controls';
import { RestingStrings } from '../frame/StartScreen';
import '../tokens.css';
import '../App.css';
import { Amp } from './Amp';
import './door.css';
import { doorWords, type DoorWords } from './doorWords';
import { PLAY_HERE } from './links';

/** What somebody sees who opened an invitation, until they are in, and once it is over. */
export function Door() {
  const jam = useJam();
  if (!jam) return null;
  const words = doorWords(jam);
  return (
    <main className="door">
      <RestingStrings />
      <div className="door-page">
        <Amp heat={words.heat} />
        <div role="status">
          <h1>{words.heading}</h1>
          <p>{words.text}</p>
        </div>
        <div className="door-answer">
          {jam.state === 'naming' ? <NameForm jam={jam} /> : words.action && <Way jam={jam} action={words.action} />}
        </div>
      </div>
    </main>
  );
}

/** Joining is a tap, so it starts the sound as well, and nobody has to tap twice. */
function NameForm({ jam }: { jam: Jam }) {
  const id = useId();
  const [name, setName] = useState(jam.name);
  const isEmpty = !name.trim();
  const join = (event: FormEvent) => {
    event.preventDefault();
    if (!isEmpty) jam.join(name);
  };
  return (
    <form onSubmit={join}>
      <label htmlFor={id}>Your name</label>
      <div className="door-row">
        <Field
          id={id}
          height="large"
          value={name}
          maxLength={LONGEST_NAME}
          autoComplete="nickname"
          autoCapitalize="words"
          spellCheck={false}
          enterKeyHint="go"
          autoFocus
          onChange={(event) => setName(event.currentTarget.value)}
        />
        <Button type="submit" size="large" variant="answer" disabled={isEmpty}>
          Join
        </Button>
      </div>
      {jam.sound === 'here' && <p className="door-hint">You hear everybody in this browser. Headphones are best.</p>}
    </form>
  );
}

function Way({ jam, action }: { jam: Jam; action: NonNullable<DoorWords['action']> }) {
  if (action.does === 'own') {
    return (
      <a className="button second large door-way" href={PLAY_HERE}>
        {action.label}
      </a>
    );
  }
  const act = () => {
    if (action.does === 'join') jam.join(jam.name);
    else if (action.does === 'cancel') jam.leave();
    else location.reload();
  };
  const isMain = action.does !== 'cancel';
  return (
    <Button className="door-way" size="large" variant={isMain ? 'answer' : 'second'} onClick={act}>
      {action.label}
    </Button>
  );
}
