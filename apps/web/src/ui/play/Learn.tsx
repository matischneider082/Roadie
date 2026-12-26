import { useEffect, useMemo, useRef, useState, type CSSProperties, type MouseEvent, type PointerEvent, type Ref } from 'react';
import type { Lesson, Study } from '../../core/harmony';
import { useFrame, useStudio, useView } from '../../core/react';
import { PREVIEW_TOUCH } from '../../core/session';
import { heldKeys } from '../../core/status';
import { Button, Chooser, MenuButton, Stepper } from '../controls';
import { surfaceExpanded } from '../mobile/state';
import { useIsPhone } from '../mobile/viewport';
import { createStore } from '../store';
import { Surface } from './Surface';
import './learn.css';

const first: Study = { root: 0, kind: 'chord', index: 0, inversion: 0, shape: 0 };
const studying = createStore(first);
const kinds = [
  { value: 'chord', label: 'Chords' },
  { value: 'scale', label: 'Scales' },
  { value: 'mode', label: 'Modes' },
] as const;

/** Short, local examples with the armed sound. Never write them to a take. */
function useExample(lesson: Lesson | null) {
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

export function Learn() {
  const studio = useStudio();
  const isPhone = useIsPhone();
  const expanded = isPhone && surfaceExpanded.use();
  const study = studying.use();
  const input = useView((view) => [view.input.transpose, ...view.input.tuning]);
  const lesson = useMemo(() => studio.lesson(study), [studio, study, input]);
  const { playing, play, stop, sounding } = useExample(lesson);
  const [history, remember] = useState<Study[]>([]);
  const [degrees, showDegrees] = useState(false);
  const tip = useRef<HTMLParagraphElement>(null);
  const board = useRef<HTMLDivElement>(null);
  const last = useRef([-1, 0, 0, 0, 0]);
  const markers = useRef<{ button: HTMLElement; key: number }[]>([]);
  useEffect(() => {
    last.current[0] = -1;
    markers.current = Array.from(board.current?.querySelectorAll<HTMLElement>('[data-key]') ?? [],
      (button) => ({ button, key: Number(button.dataset.key) }));
  }, [lesson]);
  useFrame((status) => {
    if (!lesson || !tip.current) return;
    const before = last.current;
    const now = status.keys;
    const preview = sounding.size > 0;
    if (before[0] === now[0] && before[1] === now[1] && before[2] === now[2] &&
        before[3] === now[3] && before[4] === Number(preview)) return;
    for (let i = 0; i < 4; i++) before[i] = now[i]!;
    before[4] = Number(preview);
    const transpose = preview ? 0 : input[0]!;
    for (const { button, key } of markers.current) {
      const source = key - transpose;
      button.toggleAttribute('data-sounding', source >= 0 && source <= 127 && !!(now[source >> 5]! & (1 << (source & 31))));
    }
    const keys = heldKeys(status);
    tip.current.textContent = preview || !keys.length ? lesson.tip : studio.feedback(study, keys);
  });
  if (!lesson) return <div className="play"><p>The lesson could not be loaded.</p><Surface /></div>;

  const { root, kind, index, inversion } = study;
  const chord = kind === 'chord';
  const shape = lesson.shapes[study.shape] ? study.shape : 0;
  const selected = lesson.shapes[shape];
  const choose = (change: Partial<Study>) => studying.set({ ...study, inversion: 0, shape: 0, ...change });
  const menu = (label: string, options: string[], current: number, set: (value: number) => void) => (
    <MenuButton
      label={label}
      title={label}
      columns={options.length > 8 ? 2 : 1}
      items={options.map((name, i) => ({ label: name, checked: current === i, onSelect: () => set(i) }))}
    >
      {options[current]}
    </MenuButton>
  );
  return (
    <div className="play learning" data-expanded={expanded || undefined}>
      <section className="lesson scrolls" aria-label="Chord and scale assistant">
        <div className="lesson-ways">
          <Chooser label="Learn" options={kinds} value={kind} onChange={(kind) => choose({ kind, index: 0 })} />
          {menu('Root', lesson.roots, root, (root) => choose({ root }))}
          {menu('Pattern', lesson.options, index, (index) => choose({ index }))}
          {chord && menu('Inversion', lesson.inversions, inversion, (inversion) => choose({ inversion }))}
          {lesson.shapes.length > 1 && (
            <Stepper label="Fingering" min={0} max={lesson.shapes.length - 1} value={shape}
              format={(i) => `Shape ${i + 1} of ${lesson.shapes.length}`} onChange={(shape) => choose({ inversion, shape })} />
          )}
          {history.length > 0 && (
            <Button icon="left" onClick={() => {
              studying.set(history[history.length - 1]!);
              remember(history.slice(0, -1));
            }}>Back</Button>
          )}
        </div>
        <div className="lesson-columns">
          <div>
            <div className="lesson-name">
              <h1>{lesson.title}</h1>
              <Button icon={playing ? 'stop' : 'play'} onClick={() => playing ? stop() : play(lesson.preview, chord)}>
                {playing ? 'Stop example' : 'Listen'}
              </Button>
            </div>
            <div className="lesson-tones" aria-label="Notes and degrees">
              {lesson.tones.map(({ pitch, name, degree }) => (
                <button type="button" key={pitch} aria-label={`Hear ${name}, degree ${degree}`}
                  {...audition(() => play([lesson.preview.find((key) => key % 12 === pitch) ?? 48 + pitch], false))}>
                  {name}<small>{degree}</small>
                </button>
              ))}
            </div>
            <p ref={tip} aria-live="polite">{lesson.tip}</p>
          </div>
          <div>
            <h2>{chord ? 'Try a substitute' : 'Chords in this scale'}</h2>
            <div className="lesson-links">
              {lesson.links.map(({ label, why, target }) => (
                <button type="button" key={`${target.root}-${target.index}`} onClick={() => {
                  remember([...history.slice(-15), study]);
                  studying.set(target);
                }}>
                  {label}<small>{why}</small>
                </button>
              ))}
            </div>
          </div>
        </div>
        <div className="lesson-guide">
          {chord ? selected ? (
            <>
              <b aria-label="Frets from low to high">{selected.frets.slice().reverse().map((f) => f ?? '×').join('  ')}</b>
              <p>Low to high · × mute · 0 open · fingers 1 to 4 from index to little</p>
            </>
          ) : <p>No complete shape in this tuning. Try another bass note.</p> : (
            <>
              <Chooser label="Fret labels" options={[{ value: 'notes', label: 'Notes' }, { value: 'degrees', label: 'Degrees' }]}
                value={degrees ? 'degrees' : 'notes'} onChange={(label) => showDegrees(label === 'degrees')} />
              <p>Start and finish on a ringed root. Tap any marked note to hear it.</p>
            </>
          )}
        </div>
      </section>
      <Surface>
        <Practice board={board} chord={chord} lesson={lesson} shape={selected} degrees={!chord && degrees} hear={(key) => play([key], false)} />
      </Surface>
    </div>
  );
}

function Practice({ lesson, shape, degrees, hear, board, chord }: {
  lesson: Lesson;
  shape: Lesson['shapes'][number] | undefined;
  degrees: boolean;
  board: Ref<HTMLDivElement>;
  chord: boolean;
  hear: (key: number) => void;
}) {
  return (
    <div className="practice-scroll">
      <div className="practice" ref={board} role="group" aria-label="Practice fretboard">
        {lesson.open.map((open, i) => (
          <div className="practice-string" key={i} style={{ '--wire': `var(--string-${i + 1})` } as CSSProperties}>
            <span>{lesson.roots[open % 12]}</span>
            {lesson.frets.map((fret) => {
              const key = open + fret;
              const tone = lesson.tones.find((note) => note.pitch === key % 12);
              const finger = shape?.fingers[i];
              if (!tone || key > 127 || (chord && shape?.frets[i] !== fret)) {
                return <span key={fret}>{fret === 0 && shape?.frets[i] === null ? '×' : ''}</span>;
              }
              const label = finger ? String(finger) : shape ? '0' : degrees ? tone.degree : tone.name;
              return (
                <button type="button" key={fret} data-key={key} data-root={tone.degree === '1' || undefined}
                  aria-label={`String ${i + 1}, fret ${fret}, ${tone.name}${finger ? ', finger ' + finger : ''}`}
                  {...audition(() => hear(key))}>
                  <b>{label}</b>
                </button>
              );
            })}
          </div>
        ))}
        <div className="practice-numbers" aria-hidden="true">
          <span />
          {lesson.frets.map((fret) => <span key={fret}>{fret}</span>)}
        </div>
      </div>
    </div>
  );
}
