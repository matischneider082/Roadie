import { useEffect, useEffectEvent, useRef, useState } from 'react';
import { useView } from '../../core/react';
import { useNoticeClass, type Beside } from '../frame/Notice';
import { surface } from '../frame/state';
import { isSearching } from '../play/songs';
import { useSelection } from '../selection';
import './board.css';
import { playShows, pressed } from './pedals';

const SHOWN_MS = 2200;

/**
 * Says what a footswitch has switched, in every view, while the board is not there to be seen. In the second
 * row, where the other notices are.
 */
export function PedalNotice({ beside }: { beside: Beside }) {
  const className = useNoticeClass(beside);
  const sound = useView((view) => {
    const track = view.project.tracks.find(({ id }) => id === view.armed);
    return track ? { of: `${track.id} ${track.patch.id}`, patch: track.patch } : null;
  });
  const isTuning = useView((view) => view.tuner);
  const isPlaying = useSelection((selection) => selection.view === 'play');
  const learning = surface.use() === 'learn';
  const isCovered = isSearching.use() || beside !== null || learning;
  const isSeen = playShows.use() === 'board' && isPlaying && !isTuning && !isCovered;
  const before = useRef(sound);
  const [news, setNews] = useState<{ text: string } | null>(null);
  const compare = useEffectEvent(() => {
    const was = before.current;
    before.current = sound;
    const text = sound && was?.of === sound.of && pressed(was.patch.bypass, sound.patch);
    if (text) setNews(isSeen ? null : { text });
  });
  useEffect(() => compare(), [sound]);
  useEffect(() => {
    if (!news) return;
    const timer = setTimeout(() => setNews(null), SHOWN_MS);
    return () => clearTimeout(timer);
  }, [news]);
  return <div role="status">{news && !isSeen && <p className={`${className} pedal-notice`}>{news.text}</p>}</div>;
}
