import { useEffect, useRef, useState, type ReactNode } from 'react';
import { useStudio, useView } from '../../core/react';
import type { Patch, Track } from '../../core/model';
import { Button, MenuButton, Row, type IconName, type RowProps } from '../controls';
import { RoadiePick } from '../ai/Pick';
import { askPage } from '../ai/state';
import { askPanel } from '../store';
import { keepSound } from './chooseSound';
import { lately } from './lately';
import { MoveSounds } from './MoveSounds';
import { Naming } from './Naming';
import { isChanged, shownSounds } from './shelves';
import { presetLink } from '../../core/presetShare';
import { SoundTile } from './SoundTile';
import { useListKeys } from './useListKeys';

/** What the player comes back to: the sounds they kept, to play, rename, share and delete, and those they played lately. */
export function MySounds({ track, onChoose }: { track: Track; onChoose: ((id: string) => void) | null }) {
  const studio = useStudio();
  const mySounds = useView((view) => view.mySounds);
  const list = useRef<HTMLDivElement>(null);
  /** The sound whose name is being typed. A new one starts like that. */
  const [naming, setNaming] = useState<string | null>(null);
  const [deleted, setDeleted] = useState<{ sound: Patch; place: number } | null>(null);
  const [restored, setRestored] = useState<string | null>(null);
  const [isMoving, setMoving] = useState(false);
  /** As they were when the shelf was opened. A sound that is tapped does not jump to the front. */
  const [before] = useState(lately.get);

  const { patch } = track;
  const own = mySounds.find(({ id }) => id === patch.id);
  const isNew = !own;
  const hasNews = isNew || isChanged(patch, own);
  const isEmpty = mySounds.length === 0 && !deleted;
  const played = before.flatMap((id) => studio.catalog.patches.find((sound) => sound.id === id) ?? []);
  const others = played.some(({ id }) => id !== patch.id) ? played : [];
  const ids = [...mySounds, ...others].map(({ id }) => id);
  const { stop, keys } = useListKeys(ids, patch.id);
  const shown = ids.join('\n');
  useEffect(() => shownSounds.set({ shelf: 'mine', sounds: shown.split('\n') }), [shown]);
  useEffect(() => {
    if (restored) list.current!.querySelector<HTMLElement>(`[data-id="${restored}"]`)?.focus();
  }, [restored]);

  /** What gets a new place in the list gets a name of its own next. */
  const save = (sound: Patch) => setNaming(keepSound(studio, sound));
  const remove = (sound: Patch, place: number) => {
    studio.dispatch({ type: 'deleteSound', id: sound.id });
    setRestored(null);
    setDeleted({ sound, place });
  };
  const putBack = (sound: Patch) => {
    setRestored(keepSound(studio, sound));
    setDeleted(null);
  };

  const tiles = mySounds.map((sound, place) => (
    <OwnTile
      key={sound.id}
      sound={sound}
      isCurrent={sound.id === patch.id}
      isNaming={sound.id === naming}
      isStop={sound.id === stop}
      onChoose={onChoose}
      onName={(open) => setNaming(open ? sound.id : null)}
      onCopy={() => save({ ...(sound.id === patch.id ? patch : sound), id: '' })}
      onDelete={() => remove(sound, place)}
    />
  ));
  if (deleted) {
    tiles.splice(
      deleted.place,
      0,
      // It stands where the focus was a moment ago.
      <ActionTile key="deleted" icon="undo" autoFocus onClick={() => putBack(deleted.sound)}>
        Put back {deleted.sound.name}
      </ActionTile>,
    );
  }
  return (
    <div ref={list} className="mine" {...keys}>
      {isEmpty ? (
        <div className="shelf-empty">
          <p>
            <b>No sounds of your own yet.</b> Move the sliders until a sound is yours, then keep it here.
          </p>
          <div>
            <Button icon="keep" edge="start" onClick={() => save(patch)}>
              Keep this sound
            </Button>
            <Button picture={<RoadiePick size={34} />} onClick={() => { askPage.set('ask'); askPanel.set(true); }}>
              Sound design
            </Button>
          </div>
        </div>
      ) : (
        <div className="sound-tiles own" role="group" aria-label="My sounds">
          <ActionTile icon="keep" disabled={!hasNews} onClick={() => save(patch)}>
            {isNew ? 'Keep this sound' : 'Save changes'}
          </ActionTile>
          {tiles}
        </div>
      )}
      {others.length > 0 && (
        <section aria-label="Played lately">
          <h2>Played lately</h2>
          <div className="sound-tiles">
            {others.map((sound) => (
              <SoundTile key={sound.id} sound={sound} isCurrent={sound.id === patch.id} tabIndex={sound.id === stop ? 0 : -1} onChoose={onChoose} />
            ))}
          </div>
        </section>
      )}
      <Button className="move-sounds" icon="folder" edge="start" onClick={() => setMoving(true)}>
        Back up or move sounds
      </Button>
      {isMoving && <MoveSounds onClose={() => setMoving(false)} />}
    </div>
  );
}

interface OwnTileProps {
  sound: Patch;
  isCurrent: boolean;
  isNaming: boolean;
  /** Whether the Tab key stops here; see `useListKeys`. */
  isStop: boolean;
  onChoose: ((id: string) => void) | null;
  onName: (open: boolean) => void;
  onCopy: () => void;
  onDelete: () => void;
}

/** Keep sharing limited to sounds on the player’s own device. */
function OwnTile({ sound, isCurrent, isNaming, isStop, onChoose, onName, onCopy, onDelete }: OwnTileProps) {
  const studio = useStudio();
  const tile = useRef<HTMLDivElement>(null);
  const [shareNotice, setShareNotice] = useState('');
  // Guest links would point at somebody else’s session instead of a local player.
  const copyLink = async () => {
    if (studio.jam) return;
    try {
      await navigator.clipboard.writeText(presetLink(sound, location.href));
      setShareNotice('Sound settings link copied.');
    } catch {
      setShareNotice('Could not copy a link. Share as a file instead.');
    }
  };
  useEffect(() => {
    if (isNaming) void tile.current?.scrollIntoView({ block: 'nearest' });
  }, [isNaming]);
  return (
    <div ref={tile} className="own-tile" data-current={isCurrent || undefined}>
      <SoundTile sound={sound} isCurrent={isCurrent} tabIndex={isStop ? 0 : -1} onChoose={onChoose} />
      <MenuButton
        icon="more"
        label={`More for ${sound.name}`}
        tabIndex={isStop ? 0 : -1}
        items={[
          { label: 'Rename', icon: 'pencil', onSelect: () => onName(true) },
          { label: 'Make a copy', icon: 'duplicate', onSelect: onCopy },
          { label: 'Share as a file', icon: 'share', onSelect: () => studio.shareSounds([sound.id]) },
          ...(!studio.jam ? [{ label: 'Copy sound link', icon: 'share' as const, onSelect: () => void copyLink() }] : []),
          { label: 'Delete', icon: 'trash', danger: true, onSelect: onDelete },
        ]}
      />
      {shareNotice && <span role="status" className="hint">{shareNotice}</span>}
      {isNaming && <Naming sound={sound} anchor={tile} onClose={() => onName(false)} />}
    </div>
  );
}

/** Something to do rather than a sound to play, so it has a glyph. */
function ActionTile({ children, ...rest }: RowProps & { icon: IconName; children: ReactNode }) {
  return <Row {...rest}>{children}</Row>;
}
