import { useEffect, useId, useMemo, useRef, useState, type MouseEvent, type PointerEvent } from 'react';
import type { Lesson as Content, Study } from '../../core/harmony';
import { useFrame, useStudio, useView } from '../../core/react';
import { PREVIEW_TOUCH } from '../../core/session';
import { heldKeys } from '../../core/status';
import { Button, Chooser, MenuButton, Stepper } from '../controls';
import { keysOctave, typing } from '../frame/state';
import { createSavedStore, createStore } from '../store';
import './learn.css';
import { neckFrom } from './Neck';

const first: Study = { root: 0, kind: 'chord', index: 0, inversion: 0, shape: 0 };
const studying = createStore(first);
const kinds = [
  { value: 'chord', label: 'Chords' },
  { value: 'scale', label: 'Scales' },
  { value: 'mode', label: 'Modes' },
] as const;
const KINDS = { chord: 'Chord', scale: 'Scale', mode: 'Mode' };
const LABELS = [
  { value: 'notes', label: 'Notes' },
  { value: 'degrees', label: 'Degrees' },
] as const;
/** The core names the usual chords first. */
const USUAL = 8;
/** What a lesson is about on the instrument: the one that was there before it. */
export const lessonOn = createSavedStore<'neck' | 'keys'>('roadie.lesson-on', ['neck', 'keys'], 'neck');

/** Short, local examples with the armed sound. Never write them to a take. */
function useExample(lesson: Content | null) {
  const studio = useStudio();
  const [playing, setPlaying] = useState(false);
  const example = useMemo(() => {
    const timers = new Set<ReturnType<typeof setTimeout>>();
    const sounding = new Set<number>();
    const after = (ms: number, action: () => void) => {
      const timer = setTimeout(() => {
        timers.delete(timer);
        action();
      }, ms);
      timers.add(timer);
    };
    const stop = () => {
      timers.forEach(clearTimeout);
      timers.clear();
      sounding.forEach((id) => studio.touchOff(id));
      sounding.clear();
      setPlaying(false);
    };
    const play = (keys: number[], together: boolean) => {
      stop();
      if (!keys.length) return;
      setPlaying(keys.length > 1);
      const length = together ? 1600 : 320;
      const step = together ? 24 : 360;
      keys.forEach((key, i) => {
        const id = PREVIEW_TOUCH + 0x20_0000 + i;
        const start = () => {
          sounding.add(id);
          studio.touchOn(id, key, 82);
        };
        if (i === 0) start();
        else after(step * i, start);
        after(step * i + length, () => {
          studio.touchOff(id);
          sounding.delete(id);
          if (i === keys.length - 1) setPlaying(false);
        });
      });
    };
    return { play, stop, sounding };
  }, [studio]);
  useEffect(() => {
    window.addEventListener('blur', example.stop);
    return () => {
      window.removeEventListener('blur', example.stop);
      example.stop();
    };
  }, [example, lesson]);
  return { ...example, playing };
}

function audition(hear: () => void) {
  return {
    onPointerDown: (event: PointerEvent) => { if (event.button === 0) hear(); },
    onClick: (event: MouseEvent) => { if (event.detail === 0) hear(); },
  };
}

export type Learning = NonNullable<ReturnType<typeof useLesson>>;

/** The lesson, for as long as its tab is open: its words are above the instrument, and its marks on it. */
export function useLesson(isOpen: boolean) {
  const studio = useStudio();
  const study = studying.use();
  const input = useView((view) => [view.input.transpose, ...view.input.tuning]);
  const lesson = useMemo(() => (isOpen ? studio.lesson(study) : null), [studio, study, input, isOpen]);
  const example = useExample(lesson);
  const [history, remember] = useState<Study[]>([]);
  const [withDegrees, showDegrees] = useState(false);
  const [isShort, setShort] = useState(false);
  /** What the chord does that led here. */
  const [led, setLed] = useState('');
  /** What the one does that somebody looks at. */
  const looks = useRef('');
  const tip = useRef<HTMLParagraphElement>(null);
  const chart = useRef<HTMLDivElement>(null);
  /** On the chart. */
  const fingers = useRef(new Set<number>());
  /** What is touched or typed is reported as it sounds, and what a controller plays as if there were no capo. */
  const isAsHeard = () => example.sounding.size > 0 || fingers.current.size > 0 || typing.get();
  const last = useRef([-1, 0, 0, 0, 0]);
  useEffect(() => void (last.current[0] = -1), [lesson, withDegrees, led]);
  useFrame((status) => {
    if (!lesson) return;
    const before = last.current;
    const now = status.keys;
    const isExample = example.sounding.size > 0;
    const how = Number(isExample) + 2 * Number(isAsHeard());
    if (before[0] === now[0] && before[1] === now[1] && before[2] === now[2] && before[3] === now[3] && before[4] === how) return;
    for (let i = 0; i < 4; i++) before[i] = now[i]!;
    before[4] = how;
    const transpose = input[0]!;
    const keys = heldKeys(status).map((key) => (isAsHeard() ? key - transpose : key));
    const heard = new Set(keys.map((key) => key + transpose));
    chart.current?.querySelectorAll<HTMLElement>('[data-key]').forEach((mark) => {
      mark.toggleAttribute('data-sounding', heard.has(Number(mark.dataset.key)));
    });
    if (tip.current) tip.current.textContent = isExample || !keys.length ? looks.current || led || lesson.tip : studio.feedback(study, keys);
  });
  if (!isOpen) return null;
  const isChord = study.kind === 'chord';
  const shape = lesson?.shapes[study.shape] ? study.shape : 0;
  const lookAt = (about: string) => {
    if (looks.current === about) return;
    looks.current = about;
    last.current[0] = -1;
  };
  const goTo = (target: Study, about = '') => {
    lookAt('');
    setLed(about);
    studying.set(target);
  };
  return {
    study, lesson, isChord, shape, fingering: lesson?.shapes[shape] ?? null, example, withDegrees, showDegrees, isShort, setShort,
    tip, says: led || lesson?.tip, chart, fingers, isAsHeard, lookAt,
    choose: (change: Partial<Study>) => goTo({ ...study, inversion: 0, shape: 0, ...change }),
    follow: ({ target, about }: Content['links'][number]) => {
      remember([...history.slice(-15), study]);
      goTo(target, about);
    },
    goBack: history.length ? () => {
      goTo(history[history.length - 1]!);
      remember(history.slice(0, -1));
    } : null,
    startAgain: () => goTo(first),
  };
}

/** The words of the lesson. */
export function Lesson({ learning }: { learning: Learning }) {
  const { study, lesson, isChord, shape, fingering, example, withDegrees, isShort, tip, choose, lookAt, follow, goBack } = learning;
  const title = useRef<HTMLHeadingElement>(null);
  const from = neckFrom.use();
  const octave = keysOctave.use();
  const isOnKeys = lessonOn.use() === 'keys';
  const id = useId();
  /** The focus was on something that is gone now, and this is what the lesson is about. */
  const afterwards = (go: () => void) => () => {
    go();
    requestAnimationFrame(() => title.current?.focus());
  };
  if (!lesson) {
    return (
      <section className="lesson" aria-label="Chord and scale assistant">
        <div className="lesson-name">
          <p>This lesson could not be loaded.</p>
          <Button edge="start" icon="left" onClick={afterwards(learning.startAgain)}>Back to C major</Button>
        </div>
      </section>
    );
  }
  const { root, kind, index, inversion } = study;
  const choice = (label: string, options: string[], current: number, set: (value: number) => void, groups?: readonly [string, string]) => {
    // A space would part the id in two.
    const own = id + label.replace(' ', '-');
    return (
      <div className="lesson-choice">
        <small id={own}>{label}</small>
        <MenuButton
          id={`${own}-menu`}
          aria-labelledby={`${own} ${own}-menu`}
          label={label}
          edge="start"
          columns={options.length > 8 ? 2 : 1}
          items={options.map((name, i) => ({
            label: name, checked: current === i, onSelect: () => set(i), group: groups?.[i < USUAL ? 0 : 1],
          }))}
        >
          {options[current]}
        </MenuButton>
      </div>
    );
  };
  const { playing, play, stop } = example;
  return (
    <section className="lesson scrolls" aria-label="Chord and scale assistant">
      <div className="lesson-ways">
        <Chooser label="Learn" options={kinds} value={kind} onChange={(kind) => choose({ kind, index: 0 })} />
        <div className="lesson-choices">
          {choice('Root', lesson.roots, root, (root) => choose({ root }))}
          {choice(KINDS[kind], lesson.options, index, (index) => choose({ index }), isChord ? ['Most used', 'More chords'] : undefined)}
          {isChord && choice('Lowest note', lesson.inversions, inversion, (inversion) => choose({ inversion }))}
        </div>
      </div>
      <div className="lesson-name">
        <h1 ref={title} tabIndex={-1}>{lesson.title}</h1>
        <Button
          icon={playing ? 'stop' : 'play'}
          aria-label={playing ? 'Stop example' : undefined}
          onClick={() => playing ? stop() : play(isOnKeys ? lesson.hand : lesson.preview, isChord)}
        >
          {playing ? <>Stop<span> example</span></> : 'Listen'}
        </Button>
        {goBack && <Button icon="left" onClick={afterwards(goBack)}>Back</Button>}
        <div className="lesson-shape">
          {isChord && !isOnKeys && fingering && (
            <>
              {lesson.shapes.length > 1 && (
                <Stepper label="Fingering" min={0} max={lesson.shapes.length - 1} value={shape}
                  format={(i) => `Shape ${i + 1} of ${lesson.shapes.length}`} onChange={(shape) => choose({ inversion, shape })} />
              )}
              <b aria-label="Frets from low to high">{fingering.frets.slice().reverse().map((f) => f ?? '×').join('  ')}</b>
            </>
          )}
          {!isChord && (
            <>
              <Chooser label="Labels" options={LABELS} value={withDegrees ? 'degrees' : 'notes'} onChange={(label) => learning.showDegrees(label === 'degrees')} />
              {isShort && !isOnKeys && (
                <Stepper label="Position" value={from} min={1} max={13} step={4} format={(n) => `Fret ${n}`} onChange={neckFrom.set} />
              )}
            </>
          )}
          {isOnKeys && <Stepper label="Octave" value={octave} min={1} max={6} format={(n) => `C${n}`} onChange={keysOctave.set} />}
        </div>
      </div>
      <p className="lesson-key">
        {!isChord ? 'Start and finish on a ringed root. Tap any marked note to hear it.'
          : isOnKeys ? `Every marked key belongs to this chord. ${inversion > 0 ? `Put ${lesson.tones[inversion]?.name} lowest. ` : ''}The ring is the root.`
          : fingering ? 'Low to high · × mute · 0 open · fingers 1 to 4 from index to little · ring: the root'
          : 'No complete shape in this tuning. Try another lowest note.'}
      </p>
      <div className="lesson-tones" aria-label="Notes and degrees">
        {lesson.tones.map(({ pitch, name, degree }) => (
          <button type="button" key={pitch} aria-label={`Hear ${name}, degree ${degree}`}
            {...audition(() => play([lesson.preview.find((key) => key % 12 === pitch) ?? 48 + pitch], false))}>
            {name}<small>{degree}</small>
          </button>
        ))}
      </div>
      <p ref={tip} className="lesson-tip" aria-live="polite">{learning.says}</p>
      <div className="lesson-more" onPointerLeave={() => lookAt('')}>
        <h2>{isChord ? 'Try a substitute' : 'Chords in this scale'}</h2>
        <div className="lesson-links">
          {lesson.links.map((link) => (
            <button
              type="button"
              key={`${link.target.root}-${link.target.index}`}
              onPointerMove={(event) => { if (event.pointerType === 'mouse') lookAt(link.about); }}
              onFocus={() => lookAt(link.about)}
              onBlur={() => lookAt('')}
              onClick={afterwards(() => follow(link))}
            >
              {link.label}<small>{link.why}</small>
            </button>
          ))}
        </div>
      </div>
    </section>
  );
}
