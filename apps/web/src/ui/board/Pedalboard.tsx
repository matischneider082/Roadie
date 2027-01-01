/**
 * The current sound as a row of units a guitarist knows, in the order the signal takes:
 *
 *     Instrument - Leveller - Dirt - Amp - Motion - Echo - Space
 *
 * Every unit reads and writes one part of the sound; see `pedals.ts`. The four that are also sliders in the
 * other view (Drive, Motion, Echo, Space) are the same values here. How they stand follows from the room there is; see
 * `board.css`.
 */
import { use, useEffect, useMemo, useRef, useState, type FocusEvent, type ReactNode } from 'react';
import { useInstrument, useJam, useStudio } from '../../core/react';
import type { Patch, Track } from '../../core/model';
import { Chooser, Footswitch, Icon, isKeyboardUser, Knob, MenuButton, type MenuItem } from '../controls';
import { isCovered, isField, sheet, singleKeys, typing } from '../frame/state';
import { useIsPhone } from '../mobile/viewport';
import { useIsFixed } from '../play/useIsFixed';
import { useUsual } from '../play/useUsual';
import { Beyond } from './Beyond';
import './board.css';
import { asItems, BoardIsFixed, Choice, columnsFor } from './Choice';
import { AMPS, AMP_MODS, CABS, COMPS, DIRTS, ECHOES, MICS, MOTIONS, SPACES, type Kind } from './kinds';
import {
  boardSays, heat, isEmptyPlace, isSilent, MACRO, nothingThere, PEDALS, resolvedCab, signalPath, withAmp, withCab, withDirt, withHeard, withMic,
  withMode, withMotion, withRoute, type Pedal,
} from './pedals';
import { isModelled, RigStory } from './RigStory';
import { SoundEdit, type Edit } from './soundEdit';
import { Valves } from './Valves';
import { identify, isPlaying, voiceChoices, withVoice } from './voices';

export function Pedalboard({ track }: { track: Track }) {
  const isPhone = useIsPhone();
  const sound = track.patch;
  const usual = useUsual(sound);
  const turn = useTurn(track.id);
  const studio = useStudio();
  const isGuest = useJam() !== null;
  const disabled = useIsFixed(track.id);
  const row = useRef<HTMLDivElement>(null);
  const press = (pedal: Pedal) => {
    if (disabled) return;
    const one = PEDALS.find((other) => other.pedal === pedal)!;
    if (isEmptyPlace(sound, pedal)) return boardSays.set({ text: nothingThere(one), hasLamp: false });
    if (!isSilent(sound, pedal)) return studio.dispatch({ type: 'runRemote', command: one.command });
    turn.step((now) => withHeard(now, pedal));
    boardSays.set({ text: `${one.name} on`, hasLamp: true });
  };
  useSwitchKeys(press);

  // Share the same edit gesture for pedal knobs and model changes.
  const { bypass, dirt, shape, macros } = sound;
  const unit = (pedal: Pedal) => ({
    pedal,
    isOff: bypass[pedal],
    isHeard: !bypass[pedal] && !isSilent(sound, pedal),
    onPress: () => press(pedal),
  });
  const macro = (name: keyof typeof MACRO) => ({
    value: macros[MACRO[name]]!,
    usual: usual?.macros[MACRO[name]],
    onChange: (value: number) => turn.macro(MACRO[name], value),
    onEnd: turn.end,
    disabled,
  });
  const part = <K extends 'dirt' | 'shape'>(at: K, key: keyof Patch[K] & string) => ({
    value: sound[at][key] as number,
    usual: usual?.[at][key] as number | undefined,
    onChange: (value: number) => turn.sound((now) => ({ ...now, [at]: { ...now[at], [key]: value } })),
    onEnd: turn.end,
    disabled,
  });
  const band = (key: 'low' | 'mid' | 'high') => ({ ...part('shape', key), min: -1, max: 1, origin: 0, format: asBoost, off: bypass.amp });
  const canBeHeard = !isGuest && sound.layers[0]!.voice.type !== 'live';
  return (
    <div className="board" role="group" aria-label="Pedalboard" data-fixed={disabled || undefined}>
      <div
        ref={row}
        className="board-units"
        onWheel={({ currentTarget, deltaY }) => pushSideways(currentTarget, deltaY)}
        onFocus={showWhole}
      >
        <BoardIsFixed value={disabled}>
          <Instrument sound={sound} usual={usual} turn={turn} disabled={disabled} tone={macro('tone')} sustain={macro('sustain')}>
            {!canBeHeard ? (
              <p className="board-unit-note">{isGuest ? 'Play a note to hear it.' : 'Your real guitar, in the desktop app only.'}</p>
            ) : (
              !isPhone && <HearIt />
            )}
          </Instrument>
          <Unit
            name="Leveller"
            head={<Choice name="Leveller" kinds={COMPS} kind={shape.comp} onChoose={(kind) => turn.step((now) => withMode(now, 'comp', kind))} />}
            {...unit('leveler')}
          >
            <Knob name="Gate" label="Input gate" {...part('shape', 'gate')} format={(value) => value === 0 ? 'Off' : asGain(-80 + 60 * value)} />
            <Knob name="Amount" label="Leveller amount" {...part('shape', 'squash')} off={bypass.leveler} />
          </Unit>
          {isEmptyPlace(sound, 'dirt') ? (
            <EmptyPlace name="Dirt" pedal="dirt" kinds={DIRTS} onChoose={(kind) => turn.step((now) => withDirt(now, kind))} />
          ) : (
            <Unit
              name="Dirt"
              head={<Choice name="Dirt" kinds={DIRTS} kind={dirt.kind} onChoose={(kind) => turn.step((now) => withDirt(now, kind))} />}
              {...unit('dirt')}
            >
              <Knob name="Amount" label="Dirt amount" {...part('dirt', 'amount')} off={bypass.dirt} />
              <Knob name="Tone" label="Dirt tone" {...part('dirt', 'tone')} off={bypass.dirt} />
            </Unit>
          )}
          <Unit
            name="Amp"
            head={
              <div className="board-amp-header">
                <Choice
                  name="Amp"
                  kinds={AMPS}
                  kind={shape.amp}
                  shown={shape.amp === 'none' ? 'Add an amp' : undefined}
                  onChoose={(kind) => turn.step((now) => withAmp(now, kind))}
                />
                {isModelled(shape.amp) && (
                  <Choice
                    name="Mod"
                    label="Amp modification"
                    kinds={AMP_MODS}
                    kind={shape.ampMod}
                    onChoose={(kind) => turn.step((now) => withMode(now, 'ampMod', kind))}
                  />
                )}
                <RigStory shape={shape} />
              </div>
            }
            picture={<Valves heat={heat(macros[MACRO.drive]!, !bypass.amp)} isEmpty={shape.amp === 'none'} />}
            behind={
              <div className="board-amp-rig">
                <Choice name="Cab" label="Cabinet" kinds={CABS} kind={shape.cab} onChoose={(kind) => turn.step((now) => withCab(now, kind))} />
                <Choice
                  name="Mic"
                  label="Microphone"
                  kinds={MICS}
                  kind={shape.mic}
                  shown={micIsIdle(shape) ?? undefined}
                  isIdle={micIsIdle(shape) !== null}
                  onChoose={(kind) => turn.step((now) => withMic(now, kind))}
                />
              </div>
            }
            {...unit('amp')}
          >
            <Knob name="Gain" {...macro('drive')} off={bypass.amp} />
            <Knob name="Bass" {...band('low')} />
            <Knob name="Middle" {...band('mid')} />
            <Knob name="Treble" {...band('high')} />
          </Unit>
          {isEmptyPlace(sound, 'motion') ? (
            <EmptyPlace name="Motion" pedal="motion" kinds={MOTIONS} onChoose={(kind) => turn.step((now) => withMotion(now, kind))} />
          ) : (
            <Unit
              name="Motion"
              head={<Choice name="Motion" kinds={MOTIONS} kind={sound.motion} onChoose={(kind) => turn.step((now) => withMotion(now, kind))} />}
              {...unit('motion')}
            >
              <Knob name="Amount" label="Motion amount" {...macro('motion')} off={bypass.motion} />
            </Unit>
          )}
          <Unit
            name="Echo"
            head={<Choice name="Echo" kinds={ECHOES} kind={shape.echoKind} onChoose={(kind) => turn.step((now) => withMode(now, 'echoKind', kind))} />}
            {...unit('echo')}
          >
            <Knob name="Amount" label="Echo amount" {...macro('echo')} off={bypass.echo} />
          </Unit>
          <Unit
            name="Space"
            head={<Choice name="Space" kinds={SPACES} kind={shape.spaceKind} onChoose={(kind) => turn.step((now) => withMode(now, 'spaceKind', kind))} />}
            {...unit('space')}
          >
            <Knob name="Reverb" {...macro('space')} off={bypass.space} />
            <Knob name="Room" {...part('shape', 'room')} off={bypass.space} />
          </Unit>
          <Route isBefore={shape.preEcho} onChange={() => turn.step(withRoute)} />
        </BoardIsFixed>
      </div>
      {isPhone ? canBeHeard && <HearIt /> : <Beyond row={row} />}
    </div>
  );
}

/** Why nothing is heard of the microphone, or null. */
function micIsIdle(shape: Patch['shape']): string | null {
  if (resolvedCab(shape) !== 'direct') return null;
  if (shape.cab === 'direct') return 'Not used with Direct';
  return shape.amp === 'none' ? 'Not used without an amp' : 'Not used with this amp';
}

/** A wheel turns up and down. It pushes the row sideways where that is the only way there is more. */
function pushSideways(row: HTMLElement, by: number) {
  if (row.scrollHeight <= row.clientHeight) row.scrollBy(by, 0);
}

/** Whatever the Tab key reaches is seen with all that belongs to it, and not only the one knob. */
function showWhole({ target }: FocusEvent) {
  if (!isKeyboardUser()) return;
  // Itself last: at 400 per cent a unit is higher than the window.
  for (const one of [target.closest('[data-unit], .board-route'), target]) one?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
}

const PLACES = [
  { value: 'after', label: 'After the amp' },
  { value: 'before', label: 'Before the amp' },
] as const;

/** The way of the signal in words, and the one thing about it that can be changed. */
function Route({ isBefore, onChange }: { isBefore: boolean; onChange: () => void }) {
  const place = isBefore ? 'before' : 'after';
  const disabled = use(BoardIsFixed);
  return (
    <div className="board-route">
      <p className="board-path" role="status" aria-label="Signal chain">
        {signalPath(isBefore)}
      </p>
      <span aria-hidden>Echo and space</span>
      <Chooser
        size="dense"
        label="Echo and space"
        options={PLACES.map((option) => ({ ...option, disabled }))}
        value={place}
        onChange={(next) => next !== place && onChange()}
      />
    </div>
  );
}

/** Format the gate threshold and tone controls in the same decibel scale. */
const asGain = (db: number) => {
  const whole = Math.round(db);
  return `${whole > 0 ? '+' : whole < 0 ? '−' : ''}${Math.abs(whole)} dB`;
};
/** A tone band at full turn is 12 dB louder. */
const asBoost = (value: number) => asGain(value * 12);

interface UnitProps {
  name: string;
  pedal: Pedal;
  isOff: boolean;
  /** It is on, and not turned down to nothing: only then its lamp is lit. */
  isHeard: boolean;
  onPress: () => void;
  /** Its name and what stands there. */
  head: ReactNode;
  picture?: ReactNode;
  /** On the line, after the footswitch. */
  behind?: ReactNode;
  children: ReactNode;
}

function Unit({ name, pedal, isOff, isHeard, onPress, head, picture, behind, children }: UnitProps) {
  const isNews = useNews(isOff);
  const disabled = use(BoardIsFixed);
  const hasKeys = useHasKeys() && !disabled;
  const figure = PEDALS.findIndex((one) => one.pedal === pedal) + 1;
  return (
    <section className="board-unit" data-unit={pedal} data-name={name} data-off={isOff || undefined} aria-label={name}>
      {picture}
      {head}
      <div className="board-knobs">{children}</div>
      <Footswitch
        label={hasKeys ? `${name}, key ${figure}` : name}
        on={isHeard}
        figure={hasKeys ? figure : undefined}
        isNews={isNews}
        disabled={disabled}
        onPress={onPress}
      />
      {behind}
    </section>
  );
}

interface EmptyPlaceProps<T> {
  name: string;
  pedal: Pedal;
  kinds: readonly Kind<T>[];
  onChoose: (kind: T) => void;
}

/** Nothing here: a dotted ring on the line, and what puts something there. */
function EmptyPlace<T extends string>({ name, pedal, kinds, onChoose }: EmptyPlaceProps<T>) {
  const disabled = use(BoardIsFixed);
  const real = kinds.filter(({ value }) => value !== 'none');
  const thing = name.toLowerCase();
  return (
    <section className="board-empty-place" data-unit={pedal} data-name={name} aria-label={`No ${thing}`}>
      <svg className="board-empty-ring" width={42} height={42} viewBox="-21 -21 42 42" aria-hidden>
        <circle r={19} pathLength={22} />
      </svg>
      <MenuButton icon="plus" label={`Add ${thing}`} columns={columnsFor(real)} items={asItems(real, onChoose)} disabled={disabled}>
        <small aria-hidden>{name}</small>
        Add {thing}
      </MenuButton>
    </section>
  );
}

type MacroKnob = { value: number; usual: number | undefined; disabled: boolean; onChange: (value: number) => void; onEnd: () => void };

interface InstrumentProps {
  sound: Patch;
  usual: Patch | null;
  turn: Turn;
  disabled: boolean;
  tone: MacroKnob;
  sustain: MacroKnob;
  /** Nothing to switch off, so the place of the footswitch lets it be heard. */
  children: ReactNode;
}

/** So many letters stand in one line in the usual size, and in the smaller one. */
const ONE_LINE = 15;
const SMALL_LINE = 21;

/** What makes the sound. */
function Instrument({ sound, usual, turn, disabled, tone, sustain, children }: InstrumentProps) {
  const { catalog, instruments } = useStudio();
  const [{ voice }, second] = sound.layers as [Patch['layers'][0], Patch['layers'][0]?];
  const isDrums = voice.type === 'drums' || sound.category === 'drums';
  const choices = useMemo(() => voiceChoices(catalog, isDrums), [catalog, isDrums]);
  const current = identify(voice, catalog);
  const below = second && identify(second.voice, catalog);
  const isStandIn = isMissing(useInstrument(voice.type === 'sampled' ? voice.instrument : '')?.state);
  const items = choices.map((choice): MenuItem => {
    const checked = isPlaying(choice, voice, catalog);
    const recording = choice.layer.voice.type === 'sampled' ? instruments.get(choice.layer.voice.instrument) : undefined;
    return {
      label: choice.name,
      detail: isMissing(recording?.state) ? 'Its recording is not here, so a stand-in plays.' : choice.about,
      group: isDrums ? undefined : choice.family,
      checked,
      onSelect: () => !checked && turn.step((now) => withVoice(now, choice)),
    };
  });
  const usualVoice = usual?.layers[0]?.voice;
  const live = (key: 'gainDb' | 'gate') => ({
    value: voice.type === 'live' ? voice[key] : 0,
    usual: usualVoice?.type === 'live' ? usualVoice[key] : undefined,
    onChange: (value: number) => turn.sound((now) => withLive(now, key, value)),
    onEnd: turn.end,
    disabled,
  });
  const name = current?.name ?? 'Your guitar';
  return (
    <section className="board-unit" data-unit="instrument" data-name="Instrument" aria-label="Instrument">
      <MenuButton className="board-unit-kind" label="Choose another instrument" columns={columnsFor(items)} items={items} disabled={disabled}>
        <small>
          {isStandIn ? 'Stand-in for' : 'Instrument'}
          {below && !isStandIn && <span className="board-unit-more">, with {below.name.toLowerCase()}</span>}
        </small>
        <b data-long={name.length > ONE_LINE || undefined} data-longest={name.length > SMALL_LINE || undefined}>
          {name}
        </b>
      </MenuButton>
      <div className="board-knobs">
        {voice.type === 'live' ? (
          <>
            <Knob name="Input" label="Input gain" min={-24} max={36} origin={0} format={asGain} {...live('gainDb')} />
            <Knob name="Gate" {...live('gate')} />
          </>
        ) : (
          <>
            <Knob name="Tone" {...tone} />
            <Knob name="Sustain" {...sustain} />
          </>
        )}
      </div>
      {children}
    </section>
  );
}

/** It has been looked for and is not to be had, so something else plays in its place. */
const isMissing = (state: string | undefined): boolean => state === 'missing' || state === 'failed';

/** As long as `studio.playDemo` takes, with the last note dying away. */
const PHRASE_MS = 3000;

function HearIt() {
  const studio = useStudio();
  const [playing, setPlaying] = useState(false);
  useEffect(() => {
    if (!playing) return;
    const timer = setTimeout(() => setPlaying(false), PHRASE_MS);
    return () => {
      clearTimeout(timer);
      studio.stopDemo();
    };
  }, [playing, studio]);
  const toggle = () => {
    if (!playing) studio.playDemo();
    setPlaying(!playing);
  };
  return (
    <button type="button" className="board-hear-it" onClick={toggle}>
      <i>
        <Icon name={playing ? 'stop' : 'play'} />
      </i>
      {playing ? 'Stop' : 'Hear it'}
    </button>
  );
}

const withLive = (sound: Patch, key: 'gainDb' | 'gate', value: number): Patch => ({
  ...sound,
  layers: sound.layers.map((layer, i) =>
    i === 0 && layer.voice.type === 'live' ? { ...layer, voice: { ...layer.voice, [key]: value } } : layer,
  ),
});

interface Turn {
  macro: (index: number, value: number) => void;
  sound: (edit: Edit) => void;
  step: (edit: Edit) => void;
  end: () => void;
}

/** How the knobs reach the track. */
function useTurn(track: number): Turn {
  const studio = useStudio();
  const turn = useMemo(() => {
    const edit = new SoundEdit(studio, track);
    return {
      macro: (index: number, value: number) => studio.dispatch({ type: 'setMacro', track, index, value }),
      sound: (change: Edit) => edit.change(change),
      step: (change: Edit) => edit.step(change),
      end: () => edit.end(),
    };
  }, [studio, track]);
  // A knob may still be held when the board goes away.
  useEffect(() => () => turn.end(), [turn]);
  return turn;
}

const NEWS_MS = 700;

/** True for a moment after a footswitch was pressed, wherever that was, so that the eye finds it. */
function useNews(isOff: boolean): boolean {
  const before = useRef(isOff);
  const [isNews, setNews] = useState(false);
  useEffect(() => {
    if (before.current === isOff) return;
    before.current = isOff;
    setNews(true);
    const timer = setTimeout(() => setNews(false), NEWS_MS);
    return () => clearTimeout(timer);
  }, [isOff]);
  return isNews;
}

/** Whether a digit presses a footswitch. Not beside the letters that play notes, where a finger slips. */
const haveDigits = (single: 'on' | 'off', letters: boolean): boolean => single === 'on' && !letters;

/** Whether the footswitches show their digits. */
function useHasKeys(): boolean {
  const isPhone = useIsPhone();
  return haveDigits(singleKeys.use(), typing.use()) && !isPhone;
}

/** 1 to 6 press the footswitches while the board is open. Elsewhere 1 to 3 choose the view; see `shortcuts.ts`. */
function useSwitchKeys(press: (pedal: Pedal) => void): void {
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.ctrlKey || event.metaKey || event.altKey || isField(event.target) || sheet.get()) return;
      if (!haveDigits(singleKeys.get(), typing.get())) return;
      const pedal = PEDALS[Number(event.key) - 1];
      if (!pedal) return;
      // The frame listens later, on the way back up, and leaves alone what has been dealt with.
      event.preventDefault();
      // Nobody means the switches behind an open menu, nor another view.
      if (!event.repeat && !isCovered()) press(pedal.pedal);
    };
    window.addEventListener('keydown', onKeyDown, { capture: true });
    return () => window.removeEventListener('keydown', onKeyDown, { capture: true });
  });
}
