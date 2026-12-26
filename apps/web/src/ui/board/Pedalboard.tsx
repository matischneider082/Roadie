/**
 * The current sound as a row of units a guitarist knows, in the order the signal takes:
 *
 *     Instrument - Leveler - Dirt - Amp - Motion - Echo - Space
 *
 * Every unit reads and writes one part of the sound; see `pedals.ts`. The four that are also sliders in the
 * other view (Drive, Motion, Echo, Space) are the same values here.
 */
import { useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from 'react';
import { useJam, useStudio } from '../../core/react';
import type { Patch, RemoteCommand, Track } from '../../core/model';
import { Button, Footswitch, Icon, Knob, MenuButton, Popover, type MenuItem } from '../controls';
import { isCovered, isField, openShowroom, sheet } from '../frame/state';
import { useUsual } from '../play/useUsual';
import { ampHistoryOf, cabHistoryOf, micHistoryOf } from '../showroom/catalog';
import './board.css';
import { AMPS, AMP_MODS, CABS, COMPS, DIRTS, ECHOES, kindOf, MICS, MOTIONS, SPACES, type Kind } from './kinds';
import { heat, isEmptyPlace, MACRO, PEDALS, resolvedCab, withAmp, withCab, withDirt, withMic, withMode, withMotion, withRoute, signalPath, type Pedal } from './pedals';
import { SoundEdit, type Edit } from './soundEdit';
import { Valves } from './Valves';
import { identify, isPlaying, voiceChoices, withVoice } from './voices';

// Give Gate and the routing switch their own knob columns, retaining the phone rail and full instrument labels.
const layout = {
  '--share': 'max(60px, calc((100cqw - var(--edge) - var(--margin) - 6 * var(--between)) / 18))',
  gridTemplateColumns: 'calc(2.5 * var(--share)) repeat(2, calc(2 * var(--share))) calc(5.5 * var(--share)) repeat(3, calc(2 * var(--share)))',
  overflowX: 'auto',
  scrollbarWidth: 'none',
} as CSSProperties;

/** Keep the stomp order stable and show the live route separately for pre-amp effects. */
export function Pedalboard({ track }: { track: Track }) {
  const sound = track.patch;
  const usual = useUsual(sound);
  const turn = useTurn(track.id);
  const studio = useStudio();
  const press = (command: RemoteCommand) => studio.dispatch({ type: 'runRemote', command });
  useSwitchKeys((pedal, command) => !isEmptyPlace(sound, pedal) && press(command));

  // Share the same edit gesture for pedal knobs and model changes.
  const { bypass, dirt, shape, macros } = sound;
  const unit = (pedal: Pedal) => ({
    pedal,
    on: !bypass[pedal],
    onPress: () => press(PEDALS.find((one) => one.pedal === pedal)!.command),
  });
  const macro = (name: keyof typeof MACRO) => ({
    value: macros[MACRO[name]]!,
    usual: usual?.macros[MACRO[name]],
    onChange: (value: number) => turn.macro(MACRO[name], value),
    onEnd: turn.end,
  });
  const part = <K extends 'dirt' | 'shape'>(at: K, key: keyof Patch[K] & string) => ({
    value: sound[at][key] as number,
    usual: usual?.[at][key] as number | undefined,
    onChange: (value: number) => turn.sound((now) => ({ ...now, [at]: { ...now[at], [key]: value } })),
    onEnd: turn.end,
  });
  const band = (key: 'low' | 'mid' | 'high') => ({ ...part('shape', key), min: -1, max: 1, origin: 0, format: asBoost, off: bypass.amp });
  const ampHead = kindOf(AMPS, shape.amp);
  const ampCab = kindOf(CABS, shape.cab);
  const ampMic = kindOf(MICS, shape.mic);
  const micInactive = resolvedCab(shape) === 'direct';
  const modeled = shape.amp !== 'none' && shape.amp !== 'tape';
  const rigButton = useRef<HTMLButtonElement>(null);
  const [rigOpen, setRigOpen] = useState(false);
  const headInfo = ampHistoryOf(shape.amp);
  const cabInfo = cabHistoryOf(shape.cab);
  const micInfo = micHistoryOf(shape.mic);
  return (
    <div
      className="board"
      style={layout}
      role="group"
      aria-label="Pedalboard"
      onWheel={({ currentTarget, deltaX, deltaY }) => currentTarget.scrollBy(deltaX + deltaY, 0)}
    >
      <div
        role="status"
        aria-label="Signal chain"
        style={{
          position: 'absolute',
          bottom: 0,
          left: 0,
          right: 0,
          pointerEvents: 'none',
          font: 'var(--type-dense)',
          lineHeight: '14px',
          color: 'var(--quiet)',
          whiteSpace: 'nowrap',
          overflow: 'hidden',
          textOverflow: 'ellipsis',
        }}
      >
        {signalPath(shape.preEcho)}
      </div>
        <Instrument sound={sound} usual={usual} turn={turn} tone={macro('tone')} sustain={macro('sustain')} />
        <Unit name="Leveler" kinds={COMPS} kind={shape.comp} onChoose={(kind) => turn.step((now) => withMode(now, 'comp', kind))} {...unit('leveler')}>
          <Knob name="Gate" label="Input gate" {...part('shape', 'gate')} format={(value) => value === 0 ? 'Off' : asGain(-80 + 60 * value)} />
          <Knob name="Amount" label="Leveler amount" {...part('shape', 'squash')} off={bypass.leveler} />
        </Unit>
        {dirt.kind === 'none' ? (
          <EmptyPlace name="dirt" kinds={DIRTS} onChoose={(kind) => turn.step((now) => withDirt(now, kind))} />
        ) : (
          <Unit name="Dirt" kinds={DIRTS} kind={dirt.kind} onChoose={(kind) => turn.step((now) => withDirt(now, kind))} {...unit('dirt')}>
            <Knob name="Amount" label="Dirt amount" {...part('dirt', 'amount')} off={bypass.dirt} />
            <Knob name="Tone" label="Dirt tone" {...part('dirt', 'tone')} off={bypass.dirt} />
          </Unit>
        )}
        <Unit
          name="Amp"
          header={
            <div className="board-amp-header">
              <MenuButton
                className="board-unit-kind"
                label="Kind of amp"
                columns={2}
                items={asItems(AMPS, (kind) => turn.step((now) => withAmp(now, kind)), shape.amp)}
                style={{ flex: '1.15 1 0', minWidth: 0, maxWidth: 'none' }}
              >
                <small>Amp</small>
                <b>{ampHead.value === 'none' ? 'Add an amp' : ampHead.name}</b>
              </MenuButton>
              <MenuButton
                className="board-unit-kind"
                label="Cabinet"
                columns={2}
                items={asItems(CABS, (kind) => turn.step((now) => withCab(now, kind)), shape.cab)}
                style={{ marginLeft: 0, flex: '1 1 0', minWidth: 0, maxWidth: 'none' }}
              >
                <small>Cab</small>
                <b>{ampCab.name}</b>
              </MenuButton>
              <MenuButton
                className="board-unit-kind"
                label="Microphone"
                columns={1}
                items={asItems(MICS, (kind) => turn.step((now) => withMic(now, kind)), shape.mic)}
                style={{ marginLeft: 0, flex: '0.95 1 0', minWidth: 0, maxWidth: 'none', opacity: micInactive ? 0.55 : undefined }}
              >
                <small>Mic</small>
                <b>{ampMic.name}</b>
              </MenuButton>
              {modeled && (
                <MenuButton
                  className="board-unit-kind"
                  label="Amp modification"
                  items={asItems(AMP_MODS, (kind) => turn.step((now) => withMode(now, 'ampMod', kind)), shape.ampMod)}
                  style={{ marginLeft: 0, flex: '0.85 1 0', minWidth: 0, maxWidth: 'none' }}
                >
                  <small>Mod</small>
                  <b>{kindOf(AMP_MODS, shape.ampMod).name}</b>
                </MenuButton>
              )}
              <button
                ref={rigButton}
                type="button"
                className="board-amp-info"
                aria-label="About rig"
                title="View sourced amp, cab, and mic history"
                aria-expanded={rigOpen}
                onClick={() => setRigOpen(!rigOpen)}
              >
                Info
              </button>
              {rigOpen && (
                <Popover anchor={rigButton} label="About rig" onClose={() => setRigOpen(false)}>
                  <div style={{ display: 'grid', gap: 10, maxWidth: 320, padding: 12, font: 'var(--type-dense)' }}>
                    {headInfo && (
                      <div style={{ display: 'grid', gap: 3 }}>
                        <strong>{headInfo.name} ({headInfo.era})</strong>
                        <span>{headInfo.history}</span>
                        {modeled && <span><b>{kindOf(AMP_MODS, shape.ampMod).name}:</b> {headInfo.mods[shape.ampMod]}</span>}
                        <a href={headInfo.source.url} target="_blank" rel="noopener noreferrer" style={{ color: 'var(--lamp)' }}>
                          Source: {headInfo.source.label}
                        </a>
                      </div>
                    )}
                    {cabInfo && (
                      <div style={{ display: 'grid', gap: 3, borderTop: '1px solid var(--hair)', paddingTop: 8 }}>
                        <strong>{cabInfo.name}</strong>
                        <span>{cabInfo.history}</span>
                        <a href={cabInfo.source.url} target="_blank" rel="noopener noreferrer" style={{ color: 'var(--lamp)' }}>
                          Source: {cabInfo.source.label}
                        </a>
                      </div>
                    )}
                    {micInfo && !micInactive && (
                      <div style={{ display: 'grid', gap: 3, borderTop: '1px solid var(--hair)', paddingTop: 8 }}>
                        <strong>{micInfo.name}</strong>
                        <span>{micInfo.history}</span>
                        <a href={micInfo.source.url} target="_blank" rel="noopener noreferrer" style={{ color: 'var(--lamp)' }}>
                          Source: {micInfo.source.label}
                        </a>
                      </div>
                    )}
                    <Button
                      icon="guitar"
                      onClick={() => {
                        setRigOpen(false);
                        openShowroom('amp');
                      }}
                    >
                      Open in Showroom
                    </Button>
                  </div>
                </Popover>
              )}
            </div>
          }
          picture={<Valves heat={heat(macros[MACRO.drive]!, !bypass.amp)} isEmpty={shape.amp === 'none'} />}
          {...unit('amp')}
        >
          <Knob name="Gain" {...macro('drive')} off={bypass.amp} />
          <Knob name="Bass" {...band('low')} />
          <Knob name="Middle" {...band('mid')} />
          <Knob name="Treble" {...band('high')} />
        </Unit>
        {sound.motion === 'none' ? (
          <EmptyPlace name="motion" kinds={MOTIONS} onChoose={(kind) => turn.step((now) => withMotion(now, kind))} />
        ) : (
          <Unit name="Motion" kinds={MOTIONS} kind={sound.motion} onChoose={(kind) => turn.step((now) => withMotion(now, kind))} {...unit('motion')}>
            <Knob name="Amount" label="Motion amount" {...macro('motion')} off={bypass.motion} />
          </Unit>
        )}
        <Unit name="Echo" kinds={ECHOES} kind={shape.echoKind} onChoose={(kind) => turn.step((now) => withMode(now, 'echoKind', kind))} {...unit('echo')}>
          <Knob name="Amount" label="Echo amount" {...macro('echo')} off={bypass.echo} />
          <button
            type="button"
            aria-label="Echo and Space before amp"
            aria-pressed={shape.preEcho}
            title="Move Echo and Space before or after the amp"
            style={{ alignSelf: 'center', minWidth: 48, minHeight: 48, paddingInline: 8, color: 'inherit', font: 'var(--type-second)', border: '1px solid var(--quiet)', borderRadius: 6 }}
            onClick={() => turn.step(withRoute)}
          >
            {shape.preEcho ? 'Pre' : 'Post'}
          </button>
        </Unit>
        <Unit name="Space" kinds={SPACES} kind={shape.spaceKind} onChoose={(kind) => turn.step((now) => withMode(now, 'spaceKind', kind))} {...unit('space')}>
          <Knob name="Reverb" {...macro('space')} off={bypass.space} />
          <Knob name="Room" {...part('shape', 'room')} off={bypass.space} />
        </Unit>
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

interface UnitProps<T> {
  name: string;
  pedal: Pedal;
  on: boolean;
  onPress: () => void;
  /** What can stand here. Without it the unit is always the same thing. */
  kinds?: readonly Kind<T>[];
  kind?: T;
  onChoose?: (kind: T) => void;
  /** Optional custom header (used by Amp to display Head, Cabinet, and Mic pickers side by side). */
  header?: ReactNode;
  picture?: ReactNode;
  children: ReactNode;
}

function Unit<T extends string>({ name, pedal, on, onPress, kinds, kind, onChoose, header, picture, children }: UnitProps<T>) {
  const isNews = useNews(on);
  const chosen = kinds && kindOf(kinds, kind as T);
  return (
    <section className="board-unit" data-unit={pedal} data-off={!on || undefined} aria-label={name}>
      {picture}
      {header ??
        (chosen ? (
          <MenuButton
            className="board-unit-kind"
            label={`Kind of ${name.toLowerCase()}`}
            columns={kinds!.length > 6 ? 2 : 1}
            items={asItems(kinds!, onChoose!, kind)}
          >
            <small>{name}</small>
            <b>{chosen.value === 'none' ? `Add an ${name.toLowerCase()}` : chosen.name}</b>
          </MenuButton>
        ) : (
          <h2 className="board-unit-name">{name}</h2>
        ))}
      <div className="board-knobs">{children}</div>
      <Footswitch
        label={name}
        on={on}
        figure={PEDALS.findIndex((one) => one.pedal === pedal) + 1}
        isNews={isNews}
        onPress={onPress}
      />
    </section>
  );
}

const asItems = <T extends string>(kinds: readonly Kind<T>[], onChoose: (kind: T) => void, chosen?: T): MenuItem[] =>
  kinds.map(({ value, name, about }) => ({
    label: name,
    detail: about,
    checked: value === chosen,
    onSelect: () => value !== chosen && onChoose(value),
  }));

/** Nothing here: a dotted ring on the line, and what puts something there. */
function EmptyPlace<T extends string>({ name, kinds, onChoose }: { name: string; kinds: readonly Kind<T>[]; onChoose: (kind: T) => void }) {
  const real = kinds.filter(({ value }) => value !== 'none');
  return (
    <section className="board-empty-place" data-unit={name} aria-label={`No ${name}`}>
      <svg className="board-empty-ring" width={42} height={42} viewBox="-21 -21 42 42" aria-hidden>
        <circle r={19} pathLength={22} />
      </svg>
      <MenuButton
        icon="plus"
        label={`Add ${name}`}
        columns={real.length > 6 ? 2 : 1}
        items={real.map(({ value, name: label, about }) => ({ label, detail: about, onSelect: () => onChoose(value) }))}
      >
        <small aria-hidden>{name[0]!.toUpperCase() + name.slice(1)}</small>
        Add {name}
      </MenuButton>
    </section>
  );
}

type MacroKnob = { value: number; usual: number | undefined; onChange: (value: number) => void; onEnd: () => void };

interface InstrumentProps {
  sound: Patch;
  usual: Patch | null;
  turn: Turn;
  tone: MacroKnob;
  sustain: MacroKnob;
}

/** So many letters stand in one line in the usual size, and in the smaller one. */
const ONE_LINE = 15;
const SMALL_LINE = 21;

/** What makes the sound. Nothing to switch off, so the place of the footswitch lets it be heard. */
function Instrument({ sound, usual, turn, tone, sustain }: InstrumentProps) {
  const { catalog } = useStudio();
  const isGuest = useJam() !== null;
  const [{ voice }, second] = sound.layers as [Patch['layers'][0], Patch['layers'][0]?];
  const isDrums = voice.type === 'drums' || sound.category === 'drums';
  const choices = useMemo(() => voiceChoices(catalog, isDrums), [catalog, isDrums]);
  const current = identify(voice, catalog);
  const below = second && identify(second.voice, catalog);
  const items = choices.map((choice): MenuItem => {
    const checked = isPlaying(choice, voice, catalog);
    return {
      label: choice.name,
      detail: choice.about,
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
  });
  const isLive = voice.type === 'live';
  const name = current?.name ?? 'Your guitar';
  return (
    <section className="board-unit" data-unit="instrument" aria-label="Instrument">
      <MenuButton className="board-unit-kind" label="Choose another instrument" columns={items.length > 6 ? 2 : 1} items={items}>
        <small>
          Instrument
          {below && <span className="board-unit-more">, with {below.name.toLowerCase()}</span>}
        </small>
        <b data-long={name.length > ONE_LINE || undefined} data-longest={name.length > SMALL_LINE || undefined}>
          {name}
        </b>
      </MenuButton>
      <div className="board-knobs">
        {isLive ? (
          <>
            <Knob name="Gain" label="Input gain" min={-24} max={36} origin={0} format={asGain} {...live('gainDb')} />
            <Knob name="Gate" {...live('gate')} />
          </>
        ) : (
          <>
            <Knob name="Tone" {...tone} />
            <Knob name="Sustain" {...sustain} />
          </>
        )}
      </div>
      {isLive ? (
        <p className="board-unit-note">Your real guitar. It is heard in the desktop app only.</p>
      ) : isGuest ? (
        <p className="board-unit-note">Play a note to hear it.</p>
      ) : (
        <HearIt />
      )}
    </section>
  );
}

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
function useNews(on: boolean): boolean {
  const before = useRef(on);
  const [isNews, setNews] = useState(false);
  useEffect(() => {
    if (before.current === on) return;
    before.current = on;
    setNews(true);
    const timer = setTimeout(() => setNews(false), NEWS_MS);
    return () => clearTimeout(timer);
  }, [on]);
  return isNews;
}

/** 1 to 6 press the footswitches while the board is open. Elsewhere 1 to 3 choose the view; see `shortcuts.ts`. */
function useSwitchKeys(press: (pedal: Pedal, command: RemoteCommand) => void): void {
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.ctrlKey || event.metaKey || event.altKey || isField(event.target) || sheet.get()) return;
      const pedal = PEDALS[Number(event.key) - 1];
      if (!pedal) return;
      // The frame listens later, on the way back up, and leaves alone what has been dealt with.
      event.preventDefault();
      // Nobody means the switches behind an open menu, nor another view.
      if (!event.repeat && !isCovered()) press(pedal.pedal, pedal.command);
    };
    window.addEventListener('keydown', onKeyDown, { capture: true });
    return () => window.removeEventListener('keydown', onKeyDown, { capture: true });
  });
}
