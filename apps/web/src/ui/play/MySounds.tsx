import { useEffect, useRef, useState, type ReactNode, type RefObject } from 'react';
import { useStudio, useView } from '../../core/react';
import type { Patch, Track } from '../../core/model';
import { Button, MenuButton, Popover, Row, useDraft, type IconName } from '../controls';
import { askPage } from '../ai/state';
import { askPanel } from '../store';
import { isChanged } from './shelves';
import { presetLink } from '../../core/presetShare';
import { SoundTile } from './SoundTile';

/** The sounds the player kept: play, rename, share, delete, and get more. */
export function MySounds({ track, onChoose }: { track: Track; onChoose: (id: string) => void }) {
  const studio = useStudio();
  const mySounds = useView((view) => view.mySounds);
  /** The sound whose name is being typed. A new one starts like that. */
  const [naming, setNaming] = useState<string | null>(null);
  const [deleted, setDeleted] = useState<{ sound: Patch; place: number } | null>(null);

  const { patch } = track;
  const own = mySounds.find(({ id }) => id === patch.id);
  const isNew = !own;
  const hasNews = isNew || isChanged(patch, own);
  /** What gets a new place in the list gets a name of its own next. */
  const save = (sound: Patch) => {
    const before = new Set(mySounds.map(({ id }) => id));
    studio.dispatch({ type: 'saveSound', patch: sound });
    const added = studio.view.mySounds.find(({ id }) => !before.has(id));
    if (added) setNaming(added.id);
  };
  const remove = (sound: Patch, place: number) => {
    studio.dispatch({ type: 'deleteSound', id: sound.id });
    setDeleted({ sound, place });
  };
  const putBack = (sound: Patch) => {
    studio.dispatch({ type: 'saveSound', patch: sound });
    setDeleted(null);
  };

  if (mySounds.length === 0 && !deleted) {
    return (
      <div className="shelf-empty">
        <p>
          <b>No sounds of your own yet.</b> Move the sliders until a sound is yours, then keep it here.
        </p>
        <div>
          <Button icon="keep" onClick={() => save(patch)}>
            Keep this sound
          </Button>
          <Button icon="speech" onClick={() => { askPage.set('ask'); askPanel.set(true); }}>
            Sound design
          </Button>
          <ImportButton />
        </div>
      </div>
    );
  }
  const tiles = mySounds.map((sound, place) => (
    <OwnTile
      key={sound.id}
      sound={sound}
      isCurrent={sound.id === patch.id}
      isNaming={sound.id === naming}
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
      <ActionTile key="deleted" icon="undo" onClick={() => putBack(deleted.sound)}>
        Put back {deleted.sound.name}
      </ActionTile>,
    );
  }
  return (
    <div className="sound-tiles own">
      <ActionTile icon="keep" disabled={!hasNews} onClick={() => save(patch)}>
        {isNew ? 'Keep this sound' : 'Save changes'}
      </ActionTile>
      {tiles}
      <ImportButton asTile />
      {mySounds.length > 0 && (
        <ActionTile icon="share" onClick={() => studio.shareSounds()}>
          Share all as a file
        </ActionTile>
      )}
    </div>
  );
}

interface OwnTileProps {
  sound: Patch;
  isCurrent: boolean;
  isNaming: boolean;
  onChoose: (id: string) => void;
  onName: (open: boolean) => void;
  onCopy: () => void;
  onDelete: () => void;
}

/** Keep sharing limited to sounds on the player’s own device. */
function OwnTile({ sound, isCurrent, isNaming, onChoose, onName, onCopy, onDelete }: OwnTileProps) {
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
      <SoundTile sound={sound} isCurrent={isCurrent} onChoose={onChoose} />
      <MenuButton
        icon="more"
        label={`More for ${sound.name}`}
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

function Naming({ sound, anchor, onClose }: { sound: Patch; anchor: RefObject<HTMLElement | null>; onClose: () => void }) {
  const studio = useStudio();
  const field = useRef<HTMLInputElement>(null);
  const draft = useDraft(sound.name, (text) => {
    const name = text.trim();
    if (name && name !== sound.name) studio.dispatch({ type: 'renameSound', id: sound.id, name });
  });
  useEffect(() => {
    // The popover takes the focus when it opens; this comes after.
    const timer = setTimeout(() => field.current?.focus());
    return () => clearTimeout(timer);
  }, []);
  return (
    <Popover anchor={anchor} label="Name of the sound" className="naming" onClose={onClose}>
      <label>
        Name
        <input
          {...draft}
          ref={field}
          className="text-field"
          maxLength={40}
          spellCheck={false}
          onKeyDown={(event) => {
            draft.onKeyDown(event);
            if (event.key === 'Enter') onClose();
          }}
        />
      </label>
      <Button variant="answer" onClick={onClose}>
        Done
      </Button>
    </Popover>
  );
}

interface ActionTileProps {
  icon: IconName;
  disabled?: boolean;
  onClick: () => void;
  children: ReactNode;
}

/** Something to do rather than a sound to play, so it has a glyph. */
function ActionTile({ icon, disabled, onClick, children }: ActionTileProps) {
  return (
    <Row icon={icon} disabled={disabled} onClick={onClick}>
      {children}
    </Row>
  );
}

function ImportButton({ asTile }: { asTile?: boolean }) {
  const studio = useStudio();
  const picker = useRef<HTMLInputElement>(null);
  const pick = () => picker.current?.click();
  return (
    <>
      {asTile ? (
        <ActionTile icon="folder" onClick={pick}>
          Import sounds
        </ActionTile>
      ) : (
        <Button icon="folder" onClick={pick}>
          Import sounds
        </Button>
      )}
      <input
        ref={picker}
        type="file"
        hidden
        accept=".json,application/json"
        aria-label="Sound file"
        onChange={(event) => {
          const file = event.currentTarget.files?.[0];
          if (file) void studio.importSounds(file);
          event.currentTarget.value = '';
        }}
      />
    </>
  );
}
