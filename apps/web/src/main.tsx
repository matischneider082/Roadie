/** Entry point. Has no components of its own, so that editing the core reloads the page in development. */
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { putLinkBack } from './core/jam/address';
import { bringOver, NOT_HERE_YET } from './core/moving';
import { takeProjectLink } from './core/projectLink';
import { StudioProvider } from './core/react';
import { KEEPS_NOTHING, standInForSiteData } from './core/siteData';
import { Studio } from './core/studio';
import './fonts.css';
import './opening.css';
import { causeOf, StartupError } from './StartupError';
import { App } from './ui/App';

const element = document.getElementById('root')!;
let studio: Studio | undefined;

/** The page cannot go on. A React root that lost its content is of no further use, so this gets one of its own. */
function giveUp(error: unknown, isLate = false): void {
  console.error(error);
  studio?.broke();
  const reason = error instanceof Error ? error.message : String(error);
  createRoot(element).render(<StartupError reason={reason} cause={causeOf(error, isLate)} isLate={isLate} />);
}

/** Works without a network from the second visit on. A session has an address of its own that never comes back. */
function keepForOffline(): void {
  if (!import.meta.env.PROD || !('serviceWorker' in navigator)) return;
  navigator.serviceWorker.register('./sw.js').catch((error: unknown) => {
    console.warn('The app will not work offline', error);
  });
}

// From public/opening.js, which loads the page anew without knowing what the app has taken out of the address.
addEventListener('reload', () => putLinkBack());

try {
  // Songs and settings from when the app had another name. Settings are read while the page loads, so it loads once more.
  let isMissing = false;
  if (await bringOver(() => (isMissing = true))) {
    location.reload();
    await new Promise(() => {});
  }
  const forgets = standInForSiteData();
  const projectLink = takeProjectLink();
  studio = await Studio.create(isMissing ? NOT_HERE_YET : forgets ? KEEPS_NOTHING : null);
  // For looking around from the browser's console.
  if (import.meta.env.DEV) Object.assign(window, { studio });
  // Only for those who come through an invitation. Until it is here too, the page in index.html stays.
  const Door = studio.jam && (await import('./ui/jam/Door')).Door;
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
      <StudioProvider studio={studio} door={Door && <Door />}>
        <App projectLink={projectLink} />
      </StudioProvider>
    </StrictMode>,
  );
  if (!studio.jam) keepForOffline();
} catch (error) {
  // A file got lost on the way. The page may load itself once more; see public/opening.js.
  const isTriedAgain = causeOf(error) === 'connection' && !dispatchEvent(new Event('lost', { cancelable: true }));
  if (!isTriedAgain) giveUp(error);
}
