/**
 * The tuner, to be read over the neck from two metres away: the note, how far it is off, what to do, and below that the six
 * strings, which are the scale. It fills the view while `view.tuner` is on; whoever shows it only has to mount it. Closes
 * itself through the studio.
 */
import { useEffect, useRef, useState, type CSSProperties } from 'react';
import { useAudio, useFrame, useLink, useStudio, useTuner, useView } from '../../core/react';
import type { StringChoice, TunerReading } from '../../core/tuner';
import { Button, Lamp, lengthOf, useCanvas, useReducedMotion } from '../controls';
import { useStatus } from '../frame/useStatus';
import { sameTuning, TUNINGS } from '../guitar/tunings';
import { useIsPhone } from '../mobile/viewport';
import { drawScale, freshness, pictureKey, scaleShape, type ScaleShape } from './drawScale';
import './tuner.css';
import { TunerSettings } from './TunerSettings';
import { readingOf, useReading } from './useReading';
import {
  asksForMicrophone,
  distance,
  heardFrom,
  instruction,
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
  const problem = trouble(state, link, audio);
  const isPlaying = useStatus((status) => status.state !== 'stopped');
  const remark =
    state.source === 'microphone' && isPlaying
      ? 'Stop the song, so that the microphone only hears your guitar.'
      : (state.message ?? '');

  // What was in tune last time may not be now, so every string has to be heard again. The same goes for
  // what was heard before it was known which string is which.
  const isSure = useStatus((status) => status.modeKnown);
  useEffect(() => tuner.forget(), [tuner, isSure]);
  useEffect(() => tuner.configure({ choice: 'auto' }), [tuner]);
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented) return;
      event.preventDefault();
      studio.closeTuner();
    };
    document.addEventListener('keydown', onKeyDown);
    return () => document.removeEventListener('keydown', onKeyDown);
  }, [studio]);

  return (
    <section className="tuner" aria-label="Tuner">
      <Bar listening={!problem} />
      {problem ? <InTheWay trouble={problem} /> : <Target choice={state.config.choice} remark={remark} />}
      <Strings choice={state.config.choice} />
    </section>
  );
}

/** Who is being listened to, whether anything arrives, and what else there is to set. */
function Bar({ listening }: { listening: boolean }) {
  const studio = useStudio();
  const { source, input, inputs, config } = useTuner();
  const isPhone = useIsPhone();
  const button = useRef<HTMLButtonElement>(null);
  const [isOpen, setOpen] = useState(false);
  const isGuitar = source === 'guitar';
  const microphone = inputs.find(({ id }) => id === input)?.name ?? 'the microphone';
  const heard = isGuitar ? 'your guitar' : microphone;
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
  return (
    <header className="tuner-bar">
      <Lamp on={listening} />
      <div>
        <p className="tuner-source">{listening ? `Listening to ${heard}` : isGuitar ? 'Guitar' : 'Microphone'}</p>
        {unusual && <p className="tuner-unusual">{unusual[0]!.toUpperCase() + unusual.slice(1)}</p>}
      </div>
      {listening && <Level />}
      <Button ref={button} icon="sliders" opens aria-expanded={isOpen} onClick={() => setOpen(!isOpen)}>
        Settings
      </Button>
      {/* On a phone it is one pedal among others, and a swipe leads away from it. */}
      {!isPhone && (
        <Button icon="close" edge="end" onClick={() => studio.closeTuner()}>
          Close
        </Button>
      )}
      {isOpen && <TunerSettings anchor={button} onClose={() => setOpen(false)} />}
    </header>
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

/** Numbers that change faster than this cannot be read. */
const NUMBER_EVERY_MS = 120;
/** Letters that fit beside the note in their full size, "Pluck this string". */
const ONE_LINE = 17;

/**
 * The note to reach, as large as the window allows and in the colour of its string; at its left how far off it is, at its right
 * what to do about it. `remark` is about the microphone. Before anything has been heard the words stand alone, where the name
 * of a sound does.
 */
function Target({ choice, remark }: { choice: StringChoice; remark: string }) {
  const studio = useStudio();
  const { source } = useTuner();
  const held = typeof choice === 'object' ? choice.string : 0;
  const letter = useReading(({ note }) => note.letter);
  const accidental = useReading(({ note }) => note.accidental);
  const octave = useReading(({ note }) => note.octave);
  const string = useReading((reading) => reading.string);
  const state = useReading((reading) => heardFrom(source, reading).state);
  const steady = useRef(new SteadyWords());
  const word = useReading((reading) =>
    steady.current.settle(instruction(heardFrom(source, reading), choice).word, reading.string, performance.now()),
  );
  const detail = useReading((reading) => instruction(heardFrom(source, reading), choice).detail) || remark;
  const offerMicrophone = useReading((reading) => asksForMicrophone(heardFrom(source, reading)));
  const isHeard = state !== 'waiting';
  // A chosen string shows its note before it has been heard.
  const hasNote = isHeard || held > 0;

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
    hertz.current!.textContent = `${reading.hz.toFixed(1)} Hz`;
  });
  return (
    <div className="tuner-target" data-state={state}>
      {hasNote && (
        <p
          ref={note}
          className="tuner-note"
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
        data-long={word.length > ONE_LINE || undefined}
        data-with-button={offerMicrophone || undefined}
      >
        <div role="status">
          {word && <p>{word}</p>}
          {detail && <small data-alone={!word || undefined}>{detail}</small>}
        </div>
        {hasNote && (
          <small className="tuner-string">
            {string > 0 && `String ${string}`}
            {string > 0 && isHeard && ', '}
            {isHeard && <span ref={hertz} />}
          </small>
        )}
        {offerMicrophone && (
          <Button size="large" variant="answer" onClick={() => studio.openTuner('microphone')}>
            Use a microphone
          </Button>
        )}
      </div>
    </div>
  );
}

const REMEDIES: Record<Remedy, string> = {
  start: 'Try again',
  listenAgain: 'Try again',
  useMicrophone: 'Use a microphone',
  useGuitar: 'Use the guitar',
};

/** Shown where the note would be. */
function InTheWay({ trouble: { title, text, remedies, late } }: { trouble: Trouble }) {
  const studio = useStudio();
  const run: Record<Remedy, () => void> = {
    start: () => void studio.start(),
    listenAgain: () => studio.openTuner('microphone'),
    useMicrophone: () => studio.openTuner('microphone'),
    useGuitar: () => studio.openTuner('guitar'),
  };
  return (
    <div className="tuner-target">
      <div className="tuner-trouble" data-late={late || undefined} role="alert">
        <h1>{title}</h1>
        <p>{text}</p>
        <div>
          {remedies.map((remedy) => (
            <Button key={remedy} size="large" variant={remedy === remedies[0] ? 'answer' : 'second'} onClick={run[remedy]}>
              {REMEDIES[remedy]}
            </Button>
          ))}
        </div>
      </div>
    </div>
  );
}

/** As on the neck: the high e at the top. */
const FROM_THE_TOP = [1, 2, 3, 4, 5, 6] as const;

/** The whole guitar at a glance, and the scale. A tap holds one string, another lets the tuner choose again. */
function Strings({ choice }: { choice: StringChoice }) {
  const studio = useStudio();
  const calm = useReducedMotion();
  const held = typeof choice === 'object' ? choice.string : 0;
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
    const picture = { reading: readingOf(studio), held, anyNote: choice === 'chromatic', calm };
    const key = pictureKey(picture);
    if (key === drawn.current) return;
    drawn.current = key;
    drawScale(ref.current.getContext('2d')!, shape.current, picture);
  });
  return (
    <>
      <div className="tuner-strings" role="group" aria-label="Strings. Tap one to hold it.">
        {FROM_THE_TOP.map((string) => (
          <StringButton key={string} string={string} held={held === string} />
        ))}
        <canvas ref={ref} aria-hidden="true" />
      </div>
      <p className="tuner-foot">{held ? `String ${held} is held. Tap it again to let go.` : 'Tap a string to hold it.'}</p>
    </>
  );
}

/** One line of the scale to tap. What there is to see of it is drawn on the canvas over it. */
function StringButton({ string, held }: { string: number; held: boolean }) {
  const { tuner } = useStudio();
  const of = (reading: TunerReading) => reading.strings[string - 1]!;
  const note = useReading((reading) => `${of(reading).note.letter}${of(reading).note.accidental}${of(reading).note.octave}`);
  const words = useReading((reading) => stringWords(of(reading)));
  return (
    <button
      type="button"
      aria-pressed={held}
      aria-label={`String ${string}, ${note}, ${words}`}
      onClick={() => tuner.configure({ choice: held ? 'auto' : { string } })}
    />
  );
}
