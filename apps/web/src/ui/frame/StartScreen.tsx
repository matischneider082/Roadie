import { useEffect, useEffectEvent, useLayoutEffect, useRef, useState, useSyncExternalStore, type CSSProperties, type ReactNode } from 'react';
import { fetchProject, forgetProjectLink, isWholeLink, NoProject, type NoProjectReason } from '../../core/projectLink';
import { useAudio, useJam, useLink, useStudio, useView } from '../../core/react';
import { AT_REST, Button, GAUGES } from '../controls';
import { WHAT_IT_IS } from '../jam/links';

const STRINGS = [1, 2, 3, 4, 5, 6];
/** As a rule the sound runs, and a song is here, well before. */
const USUAL_MS = 3000;
const SLOW = 'This takes longer than usual';
const ALLOW = 'If the browser asks about MIDI devices, choose Allow. That lets Roadie hear your keyboard or guitar.';

/** On the neck string 1 lies on top. */
const lying = (string: number) =>
  ({ '--at': string - 1, stroke: AT_REST[string], strokeWidth: GAUGES[string] }) as CSSProperties;

/** The six strings at rest, where the neck will be. */
export const RestingStrings = () => (
  <svg className="start-strings" aria-hidden="true">
    {STRINGS.map((string) => (
      <line key={string} x2="100%" style={lying(string)} />
    ))}
  </svg>
);

type Answer = [words: string, give: () => void];

/** Something to decide first. */
interface Question {
  /** Names its heading, `held-title` for example, which the checks of song safety look for. */
  about: 'copy' | 'held' | 'sound';
  title: string;
  text: ReactNode;
  isTrouble?: boolean;
  /** On the left. */
  out?: Answer;
  /** On the right and filled: what Roadie suggests. */
  main?: Answer;
  /** Which of them changes nothing. It has the focus, and Escape gives it. */
  harmless: 'out' | 'main';
  /** What Escape does instead, because no browser takes that key for the tap that sound needs. */
  escape?: () => void;
}

/** What became of the song from a link; `refused` is what the studio said about it. */
type Copy = 'ask' | 'opening' | NoProjectReason | { refused: string };

/** In the studio a refusal also says that the open song is safe. Here none is open yet. */
const refusal = (notice: string | null) => (notice ?? 'Roadie could not read it.').replace(' Your current song is unchanged.', '');

/**
 * Browsers allow sound only after a tap, so the first thing on the screen is one big button. Words and strings are
 * where the sound's name and the neck will be, so that starting only brings in the rest.
 */
export function StartScreen({ onDone, projectLink = null }: { onDone: () => void; projectLink?: string | null }) {
  const studio = useStudio();
  const audio = useAudio();
  const link = useLink();
  const jam = useJam();
  const song = useView((view) => view.project.name);
  const isEmpty = useView((view) => view.project.tracks.every((track) => track.regions.length === 0));
  const [plucked, setPlucked] = useState(false);
  /** The page did not survive the last song. Asked once: whatever is chosen is a tap too. */
  const held = useSyncExternalStore(studio.subscribe, () => studio.heldBack);

  const start = async () => {
    setPlucked(true);
    await studio.start();
    setPlucked(false);
    if (studio.audio.state !== 'failed') onDone();
  };
  const openAnyway = async (id: string) => {
    await studio.openSaved(id);
    // It is gone, or the core would not open it. The notice says so.
    if (studio.heldBack) studio.dropHeldBack();
    await start();
  };

  const [copy, setCopy] = useState<Copy | null>(() => {
    if (projectLink === null) return null;
    return isWholeLink(projectLink) ? 'ask' : 'incomplete';
  });
  /** The try that counts. */
  const trying = useRef<AbortController | null>(null);
  /** The link gives it once, so it is kept when the player changes their mind on the way. */
  const file = useRef<File | null>(null);
  const openCopy = async () => {
    if (projectLink === null) return;
    const mine = (trying.current = new AbortController());
    setCopy('opening');
    // The sound first, while the tap counts for it.
    const sound = studio.start();
    try {
      file.current ??= await fetchProject(projectLink, mine.signal);
      await sound;
    } catch (error) {
      if (trying.current === mine) setCopy(error instanceof NoProject ? error.why : 'unreached');
      return;
    }
    if (trying.current !== mine) return;
    // The link works once, so the copy in this browser is the only one.
    const isOpen = await studio.openFile(file.current, false);
    forgetProjectLink();
    if (!isOpen) return setCopy({ refused: refusal(studio.view.notice) });
    if (studio.heldBack) studio.dropHeldBack();
    setCopy(null);
    if (studio.audio.state !== 'failed') onDone();
  };
  const cancel = () => {
    trying.current?.abort();
    trying.current = null;
    setCopy('ask');
  };
  const goOn = () => {
    forgetProjectLink();
    setCopy(null);
  };

  const isBusy = plucked || copy === 'opening';
  const [isSlow, setSlow] = useState(false);
  useEffect(() => {
    if (!isBusy) return;
    const timer = setTimeout(() => setSlow(true), USUAL_MS);
    return () => {
      clearTimeout(timer);
      setSlow(false);
    };
  }, [isBusy]);

  const aboutTheLink = (stage: Copy): Omit<Question, 'about'> => {
    switch (stage) {
      case 'ask':
        return {
          title: 'Open the song from this link?',
          text: 'Roadie saves a copy in this browser. What you change here leaves the original as it is.',
          out: ['Not now', goOn],
          main: ['Open a copy', () => void openCopy()],
          harmless: 'out',
        };
      case 'opening':
        return {
          title: 'Opening the song',
          text: isSlow ? `${SLOW}.` : link.state === 'askPermission' ? ALLOW : 'Roadie saves a copy in this browser.',
          out: ['Cancel', cancel],
          harmless: 'out',
        };
      case 'unreached':
        return {
          title: 'The song could not be loaded',
          text: 'Check your connection, then try again.',
          isTrouble: true,
          out: ['Go on without it', goOn],
          main: ['Try again', () => void openCopy()],
          harmless: 'out',
        };
      case 'gone':
        return {
          title: 'This link no longer works',
          text: 'A link opens a song once, within 15 minutes, and only until the song is changed. Ask for a new one where you got it.',
          isTrouble: true,
          main: ['Go on to Roadie', goOn],
          harmless: 'main',
        };
      case 'incomplete':
        return {
          title: 'This link is not complete',
          text: 'A part of it got lost on the way. Copy the whole link and open it again.',
          isTrouble: true,
          main: ['Go on to Roadie', goOn],
          harmless: 'main',
        };
      default:
        return {
          title: 'This song could not be opened',
          text: `${stage.refused} Ask for a new link where you got it.`,
          isTrouble: true,
          main: ['Go on to Roadie', goOn],
          harmless: 'main',
        };
    }
  };
  const question = (): Question | null => {
    if (copy) return { about: 'copy', ...aboutTheLink(copy) };
    if (held && !plucked) {
      return {
        about: 'held',
        title: 'Your last song stayed closed',
        text: (
          <>
            The app stopped working while it opened <b>{held.name}</b>. The song is safe. You find it under Your songs: tap
            the name of the song at the top left.
          </>
        ),
        isTrouble: true,
        out: ['Open it anyway', () => void openAnyway(held.id)],
        main: [
          'Start empty',
          () => {
            studio.dropHeldBack();
            void start();
          },
        ],
        harmless: 'main',
        escape: () => studio.dropHeldBack(),
      };
    }
    if (audio.state !== 'failed') return null;
    const goSilent: Answer = ['Carry on without sound', onDone];
    return {
      about: 'sound',
      title: 'There is no sound',
      text: audio.message,
      isTrouble: true,
      ...(audio.isFinal
        ? { main: goSilent, harmless: 'main' }
        : { out: goSilent, main: ['Try again', () => void start()], harmless: 'out' }),
    };
  };
  const asked = question();

  const onEscape = useEffectEvent(() => {
    if (asked) (asked.escape ?? asked[asked.harmless]![1])();
  });
  // This screen comes first: nothing behind it hears a key, and Enter is the tap it asks for. That ends in the very
  // moment in which the screen is gone. A plain effect ends later, and the next key would be lost.
  useLayoutEffect(() => {
    const keep = (event: KeyboardEvent) => {
      // It goes on, because the ring around what has the focus follows it.
      if (event.key === 'Tab') return;
      event.stopImmediatePropagation();
      // One press is one answer, however long it lasts.
      if (event.repeat) event.preventDefault();
      else if (event.key === 'Escape' && event.type === 'keydown') onEscape();
    };
    const both = ['keydown', 'keyup'] as const;
    both.forEach((type) => window.addEventListener(type, keep, { capture: true }));
    return () => both.forEach((type) => window.removeEventListener(type, keep, { capture: true }));
  }, []);

  const hint = link.state === 'askPermission' ? ALLOW : (link.state === 'denied' || link.state === 'unsupported') && link.message;
  const isNew = !jam && isEmpty && song === 'Untitled';
  const whose = jam ? `You are back in ${jam.host ?? 'the host'}'s song` : song === 'Untitled' ? <b>Roadie</b> : song;
  return (
    <div className="start-screen" data-plucked={isBusy || undefined}>
      <RestingStrings />
      {asked ? (
        <div
          key={asked.title}
          className="start-text"
          role={asked.isTrouble ? 'alertdialog' : 'dialog'}
          aria-modal="true"
          aria-labelledby={`${asked.about}-title`}
          aria-describedby={`${asked.about}-text`}
        >
          <h1 id={`${asked.about}-title`}>{asked.title}</h1>
          <p id={`${asked.about}-text`}>{asked.text}</p>
          <div className="start-actions">
            {asked.out && (
              <Button size="large" variant="second" autoFocus={asked.harmless === 'out'} onClick={asked.out[1]}>
                {asked.out[0]}
              </Button>
            )}
            {asked.main && (
              <Button size="large" variant="answer" autoFocus={asked.harmless === 'main'} onClick={asked.main[1]}>
                {asked.main[0]}
              </Button>
            )}
          </div>
        </div>
      ) : (
        <button type="button" className="start-button" autoFocus aria-busy={plucked} onClick={plucked ? undefined : () => void start()}>
          <span className="start-text">
            <strong>{plucked ? 'Starting' : jam ? 'Tap to play on' : 'Tap to start'}</strong>
            <span>{isSlow ? SLOW : whose}</span>
            {isNew && <span>Play, record and mix in the browser. No instrument or account needed.</span>}
          </span>
          {hint && <span className="start-hint">{hint}</span>}
        </button>
      )}
      {!asked && isNew && (
        <a className="button deed start-guide" href={WHAT_IT_IS} target="_blank" rel="noopener noreferrer">
          What is Roadie?
        </a>
      )}
      {/* Read aloud: a button that changes its words is not. */}
      <p className="start-news" role="status">
        {isSlow ? SLOW : plucked && 'Starting'}
      </p>
    </div>
  );
}
