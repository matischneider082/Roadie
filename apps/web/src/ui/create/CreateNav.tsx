import { useRef, type ReactNode } from 'react';
import { useStudio } from '../../core/react';
import { RoadiePick } from '../ai/Pick';
import { Icon, type IconName } from '../controls';
import { goAsk, openShowroom, sheet, showView, toggleTuner } from '../frame/state';
import { useViewNames } from '../frame/viewNames';
import { SessionButton } from '../jam/SessionButton';
import { askPanel } from '../store';

/** The ways to go, down the left side of Create. Everything here is a place that the rest of the app has too. */
export function CreateNav() {
  const studio = useStudio();
  const asking = askPanel.use();
  const songsOpen = sheet.use() === 'songs';
  const nav = useRef<HTMLElement>(null);
  useViewNames(nav, '[aria-current=page]');
  return (
    <nav ref={nav} className="create-nav" aria-label="Roadie">
      <Group>
        <Way icon="sparkle" isHere onClick={() => showView(studio, 'create')}>
          Create
        </Way>
      </Group>
      <Group label="Studio">
        <Way icon="guitar" onClick={() => showView(studio, 'play')}>
          Play
        </Way>
        <Way icon="layers" onClick={() => showView(studio, 'arrange')}>
          Arrange
        </Way>
        <Way icon="sliders" onClick={() => showView(studio, 'mix')}>
          Mix
        </Way>
      </Group>
      <Group label="Gear">
        <Way icon="guitar" opens onClick={() => openShowroom()}>
          Showroom
        </Way>
        <Way icon="tuningFork" opens onClick={() => toggleTuner(studio)}>
          Tuner
        </Way>
      </Group>
      <Group label="More">
        <Way icon="folder" opens isOpen={songsOpen} onClick={() => sheet.set(songsOpen ? null : 'songs')}>
          Songs and files
        </Way>
        <Way picture={<RoadiePick size={28} />} opens isOpen={asking} onClick={() => (asking ? askPanel.set(false) : goAsk(studio))}>
          Ask Roadie
        </Way>
        <SessionButton />
      </Group>
    </nav>
  );
}

function Group({ label, children }: { label?: string; children: ReactNode }) {
  return (
    <div className="create-ways" role="group" aria-label={label}>
      {label && <h2 aria-hidden="true">{label}</h2>}
      {children}
    </div>
  );
}

interface WayProps {
  icon?: IconName;
  /** Something drawn, where the glyph would be. */
  picture?: ReactNode;
  isHere?: boolean;
  /** It opens over or beside this view, which stays. */
  opens?: boolean;
  isOpen?: boolean;
  onClick: () => void;
  children: string;
}

/** On a narrow window only the glyph is left, so the word is a tooltip as well. */
function Way({ icon, picture, isHere, opens, isOpen, onClick, children }: WayProps) {
  return (
    <button
      type="button"
      className="create-way"
      title={children}
      aria-current={isHere ? 'page' : undefined}
      aria-haspopup={opens ? 'dialog' : undefined}
      aria-expanded={isOpen}
      onClick={onClick}
    >
      {icon ? <Icon name={icon} /> : picture}
      <span>{children}</span>
    </button>
  );
}
