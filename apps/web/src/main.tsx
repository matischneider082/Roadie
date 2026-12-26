/** Entry point. Has no components of its own, so that editing the core reloads the page in development. */
import { lazy, StrictMode, Suspense } from 'react';
import { createRoot } from 'react-dom/client';
import { bringOver, NOT_HERE_YET } from './core/moving';
import { takeProjectLink } from './core/projectLink';
import { StudioProvider } from './core/react';
import { Studio } from './core/studio';
import './fonts.css';
import { StartupError } from './StartupError';
import { App } from './ui/App';

/** Only for those who come through an invitation. */
const Door = lazy(async () => ({ default: (await import('./ui/jam/Door')).Door }));

const element = document.getElementById('root')!;
let studio: Studio | undefined;

/** The page cannot go on. A React root that lost its content is of no further use, so this gets one of its own. */
function giveUp(error: unknown, isLate = false): void {
  console.error(error);
  studio?.broke();
  const reason = error instanceof Error ? error.message : String(error);
  createRoot(element).render(<StartupError reason={reason} isLate={isLate} />);
}

/** Works without a network from the second visit on. A session has an address of its own that never comes back. */
function keepForOffline(): void {
  if (!import.meta.env.PROD || !('serviceWorker' in navigator)) return;
  navigator.serviceWorker.register('./sw.js').catch((error: unknown) => {
    console.warn('The app will not work offline', error);
  });
}

try {
  // Songs and settings from when the app had another name. Settings are read while the page loads, so it loads once more.
  let isMissing = false;
  if (await bringOver(() => (isMissing = true))) {
    location.reload();
    await new Promise(() => {});
  }
  const projectLink = takeProjectLink();
  studio = await Studio.create(isMissing ? NOT_HERE_YET : null);
  // For looking around from the browser's console.
  if (import.meta.env.DEV) Object.assign(window, { studio });
  const root = createRoot(element, {
    // React is still at work on what broke, so this waits for it to finish.
    onUncaughtError: (error) => {
      setTimeout(() => {
        root.unmount();
        giveUp(error, true);
      });
    },
  });
  root.render(
    <StrictMode>
      <StudioProvider
        studio={studio}
        door={
          <Suspense fallback={null}>
            <Door />
          </Suspense>
        }
      >
        <App projectLink={projectLink} />
      </StudioProvider>
    </StrictMode>,
  );
  if (!studio.jam) keepForOffline();
} catch (error) {
  giveUp(error);
}
