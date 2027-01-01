import { useEffect, useRef, useState, useSyncExternalStore, type CSSProperties } from 'react';
import { askAgain } from '../../core/instruments';
import { useJam, useStudio, useView } from '../../core/react';
import type { Action, Patch, Track } from '../../core/model';
import { Button, type IconName } from '../controls';
import { usePlayerOn } from '../jam/PlayerDot';
import { isLostOn, keepSound, lostChanges } from './chooseSound';
import { Naming } from './Naming';
import { isChanged, recordingsIn } from './shelves';
import { useIsFixed } from './useIsFixed';
import { useAbsent, useLoading } from './useLoading';
import { useUsual } from './useUsual';

interface Deed {
  label: string;
  /** Where there is little room. */
  short?: string;
  icon?: IconName;
  act: () => void;
}
interface Said {
  what: 'look' | 'unheard' | 'lost' | 'changed' | 'stand-in';
  full: string;
  short?: string;
  deeds?: Deed[];
}

/** How long putting changes back is on offer, in milliseconds. */
const OFFER_MS = 10_000;

interface SoundLineProps {
  track: Track;
  /** What the sound is for, or what to play with it. */
  text: string;
  /** What to do with it in the pinned song, for when there is no room for that further up. */
  hint: string | null;
}

/** Under the name of a sound: usually what it is for, but first of all whatever is out of the ordinary with it. */
export function SoundLine({ track, text, hint }: SoundLineProps) {
  const [naming, setNaming] = useState<string | null>(null);
  const line = useRef<HTMLDivElement>(null);
  const said = useSaid(track, setNaming);
  const share = useLoading(track.patch, true);
  const named = useView((view) => view.mySounds.find(({ id }) => id === naming));
  const lost = lostChanges.use();
  useEffect(() => {
    if (!lost) return;
    // Not from under somebody's finger.
    const timer = setInterval(() => line.current?.matches(':hover, :focus-within') || lostChanges.set(null), OFFER_MS);
    return () => clearInterval(timer);
  }, [lost]);
  // What is on its way comes before what can be said about it.
  const isLoading = share !== null && (!said || said.what === 'changed' || said.what === 'stand-in');
  const absent = useAbsent(track.patch);
  const recording = useRecordingName(absent?.id);
  return (
    <div ref={line} className="sound-line">
      {isLoading ? <Loading sound={track.patch} share={share} /> : said ? <Statement {...said} /> : (
        <p className="sound-state" data-says="about" title={absent ? `${hint ?? text} Roadie does not have the ${recording} here.` : hint ?? text}>
          <span className="sound-blurb">
            {absent && <><b className="in-full">You hear a stand-in. </b><b className="in-short">Stand-in. </b></>}
            {text}
          </span>
          {hint && <span className="sound-hint">{hint}</span>}
        </p>
      )}
      {named && <Naming sound={named} anchor={line} onClose={() => setNaming(null)} />}
    </div>
  );
}

function Statement({ what, full, short, deeds = [] }: Said) {
  return (
    <p className={`sound-state${what === 'unheard' ? ' sound-unheard' : ''}`} data-says={what} role="status">
      <Words full={full} short={short} />
      {deeds.map(({ label, short, icon, act }) => (
        <Button key={label} icon={icon} aria-label={label} onClick={act}>
          <Words full={label} short={short} />
        </Button>
      ))}
    </p>
  );
}

function Words({ full, short }: { full: string; short?: string }) {
  // A second sentence goes to the next line as a whole, if it goes there at all.
  const [first, ...more] = full.split(/(?<=\.) /);
  return (
    <>
      <span className={short && 'in-full'}>
        {first} {more.map((sentence) => <span key={sentence}>{sentence}</span>)}
      </span>
      {short && <span className="in-short">{short}</span>}
    </>
  );
}

/** The first of these that is so, or null. */
function useSaid(track: Track, name: (id: string | null) => void): Said | null {
  const studio = useStudio();
  const jam = useJam();
  const { id, patch } = track;
  const isFixed = useIsFixed(id);
  const player = usePlayerOn(id);
  const silent = unheard(useView((view) => view.project.tracks), track);
  const isOwn = useView((view) => view.mySounds.some((sound) => sound.id === patch.id));
  const usual = useUsual(patch);
  const lost = lostChanges.use();
  const absent = useAbsent(patch);
  const recording = useRecordingName(absent?.id);
  const act = (...deeds: Action[]) => [...deeds, { type: 'endGesture' } as const].forEach((deed) => studio.dispatch(deed));
  const isOther = usual !== null && isChanged(patch, usual);
  // The same sound was chosen again, and undo has brought them back.
  const isBack = lost?.sound.id === patch.id && isOther;

  if (isFixed) return { what: 'look', full: `${player ? `${player.name}’s track.` : 'This track belongs to the song.'} You can look, not change.` };
  if (silent) {
    // Whose track is on solo is for the host to say.
    const isMine = !jam || track.mix.mute;
    return { what: 'unheard', full: silent.why, short: silent.short, deeds: isMine ? [{ label: silent.way, act: () => act(...silent.deeds) }] : [] };
  }
  if (isLostOn(track, lost) && !isBack) {
    const putBack = () => {
      act({ type: 'setSound', track: id, patch: lost.sound });
      lostChanges.set(null);
    };
    return {
      what: 'lost',
      full: `Your changes to ${lost.sound.name} are gone.`,
      short: 'Your changes are gone.',
      deeds: [{ label: 'Put them back', short: 'Put back', icon: 'undo', act: putBack }],
    };
  }
  if (isOther) {
    const keep: Deed = { label: isOwn ? 'Save changes' : 'Keep this sound', short: isOwn ? 'Save' : 'Keep', icon: 'keep', act: () => name(keepSound(studio, patch)) };
    const putBack: Deed = { label: 'Put back', icon: 'reset', act: () => act({ type: 'endGesture' }, { type: 'setSound', track: id, patch: usual }) };
    return { what: 'changed', full: 'Changed.', deeds: jam ? [putBack] : [keep, putBack] };
  }
  // When Roadie has none of it, nothing has gone wrong and nothing can be done. A few words before the description say so.
  if (!absent || absent.why === 'none') return null;
  return {
    what: 'stand-in',
    full: absent.why === 'noRoom'
      ? `This browser has no room for the ${recording}. You hear a stand-in.`
      : `The ${recording} did not arrive. You hear a stand-in.`,
    short: 'You hear a stand-in.',
    deeds: absent.why === 'noRoom' ? [] : [{ label: 'Try again', icon: 'reset', act: () => askAgain(recordingsIn(patch)) }],
  };
}

function useRecordingName(id: string | undefined): string {
  const { instruments } = useStudio().catalog;
  const name = instruments.find((one) => one.id === id)?.name;
  return name ? `${name} recording` : 'recording';
}

/** Why nothing is heard of this track whatever one plays, and the way out. */
export function unheard(tracks: readonly Track[], track: Track): { why: string; short?: string; way: string; deeds: Action[] } | null {
  const changed = ({ id, mix }: Track, change: Partial<Track['mix']>): Action => ({ type: 'setMix', track: id, mix: { ...mix, ...change } });
  if (track.mix.mute) return { why: 'This track is muted.', way: 'Unmute', deeds: [changed(track, { mute: false })] };
  const alone = tracks.filter(({ mix }) => mix.solo);
  if (!alone.length || track.mix.solo) return null;
  return {
    why: `${alone[0]!.name} is on solo, so this track is silent.`,
    short: 'This track is silent.',
    way: 'End solo',
    deeds: alone.map((one) => changed(one, { solo: false })),
  };
}

function Loading({ sound, share }: { sound: Patch; share: number }) {
  // A missing or completed layer can hand off to another without changing the percentage.
  const studio = useStudio();
  const loading = useSyncExternalStore(studio.subscribe, () =>
    recordingsIn(sound).find((id) => studio.instruments.get(id)?.state === 'loading'));
  // Keep the full instrument name available even when a narrow screen shows only progress.
  const name = studio.catalog.instruments.find((one) => one.id === loading)?.name;
  const detail = `Loading ${name ?? 'the recordings'}. You can play a stand-in now.`;
  const percent = Math.round(share * 100);
  return (
    <p className="sound-loading" role="progressbar" aria-valuenow={percent} aria-label={detail} title={detail}>
      <span className="loading-detail">{detail}</span>
      <span className="loading-progress">Loading {percent}%</span>
      <i style={{ '--share': share } as CSSProperties} />
    </p>
  );
}
