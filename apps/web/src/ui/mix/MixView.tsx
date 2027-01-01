/** The Mix view: a strip for every track, and the main level at the right. */
import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type PointerEvent, type ReactNode } from 'react';
import type { EngineStatus, Mix, Track } from '../../core/model';
import { isSilent } from '../../core/jam';
import { useJam, useStudio, useView } from '../../core/react';
import { CATEGORY_NAMES } from '../arrange/CategoryIcon';
import { DrummerSheet, SoundSheet } from '../arrange/sheets';
import { BandPlace } from '../band/BandPlace';
import { Button, Fader, Icon, isKeyboardUser, Knob, Lamp, Meter, useReducedMotion } from '../controls';
import { dbPosition, SCALE } from '../controls/level';
import { ABOUT_TOO_LOUD, TOO_LOUD } from '../frame/meter';
import { NeckStrip } from '../frame/NeckStrip';
import { useTooLoud } from '../frame/useStatus';
import { PlayerDot, usePlayerOn } from '../jam/PlayerDot';
import { isLarger } from '../larger';
import { meaning } from '../mobile/swipe';
import { useIsPhone } from '../mobile/viewport';
import { useUsual } from '../play/useUsual';
import { onSolo, panNumber, panText, settle, volumeText, whySilent } from './values';
import './mix.css';

const SPACE = 3;
const UNITY = 0.8;
/** However few there are, strips never stand so far apart that they fall apart. How narrow they get is in mix.css. */
const MOST_PX = 328;
/** From here on mute and solo have room in one line. */
const PAIR_PX = 136;
/** Over this distance the strips fade out at an edge behind which there are more. */
const FADE_PX = 24;
/** A word from so many letters on needs smaller type in the narrowest strips, and from one more on it stands closer. */
const LONG_WORD = /\S{8}/;
const LONGEST_WORD = /\S{9}/;

export function MixView() {
  const jam = useJam();
  const isPhone = useIsPhone();
  const isCalm = useReducedMotion();
  const tracks = useView((view) => view.project.tracks);
  const armed = useView((view) => view.armed);
  const strips = useRef<HTMLDivElement>(null);

  // A mouse wheel has only one direction, and there is only one way to scroll here.
  useEffect(() => {
    const element = strips.current!;
    const wheel = (event: WheelEvent) => {
      if (event.deltaX !== 0 || event.ctrlKey || isLarger()) return;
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
      const css = getComputedStyle(element);
      const px = (name: string) => parseFloat(css.getPropertyValue(name));
      const share = Math.floor(element.clientWidth / Math.max(px('--few'), tracks.length));
      const strip = Math.max(px('--least'), Math.min(MOST_PX, share));
      desk.style.setProperty('--strip', `${strip}px`);
      // Of a width shared in whole pixels a few are left over. The last one takes them, so that there is no slit before Main.
      const rest = element.clientWidth - strip * tracks.length;
      desk.style.setProperty('--rest', `${rest > 0 && rest < tracks.length ? rest : 0}px`);
      desk.dataset.knobs = strip >= px('--beside') ? 'beside' : strip >= PAIR_PX ? 'above' : 'narrow';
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

  /** Only the strips move: `scrollIntoView` would also push the pedals of a phone, and stop short of where the strips fade. */
  const reveal = (strip: Element | null | undefined, behavior: ScrollBehavior) => {
    if (!strip) return;
    const [area, box] = [strips.current!, strip].map((one) => one.getBoundingClientRect()) as [DOMRect, DOMRect];
    const before = box.left - FADE_PX - area.left;
    const after = box.right + FADE_PX - area.right;
    if (before < 0) strips.current!.scrollBy({ left: before, behavior });
    else if (after > 0) strips.current!.scrollBy({ left: Math.min(before, after), behavior });
  };
  /**
   * A finger that sets off sideways brings the next pedal of a phone. As long as there are more strips on that side it
   * brings those, so the pedals must not hear of it: they would be quicker than the browser, which does the scrolling.
   */
  const finger = useRef({ x: 0, y: 0 });
  const keepFinger = (event: PointerEvent<HTMLElement>) => {
    const dx = event.clientX - finger.current.x;
    const { scrollLeft, scrollWidth, clientWidth } = event.currentTarget;
    const isMore = dx < 0 ? scrollLeft + clientWidth < scrollWidth - 1 : scrollLeft > 1;
    const isMouse = event.pointerType === 'mouse';
    if (isMore && !isMouse && meaning(dx, event.clientY - finger.current.y) === 'swipe') event.stopPropagation();
  };
  const isOpen = useRef(false);
  useLayoutEffect(() => {
    reveal(strips.current!.querySelector('[data-armed]'), isOpen.current && !isCalm ? 'smooth' : 'instant');
    isOpen.current = true;
  }, [armed, tracks.length]);
  const count = useRef(tracks.length);
  useEffect(() => {
    // The buttons that brought the second track are gone with it. The keyboard goes on at the strips.
    const isLeft = count.current === 1 && tracks.length === 2 && isKeyboardUser();
    if (isLeft) strips.current!.querySelector<HTMLElement>('[data-armed] .strip-name')?.focus({ preventScroll: true });
    count.current = tracks.length;
  }, [tracks.length]);

  return (
    <div className="mix">
      <h2 className="mix-title">Mix</h2>
      <div className="desk">
        <Scale />
        <div
          ref={strips}
          className="strips"
          onFocus={({ target }) => isKeyboardUser() && reveal(target.closest('.strip'), 'instant')}
          onPointerDown={({ clientX: x, clientY: y, isPrimary }) => isPrimary && (finger.current = { x, y })}
          onPointerMove={keepFinger}
        >
          {tracks.map((track) => (
            <TrackStrip key={track.id} track={track} armed={track.id === armed} silence={whySilent(tracks, track)} />
          ))}
          {tracks.length < 2 && <Next isFirst={tracks.length === 0} maySong={jam?.granted.song ?? true} />}
        </div>
        {!isSilent(jam) && <MainStrip />}
      </div>
      {/* Of the height of a phone the band would take two fifths of every fader. It plays on in Arrange. */}
      {!isPhone && <BandPlace />}
      <NeckStrip />
    </div>
  );
}

/** Until there is something to mix: what this view is for, and how it fills. */
function Next({ isFirst, maySong }: { isFirst: boolean; maySong: boolean }) {
  const [adding, setAdding] = useState<'track' | 'drummer' | null>(null);
  const close = () => setAdding(null);
  if (!maySong) return isFirst ? <p className="mix-next">This song has no tracks yet.</p> : null;
  return (
    <div className="mix-next">
      <p>{isFirst ? 'This song has no tracks yet.' : 'Each track gets a fader here.'} Add one, or a drummer.</p>
      <div>
        <Button icon="plus" edge="start" aria-label="Add a track" onClick={() => setAdding('track')}>
          Track
        </Button>
        <Button icon="plus" edge="start" aria-label="Add a drummer" onClick={() => setAdding('drummer')}>
          Drummer
        </Button>
      </div>
      {adding === 'track' && <SoundSheet track={null} onClose={close} />}
      {adding === 'drummer' && <DrummerSheet onClose={close} onAdded={close} />}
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

interface TrackStripProps {
  track: Track;
  armed: boolean;
  /** Why nothing is heard of it although it is not muted. */
  silence: string | null;
}

function TrackStrip({ track, armed, silence }: TrackStripProps) {
  const studio = useStudio();
  const { id, name, patch, mix } = track;
  const setMix = (change: Partial<Mix>) => studio.dispatch({ type: 'setMix', track: id, mix: { ...mix, ...change } });
  const end = () => studio.dispatch({ type: 'endGesture' });
  const space = patch.macros[SPACE] ?? 0;
  const usual = useUsual(patch);
  const jam = useJam();
  const player = usePlayerOn(id);
  const isFixed = jam !== null && !jam.granted.track(id);
  const about = player && player.name !== name ? player.name : patch.name === name ? CATEGORY_NAMES[patch.category] : patch.name;
  return (
    <section
      className="strip"
      aria-label={player && player.name !== name ? `${name}, played by ${player.name}` : name}
      data-armed={armed || undefined}
      data-silent={mix.mute || silence !== null || undefined}
      data-fixed={isFixed || undefined}
    >
      <h3>
        <button
          type="button"
          className="strip-name"
          aria-pressed={armed}
          title={jam ? 'Look at this track' : 'Play this track'}
          onClick={() => studio.dispatch({ type: 'armTrack', track: id })}
        >
          <Lamp on={armed} />
          {player && <PlayerDot player={player} size={26} />}
          <span>
            <b data-long={LONG_WORD.test(name) || undefined} data-longest={LONGEST_WORD.test(name) || undefined}>
              {name}
            </b>
            {silence ? (
              <small className="strip-silence">
                Silent<i>, {silence}</i>
              </small>
            ) : (
              <small>{about}</small>
            )}
          </span>
        </button>
      </h3>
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
            short={panNumber}
            onChange={(pan) => setMix({ pan: settle(Math.round(pan * 100) / 100, { at: 0, within: 0.05, from: mix.pan, byKey: isKeyboardUser() }) })}
            onEnd={end}
          />
          <Knob
            name="Space"
            label={`${name} space`}
            usual={usual?.macros[SPACE]}
            value={space}
            disabled={isFixed}
            onChange={(value) => studio.dispatch({ type: 'setMacro', track: id, index: SPACE, value: Math.round(value * 100) / 100 })}
            onEnd={end}
          />
        </div>
        <div className="strip-switches">
          <Button variant="switch" on={mix.mute} disabled={isFixed} aria-label={`Mute ${name}`} onClick={() => setMix({ mute: !mix.mute })}>
            Mute
          </Button>
          {/* A guest who may not have it is told why. */}
          <Button variant="switch" on={mix.solo} disabled={isFixed} aria-label={`Solo ${name}`} onClick={() => setMix({ solo: !mix.solo })}>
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

/** Fader and meter side by side, with the lines of the one scale behind them. The number below goes back to 0 dB. */
function Level({ label, value, disabled, onChange, onEnd, meter }: LevelProps) {
  const text = volumeText(value);
  const isChanged = !disabled && text !== volumeText(UNITY);
  /** The fader reaches over the number, see mix.css, so that a finger can set off there as well. */
  const onTap = ({ clientY, currentTarget }: PointerEvent<HTMLElement>): boolean => {
    if (clientY <= currentTarget.getBoundingClientRect().bottom) return false;
    if (isChanged) onChange(UNITY);
    return true;
  };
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
          onChange={(next) => onChange(settle(next, { at: UNITY, within: 0.012, from: value, byKey: isKeyboardUser() }))}
          onEnd={onEnd}
          onTap={onTap}
        />
        {meter}
      </div>
      {/* The fader says the same aloud. */}
      <span className="level-text" aria-hidden="true">
        {text}
        {isChanged && <Icon name="reset" size={16} />}
      </span>
    </>
  );
}

function MainStrip() {
  const studio = useStudio();
  const jam = useJam();
  const volume = useView((view) => view.project.masterVolume);
  const tracks = useView((view) => view.project.tracks);
  const alone = onSolo(tracks);
  const isTooLoud = useTooLoud();
  const hearAll = () => {
    for (const { id, mix } of tracks) if (mix.solo) studio.dispatch({ type: 'setMix', track: id, mix: { ...mix, solo: false } });
  };
  return (
    <section className="strip main" aria-label="Main volume">
      <h3 className="strip-name">
        <span>
          <b>Main</b>
          {alone === null && (
            <small data-loud={isTooLoud || undefined} title={isTooLoud ? ABOUT_TOO_LOUD : undefined}>
              {isTooLoud ? TOO_LOUD : jam ? 'Only for you' : 'All tracks'}
            </small>
          )}
        </span>
      </h3>
      {/* The track on solo may be out of sight. Main never is. */}
      {alone !== null && (
        <Button variant="switch" on aria-label={`Solo on ${alone}`} title="Hear all tracks again" onClick={hearAll}>
          Solo
        </Button>
      )}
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
