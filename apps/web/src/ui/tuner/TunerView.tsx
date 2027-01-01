/**
 * The tuner, to be read over the neck from two metres away: the note, how far it is off, what to do, and below that the six
 * strings, which are the scale. On a phone each string also has a key of its own under or beside the scale, whose lines are
 * too thin there for a finger. It fills the view while `view.tuner` is on; whoever shows it only has to mount it. Closes
 * itself through the studio, and leaves Escape to `goBack`.
 */
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type RefObject } from 'react';
import { useAudio, useFrame, useJam, useLink, useStudio, useTuner, useView } from '../../core/react';
import type { MidiLink } from '../../core/studio';
import type { StringChoice, TunerReading } from '../../core/tuner';
import { Button, Lamp, lengthOf, useCanvas, useReducedMotion, type ButtonProps } from '../controls';
import { useStatus } from '../frame/useStatus';
import { sameTuning, TUNINGS } from '../guitar/tunings';
import { useIsPhone } from '../mobile/viewport';
import { drawScale, freshness, pictureKey, scaleShape, type ScaleShape } from './drawScale';
import { keepOwn } from './ownTuning';
import './tuner.css';
import { TunerSettings } from './TunerSettings';
import { readingOf, useReading } from './useReading';
import {
  asksForMicrophone,
  DifferentKeys,
  distance,
  heardFrom,
  heldString,
  inLines,
  inOne,
  instruction,
  Speaker,
  SteadyWords,
  stringWords,
  trouble,
  type Remedy,
  type Trouble,
} from './words';

export function TunerView() {
  const studio = useStudio();
  const { tuner } = studio;
  const state = useTuner();
  const link = useLink();
  const audio = useAudio();
  const jam = useJam();
  const { source, config } = state;
  const { choice } = config;
  const section = useRef<HTMLElement>(null);
  const settings = useRef<HTMLButtonElement>(null);
  const [isOpen, setOpen] = useState(false);

  // What was in tune last time may not be now, so every string has to be heard again. The same goes for
  // what was heard before it was known which string is which.
  const isSure = useStatus((status) => status.modeKnown);
  useEffect(() => tuner.forget(), [tuner, isSure]);

  // A string that is let go leads back to where one came from, and closing the tuner lets it go as well.
  const free = useRef<StringChoice>('auto');
  if (!heldString(choice)) free.current = choice;
  const hold = (string: number) => tuner.configure({ choice: string > 0 ? { string } : free.current });
  useEffect(
    () => () => {
      if (heldString(tuner.state.config.choice)) tuner.configure({ choice: free.current });
    },
    [tuner],
  );

  const tuning = useView((view) => view.input.tuning);
  useEffect(() => keepOwn(tuning), [tuning]);
  useWayBack(section);

  const hasStrings = useStatus(({ modeKnown, mode }) => modeKnown && mode !== 'single');
  const isStringless = useIsStringless(link, isSure);
  const isPlaying = useStatus((status) => status.state !== 'stopped');
  const problem = trouble(state, link, audio, { isStringless, isPlaying, mayStop: !jam || jam.granted.transport });
  const remark =
    source === 'microphone' && isPlaying ? 'Put on headphones, so that the microphone only hears your guitar.' : (state.message ?? '');
  // It then goes back to the button like after a tap on it.
  const openSettings = () => {
    settings.current!.focus();
    setOpen(true);
  };
  return (
    <section ref={section} className="tuner" aria-label="Tuner">
      <h2 className="tuner-title" tabIndex={-1}>
        Tuner
      </h2>
      <Spoken choice={choice} isSilent={problem !== null} />
      <Bar isListening={!problem} isGuitar={link.isJamstik || hasStrings} button={settings} isOpen={isOpen} onOpen={setOpen} />
      {problem ? (
        <InTheWay key={problem.title} trouble={problem} onChoose={openSettings} />
      ) : (
        <Target choice={choice} remark={remark} />
      )}
      <Strings choice={choice} onHold={hold} />
    </section>
  );
}

/** Whether what is connected has no strings: a keyboard sends everything on one channel, or plays more notes than there are open strings. */
function useIsStringless(link: MidiLink, isSure: boolean): boolean {
  const played = useMemo(() => new DifferentKeys(), [link.name, isSure]);
  return useStatus(({ modeKnown, mode, keys }) => !link.isJamstik && (modeKnown ? mode === 'single' : played.hear(keys)));
}

/** Gives the focus back to where it came from when the tuner closes, or whoever uses the keys has to begin at the top of the page. */
function useWayBack(section: RefObject<HTMLElement | null>): void {
  useLayoutEffect(() => {
    const element = section.current!;
    const before = document.activeElement;
    return () => {
      if (!element.contains(document.activeElement)) return;
      const isThere = before instanceof HTMLElement && before !== document.body && before.isConnected;
      (isThere ? before : document.querySelector<HTMLElement>('.tuner-button'))?.focus({ preventScroll: true });
    };
  }, [section]);
}

/** Who is being listened to, whether anything arrives, and what else there is to set. */
function Bar({
  isListening,
  isGuitar,
  button,
  isOpen,
  onOpen,
}: {
  isListening: boolean;
  /** It is known that what is connected has strings. Until then it goes by its name. */
  isGuitar: boolean;
  button: RefObject<HTMLButtonElement | null>;
  isOpen: boolean;
  onOpen: (isOpen: boolean) => void;
}) {
  const studio = useStudio();
  const link = useLink();
  const isPhone = useIsPhone();
  const bar = useRef<HTMLElement>(null);
  const { source, mic, input, inputs, config } = useTuner();
  const isMicrophone = source === 'microphone';
  // A phone has room for one or two words, and says which microphone it is in the settings.
  const microphone = isPhone ? undefined : inputs.find(({ id }) => id === input)?.name;
  const isThere = isMicrophone ? mic === 'listening' : link.state === 'connected';
  const name = isMicrophone ? (microphone ?? 'Microphone') : isGuitar ? 'Your guitar' : (link.name ?? 'Your controller');
  const inSentence = isMicrophone ? (microphone ?? 'the microphone') : isGuitar ? 'your guitar' : (link.name ?? 'your controller');
  const isSweetened = config.offsets.some((cents) => cents !== 0);
  const tuning = useView((view) => view.input.tuning);
  const tuningName = TUNINGS.find((preset) => sameTuning(preset.tuning, tuning))?.name ?? 'Own tuning';
  const unusual = [
    tuningName !== TUNINGS[0]!.name && tuningName,
    config.reference !== 440 && `A is ${config.reference} Hz`,
    isSweetened && 'sweetened',
    config.choice === 'chromatic' && 'any note',
  ]
    .filter(Boolean)
    .join(', ');
  // A pedal opens the tuner too. Whoever then hears nothing looks for the fault in the cable.
  const silence = isThere && !isMicrophone && (isPhone ? 'Sound off' : 'Your sound is off while you tune');
  const below = [unusual && unusual[0]!.toUpperCase() + unusual.slice(1), silence].filter(Boolean).join('. ');
  return (
    <>
      <header
        ref={bar}
        className="tuner-bar"
        // There the settings hang from the whole line, which leaves a tap on it to this one.
        onClick={(event) => isPhone && isOpen && !button.current!.contains(event.target as Node) && onOpen(false)}
      >
        <Lamp on={isListening} />
        <div>
          <p className="tuner-source">{!isThere ? 'Not listening yet' : isListening && !isPhone ? `Listening to ${inSentence}` : name}</p>
          {below && <p className="tuner-unusual">{below}</p>}
          {isListening && <Level />}
        </div>
        <Button ref={button} icon="sliders" opens aria-expanded={isOpen} onClick={() => onOpen(!isOpen)}>
          Settings
        </Button>
        {/* On a phone it is one pedal among others, and a swipe leads away from it. */}
        {!isPhone && (
          <Button icon="close" edge="end" onClick={() => studio.closeTuner()}>
            Close
          </Button>
        )}
      </header>
      {isOpen && <TunerSettings anchor={isPhone ? bar : button} onClose={() => onOpen(false)} />}
    </>
  );
}

function Level() {
  const studio = useStudio();
  const bar = useRef<HTMLElement>(null);
  useFrame(() => {
    bar.current!.style.scale = `${readingOf(studio).level.toFixed(2)} 1`;
  });
  return (
    <span className="tuner-level" aria-hidden="true">
      <i ref={bar} />
    </span>
  );
}

/** For those who listen to what others see at a glance. It stays mounted, because only what changes is read aloud. */
function Spoken({ choice, isSilent }: { choice: StringChoice; isSilent: boolean }) {
  const studio = useStudio();
  const { source } = useTuner();
  const line = useRef<HTMLParagraphElement>(null);
  const speaker = useMemo(() => new Speaker(), [isSilent]);
  useFrame((_, __, now) => {
    const reading = heardFrom(source, readingOf(studio));
    const text = isSilent ? '' : speaker.say(reading, instruction(reading, choice), now);
    if (line.current!.textContent !== text) line.current!.textContent = text;
  });
  return <p ref={line} className="tuner-title" role="status" />;
}

/** Numbers that change faster than this cannot be read. */
const NUMBER_EVERY_MS = 120;
/** Longer than any single word of advice, "Tighten" or "Loosen", for which the number stands beside it. */
const ONE_WORD = 8;

/**
 * The note to reach, as large as the window allows and in the colour of its string; at its left how far off it is, at its right
 * what to do about it. `remark` is about the microphone, and on a phone waits until nothing is heard. Before anything has been
 * heard the words stand alone, where the name of a sound does.
 */
function Target({ choice, remark }: { choice: StringChoice; remark: string }) {
  const studio = useStudio();
  const { source } = useTuner();
  const isPhone = useIsPhone();
  const isSure = useStatus((status) => status.modeKnown);
  const letter = useReading(({ note }) => note.letter);
  const accidental = useReading(({ note }) => note.accidental);
  const octave = useReading(({ note }) => note.octave);
  const string = useReading((reading) => reading.string);
  const state = useReading((reading) => heardFrom(source, reading).state);
  const steady = useRef(new SteadyWords());
  const { word, detail } = inLines(
    useReading((reading) =>
      steady.current.settle(inOne(instruction(heardFrom(source, reading), choice)), reading.string, performance.now()),
    ),
  );
  const offerMicrophone = useReading((reading) => asksForMicrophone(heardFrom(source, reading)));
  const isHeard = state !== 'waiting';
  // A chosen string shows its note before it has been heard, once it is known which string is which. The way out of the silence
  // comes before that.
  const isAwaited = heldString(choice) > 0 && (isSure || source === 'microphone') && !offerMicrophone;
  const hasNote = isHeard || isAwaited;
  const explanation = detail || (isPhone && isHeard ? '' : remark);

  const note = useRef<HTMLParagraphElement>(null);
  const cents = useRef<HTMLParagraphElement>(null);
  const hertz = useRef<HTMLSpanElement>(null);
  const writtenAt = useRef(0);
  useFrame((_, __, now) => {
    const reading = readingOf(studio);
    if (note.current) note.current.style.opacity = isHeard ? freshness(reading.age).toFixed(2) : '';
    if (!cents.current || now - writtenAt.current < NUMBER_EVERY_MS) return;
    writtenAt.current = now;
    const { number, unit } = distance(reading.cents, reading.source);
    cents.current.firstElementChild!.textContent = number;
    cents.current.lastElementChild!.textContent = unit;
    hertz.current!.textContent = `${string > 0 ? ', ' : ''}${reading.hz.toFixed(1)} Hz`;
  });
  return (
    <div
      className="tuner-target"
      data-state={state}
      data-long={word.length > ONE_WORD || undefined}
      style={{ '--letters': word.length } as CSSProperties}
    >
      {hasNote && (
        <p
          ref={note}
          className="tuner-note"
          role="img"
          style={string > 0 ? ({ '--ink': `var(--string-${string})` } as CSSProperties) : undefined}
          aria-label={`${letter}${accidental}${octave}`}
        >
          <b>{letter}</b>
          <i>{accidental}</i>
          <sub>{octave}</sub>
        </p>
      )}
      {isHeard && (
        <p ref={cents} className="tuner-cents">
          <b />
          <span />
        </p>
      )}
      <div
        className="tuner-instruction"
        data-beside-note={hasNote || undefined}
        data-explained={explanation !== '' || undefined}
        data-with-button={offerMicrophone || undefined}
      >
        {word && <p>{word}</p>}
        <div className="tuner-why">
          {hasNote && (
            <small className="tuner-string">
              {string > 0 && `String ${string}`}
              {isHeard && <span ref={hertz} />}
            </small>
          )}
          {explanation && <small data-alone={!word || undefined}>{explanation}</small>}
          {offerMicrophone && <Answer onClick={() => studio.openTuner('microphone')}>{REMEDIES.useMicrophone}</Answer>}
        </div>
      </div>
    </div>
  );
}

const REMEDIES: Record<Remedy, string> = {
  start: 'Try again',
  listenAgain: 'Try again',
  useMicrophone: 'Use a microphone',
  anyNote: 'Use a microphone',
  chooseMicrophone: 'Choose another microphone',
  useGuitar: 'Use a MIDI guitar',
  allowGuitar: 'Allow MIDI controller',
  stopSong: 'Stop the song',
};

/** Shown where the note would be. */
function InTheWay({ trouble: { title, text, remedies, late }, onChoose }: { trouble: Trouble; onChoose: () => void }) {
  const studio = useStudio();
  const run: Record<Remedy, () => void> = {
    start: () => void studio.start(),
    allowGuitar: () => void studio.start(),
    listenAgain: () => studio.openTuner('microphone'),
    useMicrophone: () => studio.openTuner('microphone'),
    anyNote: () => {
      studio.tuner.configure({ choice: 'chromatic' });
      studio.openTuner('microphone');
    },
    chooseMicrophone: onChoose,
    useGuitar: () => studio.openTuner('guitar'),
    stopSong: () => studio.dispatch({ type: 'playStop' }),
  };
  return (
    <div className="tuner-target">
      <div className="tuner-trouble" data-late={late || undefined} role="alert">
        <h3>{title}</h3>
        {text && <p>{text}</p>}
        {remedies.length > 0 && (
          <div>
            {remedies.map((remedy) => (
              <Answer key={remedy} variant={remedy === remedies[0] ? 'answer' : 'second'} onClick={run[remedy]}>
                {REMEDIES[remedy]}
              </Answer>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}

/** It goes away together with its question. Whoever pressed it with a key goes on from the heading. */
function Answer(props: Omit<ButtonProps, 'ref' | 'size'>) {
  const button = useRef<HTMLButtonElement>(null);
  useLayoutEffect(() => {
    const element = button.current!;
    const heading = element.closest('.tuner')?.querySelector<HTMLElement>('h2');
    return () => {
      if (element === document.activeElement) heading?.focus({ preventScroll: true });
    };
  }, []);
  return <Button ref={button} size="large" variant="answer" {...props} />;
}

/** As on the neck: the high e at the top. */
const FROM_THE_TOP = [1, 2, 3, 4, 5, 6] as const;
/** The keys of a phone, from the low E to the high e, as a guitar is tuned and as the strings of one that stands upright. */
const FROM_THE_LEFT = [6, 5, 4, 3, 2, 1] as const;

/** The whole guitar at a glance, and the scale. A tap holds one string, another lets the tuner choose again. `onHold(0)` lets go. */
function Strings({ choice, onHold }: { choice: StringChoice; onHold: (string: number) => void }) {
  const studio = useStudio();
  const isPhone = useIsPhone();
  const calm = useReducedMotion();
  const held = heldString(choice);
  const anyNote = choice === 'chromatic';
  const shape = useRef<ScaleShape | null>(null);
  const drawn = useRef('');
  const { ref, size } = useCanvas(() => {
    const canvas = ref.current!;
    shape.current = scaleShape(size.current, {
      nut: lengthOf(canvas, '--nut'),
      letters: lengthOf(canvas, '--edge') + 2,
      margin: lengthOf(canvas, '--margin'),
      words: lengthOf(canvas, '--words'),
      size: lengthOf(canvas, '--size-words'),
    });
    drawn.current = '';
  });
  useFrame(() => {
    if (!shape.current || !ref.current) return;
    const picture = { reading: readingOf(studio), held, anyNote, calm };
    const key = pictureKey(picture);
    if (key === drawn.current) return;
    drawn.current = key;
    drawScale(ref.current.getContext('2d')!, shape.current, picture);
  });
  return (
    <>
      <div className="tuner-strings">
        <div className="tuner-keys" role="group" aria-label="Strings. Tap one to hold it.">
          {(isPhone ? FROM_THE_LEFT : FROM_THE_TOP).map((string) => (
            <StringButton key={string} string={string} held={held === string} onHold={() => onHold(held === string ? 0 : string)} />
          ))}
        </div>
        <canvas ref={ref} aria-hidden="true" />
      </div>
      <p className="tuner-foot">{footWords(held, anyNote)}</p>
    </>
  );
}

const footWords = (held: number, anyNote: boolean): string => {
  if (held) return `String ${held} is held. Tap it again to let go.`;
  return anyNote ? 'Any note counts. Tap a string to hold it.' : 'Tap a string to hold it.';
};

/** One line of the scale to tap, whose letter is drawn on the canvas over it. On a phone it is a key with the letter on it. */
function StringButton({ string, held, onHold }: { string: number; held: boolean; onHold: () => void }) {
  const of = (reading: TunerReading) => reading.strings[string - 1]!;
  const letter = useReading((reading) => of(reading).note.letter);
  const accidental = useReading((reading) => of(reading).note.accidental);
  const octave = useReading((reading) => of(reading).note.octave);
  const words = useReading((reading) => stringWords(of(reading)));
  return (
    <button
      type="button"
      aria-pressed={held}
      aria-label={`String ${string}, ${letter}${accidental}${octave}, ${words}`}
      style={{ '--ink': `var(--string-${string})` } as CSSProperties}
      onClick={onHold}
    >
      <b>
        {letter}
        {accidental && <i>{accidental}</i>}
      </b>
      <sub>{octave}</sub>
    </button>
  );
}
