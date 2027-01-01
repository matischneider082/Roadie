/**
 * Undo belongs to the whole song, and a guest mostly has none. So before something of theirs is gone for good they are
 * asked. Whoever can take it back themselves is not.
 */
import { useEffect, useMemo } from 'react';
import { useJam } from '../../core/react';
import type { Studio } from '../../core/studio';
import { Button, Popover, type Anchor } from '../controls';
import { hostName } from '../jam/peopleWords';
import { createStore } from '../store';
import type { Cell } from './ActionBar';
import { deleteRegions, duplicateRegions, endOf, whatGoes, type Place } from './commands';

interface Question {
  /** What is lost. */
  words: string;
  isMany?: boolean;
  deed: string;
  /** The place at the foot that it stands beside. */
  at: Cell;
  go: () => void;
}

const asked = createStore<Question | null>(null);

function beforeLoss(studio: Studio, question: Question): void {
  if (!studio.jam || studio.jam.granted.song) question.go();
  else asked.set(question);
}

export function askToDelete(studio: Studio, places: readonly Place[]): void {
  const [first, ...others] = places;
  if (!first) return;
  const isMany = others.length > 0;
  const words = `Delete ${isMany ? `${places.length} blocks` : first.region.name}?`;
  beforeLoss(studio, { words, isMany, deed: 'Delete', at: 'delete', go: () => deleteRegions(studio, places) });
}

/** One note is soon written again. */
export function askToDeleteNotes(studio: Studio, count: number, go: () => void): void {
  if (count < 2) go();
  else beforeLoss(studio, { words: `Delete ${count} notes?`, isMany: true, deed: 'Delete', at: 'delete', go });
}

/** The copy of a block takes the place of whatever follows it. */
export function askToDuplicate(studio: Studio, places: readonly Place[], onMade?: () => void): void {
  const { tracks } = studio.view.project;
  const landings = places.map(({ track, region }) => ({ row: tracks.indexOf(track), start: endOf(region), len: region.len }));
  const goes = places.length === 1 ? whatGoes(tracks, landings, new Set()) : '';
  const go = () => {
    duplicateRegions(studio, places);
    onMade?.();
  };
  if (goes) beforeLoss(studio, { words: `The copy ${goes}.`, deed: 'Duplicate', at: 'duplicate', go });
  else go();
}

export function LastQuestion() {
  const jam = useJam();
  const question = asked.use();
  useEffect(() => () => asked.set(null), []);
  const anchor = useMemo<Anchor>(() => {
    const foot = document.querySelector<HTMLElement>('.arrange-bar');
    return { current: foot?.querySelector<HTMLElement>(`.action[style*='${question?.at}']`) ?? foot };
  }, [question]);
  if (!jam || !question) return null;
  const { words, isMany, deed, go } = question;
  const close = () => asked.set(null);
  return (
    <Popover anchor={anchor} label={deed} className="leave-question" onClose={close}>
      <p>
        {words} Only {hostName(jam)} can bring {isMany ? 'them' : 'it'} back.
      </p>
      <div>
        <Button variant="second" onClick={close}>
          Cancel
        </Button>
        <Button
          variant="answer"
          onClick={() => {
            close();
            go();
          }}
        >
          {deed}
        </Button>
      </div>
    </Popover>
  );
}
