/** Below the song's name: where it is kept, or that an AI app has it in hand. */
import { useLivePlayer } from '../../core/react';
import { Icon, Lamp } from '../controls';
import { undone } from './state';

interface AiApp {
  sentence: string;
  isLost: boolean;
}

/** What an AI app can do with the open song, or null when none was let in. */
export function useAiApp(): AiApp | null {
  const live = useLivePlayer();
  // The code tells this tab from another one that is open.
  if (live?.status === 'live') return { sentence: `An AI app can read and change this song. Tab code: ${live.project.slice(-6)}.`, isLost: false };
  if (live?.status === 'lost') return { sentence: 'Your AI app has lost this song. Open the songs to connect it again.', isLost: true };
  return null;
}

export function SongHome({ app, children }: { app: AiApp | null; children?: string }) {
  if (!app) return children ? <small>{children}</small> : null;
  return (
    <small className="ai-app">
      {app.isLost ? <Icon name="warning" size={16} /> : <Lamp on />}
      {app.isLost ? 'AI app lost' : <>AI <span>app </span>can edit</>}
    </small>
  );
}

/** For those who hear the page: that an AI app is gone, and what Undo and Redo did. */
export function FrameNews({ app }: { app: AiApp | null }) {
  return (
    <>
      <span className="read-aloud" role="status">
        {app?.isLost && app.sentence}
      </span>
      <span className="read-aloud" role="status">
        {undone.use()}
      </span>
    </>
  );
}
