import { useEffect, useEffectEvent, useRef, useState } from 'react';
import { useView } from '../../core/react';
import { useNoticeClass, type Beside } from '../frame/Notice';
import { surface } from '../frame/state';
import { isSearching } from '../play/songs';
import { useSelection } from '../selection';
import './board.css';
import { boardSays, haveLamps, playShows, pressed, type PedalNews } from './pedals';

const SHOWN_MS = 2200;

/**
 * Says what a footswitch has switched, in every view, in the second row, where the other notices are. While the board
 * is there to be seen, its lamps say it to the eye, so then the words are only for those who listen.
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
  const [news, setNews] = useState<(PedalNews & { wasSeen: boolean }) | null>(null);
  const tell = useEffectEvent((one: PedalNews) => setNews({ ...one, wasSeen: isSeen }));
  const compare = useEffectEvent(() => {
    const was = before.current;
    before.current = sound;
    if (!sound || was?.of !== sound.of) return;
    const text = pressed(was.patch.bypass, sound.patch);
    if (text) tell({ text, hasLamp: haveLamps(was.patch.bypass, sound.patch) });
  });
  useEffect(() => compare(), [sound]);
  const said = boardSays.use();
  useEffect(() => {
    if (!said) return;
    tell(said);
    boardSays.set(null);
  }, [said]);
  useEffect(() => {
    if (!news) return;
    const timer = setTimeout(() => setNews(null), SHOWN_MS);
    return () => clearTimeout(timer);
  }, [news]);
  const isShown = news !== null && !(news.hasLamp && (isSeen || news.wasSeen));
  return <div role="status">{news && <p className={isShown ? `${className} pedal-notice` : 'pedal-word'}>{news.text}</p>}</div>;
}
