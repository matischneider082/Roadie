import { useEffect, useRef, useState, type ChangeEvent, type ReactNode } from 'react';
import type { SoundProfile } from '../../core/measureProfile';
import { inWords, SpecList } from '../../design/gear/facts';
import { Button, Chooser, Field, Icon, Switch } from '../controls';
import { Bars, Developers, Guide } from './Card';
import { recordOf } from './models';
import { cameFrom, draft, fileDraft, LOOKS, openProfile, openRecording, profileToHit, rigOf, rings, takeDraft, withFamily, type Draft, type Refusal } from './profiles';
import { Aside } from './Shelf';
import { recordNote, whyNoTake, type TakeStage } from './takes';

export interface ProfileStudioProps {
  /** For the heading, which names the window. */
  id: string;
  /** What would be saved now, if there is anything yet. */
  live: SoundProfile | null;
  /** Whatever else can be heard would end up in the take. */
  onQuiet: () => void;
  /** There is a new sound in place of the one before. */
  onDraft: (next: Draft) => void;
  onDownload: () => void;
  onThrowAway: () => void;
  onBack: () => void;
}

/** From one note to a sound of one's own. Asks for nothing before there is something to ask about. */
export function ProfileStudio({ id, live, onQuiet, onDraft, onDownload, onThrowAway, onBack }: ProfileStudioProps) {
  const it = draft.use();
  const [stage, setStage] = useState<TakeStage | 'reading' | null>(null);
  const [problem, setProblem] = useState('');
  const task = useRef<AbortController | null>(null);
  const ways = useRef<HTMLDivElement>(null);
  const why = useRef<HTMLParagraphElement>(null);
  const result = useRef<HTMLElement>(null);
  const sound = it?.measured ?? it?.opened;
  useEffect(() => () => task.current?.abort(), []);
  useEffect(() => {
    result.current?.scrollIntoView({ block: 'nearest' });
  }, [sound]);
  useEffect(() => {
    if (problem) why.current!.scrollIntoView({ block: 'center' });
  }, [problem]);

  async function make(first: TakeStage | 'reading', work: (signal: AbortSignal) => Promise<Draft | Refusal>): Promise<void> {
    task.current?.abort();
    const { signal } = (task.current = new AbortController());
    if (first === 'asking') onQuiet();
    setProblem('');
    setStage(first);
    const next = await work(signal);
    // Cancelled, or something else was begun in the meantime.
    if (signal.aborted) return;
    setStage(null);
    if ('refused' in next) setProblem(next.refused);
    else onDraft(next);
  }
  const record = () =>
    make('asking', (signal) =>
      recordNote(signal, (now) => !signal.aborted && setStage(now)).then(
        (heard) => takeDraft(heard, draft.get()),
        (reason: unknown) => ({ refused: whyNoTake(reason) }),
      ),
    );
  /** At once, even while the browser still asks whether the microphone may be used. */
  function cancel(): void {
    task.current?.abort();
    setStage(null);
  }
  useEffect(() => {
    // Cancel is gone with what it cancelled.
    if (!stage && document.activeElement === document.body) ways.current?.querySelector('button')?.focus();
  }, [stage]);

  const isEdit = !!it?.saved;
  return (
    <>
      <Button icon="left" edge="start" onClick={onBack}>
        Back to the gear
      </Button>
      <header>
        <h1 id={id} tabIndex={-1}>
          {isEdit ? 'Edit a profile' : 'Measure a sound'}
        </h1>
        {!isEdit && <p>Play one note and let it ring. Roadie keeps only the measurements: the recording never leaves this device.</p>}
      </header>
      {!isEdit && (
        <div ref={ways} className="showroom-ways" data-first={!it || undefined}>
          {stage === null ? (
            <>
              <Button variant={it ? 'deed' : 'answer'} icon="microphone" onClick={() => void record()}>
                Record a note
              </Button>
              <Files icon="folder" accept=".wav,.mp3,.flac,.m4a,.ogg" onChoose={(file) => void make('reading', () => openRecording(file))}>
                Choose a recording
              </Files>
              <Files icon="folder" accept=".json" onChoose={(file) => void make('reading', () => openProfile(file))}>
                Open a profile
              </Files>
            </>
          ) : (
            <Button variant="second" onClick={cancel}>
              Cancel
            </Button>
          )}
          <p role="status">
            {stage === 'reading' && 'Reading the file…'}
            {stage === 'asking' && (
              <>
                Waiting for the microphone…<Aside> Then play one note, and let it ring.</Aside>
              </>
            )}
          </p>
          {/* Not read aloud: the voice would be the first thing the microphone hears. */}
          {stage === 'listening' && <p aria-hidden="true">Play one note now, and let it ring.</p>}
          {typeof stage === 'number' && (
            <p aria-hidden="true">
              Let it ring. <b>{stage}</b>
            </p>
          )}
          <p ref={why} role="alert">
            {problem}
          </p>
        </div>
      )}
      {it && live && (
        <>
          <section ref={result} className="showroom-part showroom-result">
            <h2>{cameFrom(live)}</h2>
            {it.bank.length > 1 && (
              <Pick
                label="Sound in this file"
                value={String(it.bank.indexOf(it.opened!))}
                options={it.bank.map(({ name }, i) => [String(i), name])}
                onChange={(i) => draft.set(fileDraft(it.bank[Number(i)]!, it.bank))}
              />
            )}
            {live.measurements.durationSecs > 0 && (
              <>
                <SpecList rows={[['Rings for', rings(live.measurements.decayT60Secs)]]} />
                <Bars stats={live.stats}>How it sounds</Bars>
              </>
            )}
          </section>
          <section className="showroom-part">
            {it.measured && (
              <Switch
                label="With an amp and effects that suit it"
                detail={live.matchedRig.rationale}
                on={it.matched}
                onChange={(matched) => draft.set({ ...it, matched })}
              />
            )}
            <SpecList rows={rigOf(live.patch)} label="What it goes through" />
          </section>
          <section className="showroom-part showroom-form">
            <Text it={it} name="name" label="Name" maxLength={80} />
            {it.measured && (
              <>
                <div>
                  <h2>What it is</h2>
                  <Chooser
                    label="What it is"
                    options={[
                      { value: 'guitar', label: 'Guitar' },
                      { value: 'bass', label: 'Bass' },
                    ]}
                    value={it.family}
                    onChange={(family) => draft.set(withFamily(it, family as keyof typeof LOOKS))}
                  />
                </div>
                <Pick
                  label="Looks like"
                  value={it.model}
                  options={LOOKS[it.family as keyof typeof LOOKS].map((model) => [model, inWords(model)])}
                  onChange={(model) => draft.set({ ...it, model: model as Draft['model'] })}
                />
              </>
            )}
            <details className="showroom-fold">
              <summary>Maker, year and source</summary>
              <Text it={it} name="maker" label="Maker" maxLength={100} />
              <Text it={it} name="era" label="Year" maxLength={80} />
              <Text it={it} name="url" label="Web address of the source" maxLength={2048} type="url" />
              <Text it={it} name="label" label="Name of the source" maxLength={160} />
            </details>
          </section>
          <Developers record={() => recordOf(profileToHit(live), live.patch, live)} />
          <div className="showroom-deeds">
            <Button icon="save" edge="start" onClick={onDownload}>
              Download
            </Button>
            <Button icon="trash" onClick={onThrowAway}>
              Throw away
            </Button>
          </div>
        </>
      )}
      <Guide>What a profile is for</Guide>
    </>
  );
}

type Typed = 'name' | 'maker' | 'era' | 'url' | 'label';
const Text = ({ it, name, ...rest }: { it: Draft; name: Typed; label: string; maxLength: number; type?: string }) => (
  <Field name={name} value={it[name]} onChange={(event) => draft.set({ ...it, [name]: event.currentTarget.value })} {...rest} />
);

/** A deed that asks for a file first. */
function Files({ accept, icon, onChoose, children }: { accept: string; icon: 'folder'; onChoose: (file: File) => void; children: string }) {
  const input = useRef<HTMLInputElement>(null);
  const onChange = ({ currentTarget }: ChangeEvent<HTMLInputElement>) => {
    const file = currentTarget.files?.[0];
    if (file) onChoose(file);
    // Or the same file could not be chosen again after it was put right.
    currentTarget.value = '';
  };
  return (
    <>
      <Button icon={icon} onClick={() => input.current!.click()}>
        {children}
      </Button>
      <input ref={input} type="file" hidden accept={accept} aria-label={children} onChange={onChange} />
    </>
  );
}

interface PickProps {
  label: string;
  value: string;
  options: readonly (readonly [value: string, label: string])[];
  onChange: (value: string) => void;
}

/** The list of the device itself, which every hand knows and which can be longer than the window. */
function Pick({ label, value, options, onChange }: PickProps): ReactNode {
  return (
    <label className="field">
      <span>{label}</span>
      <span className="field-box showroom-pick">
        <select value={value} onChange={(event) => onChange(event.currentTarget.value)}>
          {options.map(([key, words]) => (
            <option key={key} value={key}>
              {words}
            </option>
          ))}
        </select>
        <Icon name="chevron" size={18} />
      </span>
    </label>
  );
}
