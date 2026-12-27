/** The Mix view: a strip for every track, and the main level at the right. */
import { useEffect, useLayoutEffect, useRef, type CSSProperties, type ReactNode } from 'react';
import type { EngineStatus, Mix, Track } from '../../core/model';
import { isSilent } from '../../core/jam';
import { useJam, useStudio, useView } from '../../core/react';
import { CATEGORY_NAMES } from '../arrange/CategoryIcon';
import { volumeText } from '../arrange/TrackHeaders';
import { BandPlace } from '../band/BandPlace';
import { Button, Fader, Knob, Meter } from '../controls';
import { dbPosition, SCALE } from '../controls/level';
import { NeckStrip } from '../frame/NeckStrip';
import { PlayerDot, usePlayerOn } from '../jam/PlayerDot';
import './mix.css';

const SPACE = 3;
const UNITY = 0.8;
/** From one strip to the next: two fingers side by side at least, and never so far that they fall apart. */
const STRIP_PX = { least: 96, most: 324 };
/** From here on the knobs, mute and solo stand in a column beside the fader; otherwise all strips have them over and under it. */
const BESIDE_PX = 184;
/** By this much the knobs over a fader reach into the next strip, in the room before its text. */
const OVERHANG_PX = 20;
/** From here on mute and solo have room in one line. */
const PAIR_PX = 132;

/** Lets the finger rest on a value that matters while passing over it. */
const settle = (value: number, at: number, within: number): number => (Math.abs(value - at) < within ? at : value);

export const panText = (pan: number): string => {
  const amount = Math.round(Math.abs(pan) * 100);
  return amount === 0 ? 'Centre' : `${amount} ${pan < 0 ? 'left' : 'right'}`;
};

export function MixView() {
  const jam = useJam();
  const tracks = useView((view) => view.project.tracks);
  const armed = useView((view) => view.armed);
  const strips = useRef<HTMLDivElement>(null);

  // A mouse wheel has only one direction, and there is only one way to scroll here.
  useEffect(() => {
    const element = strips.current!;
    const wheel = (event: WheelEvent) => {
      if (event.deltaX !== 0 || event.ctrlKey) return;
      element.scrollLeft += event.deltaY;
      event.preventDefault();
    };
    element.addEventListener('wheel', wheel, { passive: false });
    return () => element.removeEventListener('wheel', wheel);
  }, []);

  // The strips share the width. What does not fit fades out at the edge.
  useLayoutEffect(() => {
    const element = strips.current!;
    const desk = element.parentElement!;
    const mark = () => {
      const { scrollLeft, scrollWidth, clientWidth } = element;
      desk.toggleAttribute('data-scrolls', scrollWidth > clientWidth + 1);
      element.toggleAttribute('data-before', scrollLeft > 1);
      element.toggleAttribute('data-after', scrollLeft + clientWidth < scrollWidth - 1);
    };
    const fit = () => {
      const count = Math.max(1, tracks.length);
      const beside = Math.floor(element.clientWidth / count);
      const share = beside >= BESIDE_PX ? beside : Math.floor((element.clientWidth - OVERHANG_PX) / count);
      const strip = Math.max(STRIP_PX.least, Math.min(STRIP_PX.most, share));
      desk.style.setProperty('--strip', `${strip}px`);
      desk.dataset.knobs = strip >= BESIDE_PX ? 'beside' : strip >= PAIR_PX ? 'above' : 'narrow';
      mark();
    };
    const observer = new ResizeObserver(fit);
    observer.observe(element);
    element.addEventListener('scroll', mark, { passive: true });
    fit();
    return () => {
      observer.disconnect();
      element.removeEventListener('scroll', mark);
    };
  }, [tracks.length]);

  return (
    <div className="mix">
      <div className="desk">
        <Scale />
        <div className="strips" ref={strips}>
          {tracks.length === 0 && <p className="mix-empty">{jam ? 'This song has no tracks yet.' : 'This song has no tracks yet. Add one in Arrange.'}</p>}
          {tracks.map((track) => (
            <TrackStrip key={track.id} track={track} armed={track.id === armed} />
          ))}
        </div>
        {!isSilent(jam) && <MainStrip />}
      </div>
      <BandPlace />
      <NeckStrip />
    </div>
  );
}

/** Where a level stands on every fader, meter and line. */
const atLevel = (db: number): CSSProperties => ({ '--db': dbPosition(db) }) as CSSProperties;

/** One scale serves all strips. */
function Scale() {
  return (
    <div className="mix-scale" aria-hidden="true">
      {SCALE.map((db) => (
        <span key={db} style={atLevel(db)}>
          {db < 0 ? `−${-db}` : db}
        </span>
      ))}
    </div>
  );
}

const trackPeak = (status: EngineStatus, id: number): number => {
  for (const meter of status.tracks) if (meter.id === id) return meter.peak;
  return 0;
};

function TrackStrip({ track, armed }: { track: Track; armed: boolean }) {
  const studio = useStudio();
  const { id, name, patch, mix } = track;
  const setMix = (change: Partial<Mix>) => studio.dispatch({ type: 'setMix', track: id, mix: { ...mix, ...change } });
  const end = () => studio.dispatch({ type: 'endGesture' });
  const space = patch.macros[SPACE] ?? 0;
  const jam = useJam();
  const player = usePlayerOn(id);
  const isFixed = jam !== null && !jam.granted.track(id);
  return (
    <section
      className="strip"
      aria-label={player && player.name !== name ? `${name}, played by ${player.name}` : name}
      data-armed={armed || undefined}
      data-silent={mix.mute || undefined}
      data-fixed={isFixed || undefined}
    >
      <button
        type="button"
        className="strip-name"
        aria-pressed={armed}
        title={jam ? 'Look at this track' : 'Play this track with your guitar'}
        onClick={() => studio.dispatch({ type: 'armTrack', track: id })}
      >
        {player && <PlayerDot player={player} size={26} />}
        <span>
          <b>{name}</b>
          <small>{player && player.name !== name ? player.name : patch.name === name ? CATEGORY_NAMES[patch.category] : patch.name}</small>
        </span>
      </button>
      <Level
        label={`${name} volume`}
        value={mix.volume}
        disabled={isFixed}
        onChange={(volume) => setMix({ volume })}
        onEnd={end}
        meter={<Meter channels={1} read={(status) => trackPeak(status, id)} />}
      />
      <div className="strip-side">
        <div className="strip-knobs">
          <Knob
            name="Pan"
            label={`${name} pan`}
            min={-1}
            max={1}
            origin={0}
            usual={0}
            value={mix.pan}
            disabled={isFixed}
            format={panText}
            onChange={(pan) => setMix({ pan: settle(Math.round(pan * 100) / 100, 0, 0.05) })}
            onEnd={end}
          />
          <Knob
            name="Space"
            label={`${name} space`}
            value={space}
            disabled={isFixed}
            onChange={(value) => studio.dispatch({ type: 'setMacro', track: id, index: SPACE, value: Math.round(value * 100) / 100 })}
            onEnd={end}
          />
        </div>
        <div className="strip-switches">
        <Button className="strip-mute" variant="switch" on={mix.mute} disabled={isFixed} aria-label={`Mute ${name}`} onClick={() => setMix({ mute: !mix.mute })}>
          Mute
        </Button>
        <Button variant="switch" on={mix.solo} disabled={jam !== null && !jam.granted.song} aria-label={`Solo ${name}`} onClick={() => setMix({ solo: !mix.solo })}>
          Solo
        </Button>
        </div>
      </div>
    </section>
  );
}

interface LevelProps {
  label: string;
  value: number;
  disabled?: boolean;
  onChange: (value: number) => void;
  onEnd: () => void;
  meter: ReactNode;
}

/** Fader and meter side by side, with the lines of the one scale behind them. */
function Level({ label, value, disabled, onChange, onEnd, meter }: LevelProps) {
  return (
    <>
      <div className="strip-level">
          {SCALE.map((db) => (
            <i key={db} style={atLevel(db)} />
          ))}
          <Fader
            label={label}
            look="level"
            value={value}
            disabled={disabled}
            defaultValue={UNITY}
            bubble={false}
            format={volumeText}
            onChange={(next) => onChange(settle(next, UNITY, 0.012))}
            onEnd={onEnd}
          />
          {meter}
      </div>
      <output className="level-text">{volumeText(value)}</output>
    </>
  );
}

function MainStrip() {
  const studio = useStudio();
  const volume = useView((view) => view.project.masterVolume);
  return (
    <section className="strip main" aria-label="Main volume">
      <h2 className="strip-name">
        <span>
          <b>Main</b>
          <small>All tracks</small>
        </span>
      </h2>
      <Level
        label="Main volume"
        value={volume}
        onChange={(next) => studio.dispatch({ type: 'setMaster', volume: next })}
        onEnd={() => studio.dispatch({ type: 'endGesture' })}
        meter={<Meter channels={2} read={(status, channel) => status.masterPeak[channel] ?? 0} />}
      />
    </section>
  );
}
