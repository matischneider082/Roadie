import { useEffect, useRef, useState, type KeyboardEvent } from 'react';
import type { Brief } from '../../core/compose';
import { useStudio, useView } from '../../core/react';
import type { SavedSong } from '../../core/studio';
import { Chooser, Icon, isKeyboardUser } from '../controls';
import { useStatus } from '../frame/useStatus';
import { AdvancedForm } from './AdvancedForm';
import { chosen, isAny, tell, wishOf, type Choices } from './choices';
import { CloseQuestion } from './CloseQuestion';
import './create.css';
import { CreateNote } from './CreateNote';
import { Ideas, SimpleForm } from './SimpleForm';
import { Deeds, SongList } from './SongList';
import { createMode, description, EXAMPLE, lastMade, losesWork, nextTake, trackToPlay } from './state';

const MODES = [
  { value: 'simple', label: 'Simple' },
  { value: 'advanced', label: 'Advanced' },
] as const;

const NOT_SAVED =
  'The open song could not be saved in this browser, so no other one was opened. Under Songs and files you can save it as a file, or delete songs to make room.';
const CHANGED = 'Your song changed at that very moment, so it stays open. Try again.';

/** Where something was tapped: the button of the form, the card of the open song, or the id of another one. */
type Place = 'form' | 'card' | (string & {});
/** Another song waits for an answer, because the open one has undo steps to lose. */
interface Question {
  at: Place;
  yes: string;
  go: () => Promise<void>;
  open: string;
}
/** What came of a tap. It speaks of one song and one wish, and is over with them. */
interface News {
  at: Place;
  text: string;
  open: string;
  words: string;
  choices: Choices;
}

/**
 * Write a song from a few words, or from fields for everything the words can mean. What comes out are real tracks,
 * so the rest of the app can do with them what it always does. The forms are at the left, the songs at the right.
 */
export function CreateView() {
  const studio = useStudio();
  const mode = createMode.use();
  const words = description.use();
  const choices = chosen.use();
  const made = lastMade.use();
  const isTaking = useIsTaking();
  // Another song is another project.
  useView((view) => view.project);
  const open = studio.currentSong;

  const [asked, setAsked] = useState<Question | null>(null);
  const [news, setNews] = useState<News | null>(null);
  const question = asked?.open === open && !isTaking ? asked : null;
  const isNew = news?.open === open && news.words === words && news.choices === choices && !question && !isTaking;
  const current = isNew ? news : null;
  const isAsked = question?.at === 'form';
  // What can be done with the song stays while a take follows it, and the keyboard on it.
  const isFollowed = made !== null && made.song === null;
  const wish = made && (isFollowed || made.song === open) ? made.brief : null;

  const form = useRef<HTMLFormElement>(null);
  const field = useRef<HTMLTextAreaElement>(null);
  const finish = useRef<HTMLDivElement>(null);
  const create = useRef<HTMLButtonElement>(null);
  /** What was tapped, or the field the keys were pressed in, for the keyboard to go on from. */
  const tapped = useRef<HTMLElement | null>(null);
  const isBusy = useRef(false);

  // Whoever comes with the keyboard goes on in the form. A finger would only get the keys of the phone in the way.
  useEffect(() => {
    if (isKeyboardUser() && document.activeElement === document.body) form.current?.querySelector<HTMLElement>('textarea, input')?.focus();
  }, []);
  useEffect(() => {
    if (question || !tapped.current) return;
    // The deeds under the button make way for the question.
    (tapped.current.isConnected ? tapped.current : create.current)?.focus();
    tapped.current = null;
  }, [question]);
  // What is over does not come back with the song or the words it was about.
  useEffect(() => {
    if (!question) setAsked(null);
    if (!current) setNews(null);
  }, [asked, question, news, current]);
  const answer = isAsked || current?.at === 'form' ? (question ?? current) : null;
  useEffect(() => {
    if (answer) finish.current?.scrollIntoView({ block: 'nearest' });
  }, [answer]);

  const say = (at: Place, text: string) =>
    setNews({ at, text, open: studio.currentSong, words: description.get(), choices: chosen.get() });
  /** One at a time, however often somebody taps. The song that is open is saved first. */
  const run = async (at: Place, go: () => Promise<boolean>) => {
    if (isBusy.current) return;
    isBusy.current = true;
    const before = studio.view;
    try {
      if (await go()) return;
      const { revision, notice } = studio.view;
      // The studio itself says what is wrong with the other song. That this one was not saved explains nothing yet.
      const isTold = studio.view !== before && notice && !notice.includes('could not be saved');
      say(at, isTold ? notice : revision === before.revision ? NOT_SAVED : CHANGED);
    } finally {
      isBusy.current = false;
    }
  };
  const ask = (at: Place, yes: string, from: HTMLElement | null, go: () => Promise<boolean>) => {
    if (isBusy.current || isTaking) return;
    setNews(null);
    if (!losesWork(studio.view)) return void run(at, go);
    tapped.current = from;
    setAsked({ at, yes, open: studio.currentSong, go: () => run(at, go) });
  };

  const make = async (at: Place, brief: Brief) => {
    const before = lastMade.get();
    if (before?.song === studio.currentSong) lastMade.set({ ...before, song: null });
    if (!(await studio.create(brief))) {
      lastMade.set(before);
      return false;
    }
    const { project } = studio.view;
    const { name, tempo, tracks } = project;
    lastMade.set({ song: studio.currentSong, brief: { ...brief, name } });
    say(at, `${name} is ready: ${tracks.length} ${tracks.length === 1 ? 'track' : 'tracks'} at ${tempo} bpm.`);
    const track = trackToPlay(project);
    if (track !== undefined) studio.dispatch({ type: 'armTrack', track });
    // The tap on Create allows sound, so the song starts by itself.
    studio.dispatch({ type: 'playStop' });
    return true;
  };
  const submit = (from: HTMLElement | null) => {
    // An empty field makes what it shows.
    const isExample = mode === 'simple' && words.trim() === '' && !isAny(choices);
    const told = tell(studio, isExample ? EXAMPLE : words);
    if (!told) return;
    ask('form', 'Create anyway', from, () => {
      if (isExample) description.set(EXAMPLE);
      return make('form', wishOf(told, choices));
    });
  };
  /** Other notes from the same wish, if the open song was written here. */
  const another = (at: Place) =>
    wish ? (from: HTMLElement) => ask(at, 'Create anyway', from, () => make(at, nextTake(wish))) : undefined;
  const openSaved = (song: SavedSong, from: HTMLElement) =>
    ask(song.id, 'Open anyway', from, async () => {
      if (!(await studio.openSaved(song.id))) return false;
      studio.dispatch({ type: 'playStop' });
      return true;
    });

  const theQuestion = question && (
    <CloseQuestion
      key={question.at}
      yes={question.yes}
      isFilled={isAsked}
      onAnswer={(isYes) => {
        setAsked(null);
        if (isYes) void question.go();
      }}
    />
  );
  const line = isTaking ? 'Stop recording first. Creating opens a new song.' : current?.at === 'form' ? current.text : '';
  return (
    <div className="create" data-form={mode}>
      <section className="create-main scrolls" aria-labelledby="create-title">
        <form
          ref={form}
          onSubmit={(event) => {
            event.preventDefault();
            submit(create.current);
          }}
          onKeyDown={(event) => {
            if (!isSending(event)) return;
            event.preventDefault();
            submit(event.target as HTMLElement);
          }}
        >
          <header className="create-head">
            <h1 id="create-title">Create</h1>
            <Chooser label="Form" options={MODES} value={mode} onChange={createMode.set} />
          </header>
          {mode === 'simple' ? <SimpleForm field={field} /> : <AdvancedForm />}
          {/* The answer to a tap stands beside the button: a question, what was made, or why nothing was. */}
          <div ref={finish} className="create-finish">
            <button
              ref={create}
              type="submit"
              className="create-go"
              disabled={isTaking || isAsked}
              aria-keyshortcuts="Control+Enter Meta+Enter"
            >
              <Icon name="sparkle" />
              Create
              <kbd aria-hidden="true">{/Mac/.test(navigator.platform) ? '⌘ Enter' : 'Ctrl + Enter'}</kbd>
            </button>
            {isAsked && theQuestion}
            <p className="create-news" role="status">
              {line}
            </p>
            {mode === 'simple' && !isAsked && !line && <CreateNote />}
            {wish && !isAsked && (mode === 'simple' || line || isFollowed) && <Deeds isOff={isTaking} onAnother={another('form')} />}
          </div>
          {mode === 'simple' && <Ideas field={field} />}
        </form>
      </section>
      <SongList
        isOff={isTaking}
        questionAt={question?.at}
        question={theQuestion}
        news={current}
        onAnother={another('card')}
        onOpen={openSaved}
      />
    </div>
  );
}

/** Ctrl and Enter, or the Mac's key for it, from any field. */
const isSending = ({ key, ctrlKey, metaKey }: KeyboardEvent) => key === 'Enter' && (ctrlKey || metaKey);

/** A take is counted in, waited for or recorded. Another song would end it, so none can be opened. */
function useIsTaking(): boolean {
  const isRecording = useView((view) => view.recording !== null);
  const isComing = useStatus(({ state }) => state === 'countIn' || state === 'waiting' || state === 'recording');
  return isRecording || isComing;
}
