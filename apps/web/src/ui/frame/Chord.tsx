import { useRef } from 'react';
import { keyName } from '../../core/music';
import { useFrame, useStudio } from '../../core/react';
import { heldKeys } from '../../core/status';

/** Milliseconds that it can still be read after the fingers have lifted. */
const STAYS_MS = 2500;

const pitchOf = (key: number): string => keyName(key).replace(/-?\d+$/, '');

/** The notes of a chord from the lowest up, each once. */
export const notesOf = (keys: readonly number[]): string =>
  [...new Set([...keys].sort((a, b) => a - b).map(pitchOf))].join(', ');

interface ChordProps {
  /** With the notes it is made of beside it. */
  withNotes?: boolean;
}

/** The chord under the fingers, in the weight that is kept for what sounds. It stands once on a screen. */
export function Chord({ withNotes }: ChordProps) {
  const studio = useStudio();
  const box = useRef<HTMLParagraphElement>(null);
  const shown = useRef({ name: '', notes: '', until: 0, held: false, tuner: false, keys: [-1, 0, 0, 0] });
  useFrame((status, _, now) => {
    const { current } = shown;
    const element = box.current!;
    const tuner = !!studio.view.tuner;
    const before = current.keys;
    const next = status.keys;
    if (tuner === current.tuner && before[0] === next[0] && before[1] === next[1] &&
        before[2] === next[2] && before[3] === next[3]) {
      if (current.held) current.until = now + STAYS_MS;
      if (!current.name || now <= current.until) return;
    }
    current.tuner = tuner;
    for (let i = 0; i < 4; i++) before[i] = next[i]!;
    const keys = heldKeys(status);
    // Strings plucked one after the other while tuning are no chord.
    const name = studio.view.tuner ? '' : (studio.chordName(keys) ?? '');
    const notes = name && withNotes ? notesOf(keys) : '';
    const write = (nextName: string, nextNotes: string) => {
      if (nextName !== current.name) element.firstElementChild!.textContent = current.name = nextName;
      if (nextNotes !== current.notes) element.lastElementChild!.textContent = current.notes = nextNotes;
    };
    if (name) {
      write(name, notes);
      current.until = now + STAYS_MS;
    } else if (current.name && now > current.until) write('', '');
    current.held = name !== '';
    element.toggleAttribute('data-held', current.held);
  });
  return (
    <p ref={box} className="chord" aria-label="Chord">
      <b />
      <small />
    </p>
  );
}
