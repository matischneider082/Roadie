/**
 * Roadie beside any view. Only open the optional sound designer on request.
 *
 *     AskPanel          the heading, and one page:
 *       Roadie            the assistant, which answers on this device
 *       AskPage           the conversation about sounds, and the field for the next wish
 *       ServicesPage      who can answer
 *       SignInPage        a subscription, a chat app, and keys kept safe
 *       ServicePage       the key, the model and a test for one of them
 *       ModelsPage        all models of that service
 *       AppsPage          how AI apps get in
 *
 * `studio.ai` holds the conversation and the settings, so nothing is lost while the panel is closed. `focus.ts` says
 * where the keys go, `usePlace.tsx` where the panel is.
 */
import { useEffect, useRef, useState, type KeyboardEvent } from 'react';
import type { DesignerState } from '../../core/ai';
import { useStudio } from '../../core/react';
import { reload } from '../../core/reload';
import { BackCloses, Button, SidePanel } from '../controls';
import { isLarger } from '../larger';
import { useIsPhone } from '../mobile/viewport';
import { askPanel } from '../store';
import { AppsPage } from './AppsPage';
import './ask.css';
import { AskPage } from './AskPage';
import './devService';
import { startTyping, useFocusBack, useFocusOnTitle, useKeptFocus } from './focus';
import { ModelsPage } from './ModelsPage';
import { Roadie } from './Roadie';
import { ServicePage } from './ServicePage';
import { ServicesPage } from './ServicesPage';
import { SignInPage } from './SignInPage';
import { askedBefore, askPage, lastInUse, pageFor, pagesBehind, shortcut, type AskPage as PageName } from './state';
import { useAiState } from './useAiState';
import { usePlace } from './usePlace';

export function AskPanel() {
  const studio = useStudio();
  const { designer } = useAiState();
  const wanted = askPage.use();
  const before = askedBefore.use() === 'yes';
  const cut = shortcut.use();
  const panel = useRef<HTMLElement>(null);
  const { className, button, ...place } = usePlace(panel);

  /** Null while the sound designer is being made ready. */
  const page = wanted === 'roadie' ? wanted : designer && pageFor(wanted, designer, before);
  const behind: readonly PageName[] = page === 'roadie' ? [] : page && designer ? pagesBehind(page, designer, cut) : ['roadie'];
  const back = behind.at(-1);
  const isPhone = useIsPhone();
  useAboveTouchKeyboard(panel);
  useFocusBack(panel);
  useFocusOnTitle(panel, page);
  useKeptFocus(panel);
  useEffect(() => {
    if (page === 'roadie' || page === 'ask' || page === 'services') shortcut.set(null);
  }, [page]);
  const inUse = designer?.ready ? designer.provider.id : null;
  useEffect(() => {
    if (inUse) lastInUse.set(inUse);
  }, [inUse]);

  const goTo = (next: PageName) => {
    // A problem belongs to the page on which it came up.
    if (next === 'ask' || next === 'services') studio.ai.designer?.dismissProblem();
    // Only looked at, not set up: the one that works stays in use.
    const working = lastInUse.get();
    if (next === 'services' && working && !designer?.ready) studio.ai.designer?.choose(working);
    askPage.set(next);
    if (next === 'ask' || next === 'roadie') startTyping();
  };
  /** What went wrong while nobody was looking is still to be seen there. */
  const toSounds = () => {
    askPage.set('ask');
    startTyping();
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== 'Escape' || event.defaultPrevented) return;
    event.preventDefault();
    if (back) goTo(back);
    else askPanel.set(false);
  };
  const isBusy = page !== 'roadie' && designer !== null && designer.phase !== 'idle';

  return (
    <>
      {/* On a phone its way back does the same as the arrow, page by page. */}
      {isPhone && behind.map((to) => <BackCloses key={to} onClose={() => goTo(to)} />)}
      <SidePanel
        ref={panel}
        className={['ask-panel', isBusy && 'ask-panel-busy', className].filter(Boolean).join(' ')}
        {...place}
        label={page === 'roadie' ? 'Roadie' : 'Sound design'}
        title={page ? titleOf(page, designer) : 'Sound design'}
        back={back ? { to: BACK_TO[back], onClick: () => goTo(back) } : undefined}
        onClose={() => askPanel.set(false)}
        onKeyDown={onKeyDown}
        actions={
          <>
            {page === 'roadie' && (
              <Button className="ask-service" opens onClick={toSounds}>
                Sound design
              </Button>
            )}
            {button}
          </>
        }
      >
        {page === 'roadie' ? <Roadie /> : <SoundDesign page={page} designer={designer} />}
      </SidePanel>
    </>
  );
}

/** The pages about sounds. The designer is made ready when the first of them is opened. */
function SoundDesign({ page, designer }: { page: PageName | null; designer: DesignerState | null }) {
  const studio = useStudio();
  /** Why there is nobody to ask, if so. A guest in somebody else's song has no designer. */
  const [without, setWithout] = useState<'failed' | 'guest' | null>(null);
  useEffect(() => {
    studio.ai.open().then(
      () => setWithout(studio.ai.designer ? null : 'guest'),
      () => setWithout('failed'),
    );
    // A wish goes on without anybody looking, but then its answer only waits. A look at the mixer meanwhile is fine.
    studio.ai.watch('conversation');
    return () => studio.ai.watch(null);
  }, [studio]);
  if (without === 'failed') return <DidNotStart />;
  if (without === 'guest') {
    return (
      <div className="ask-page">
        <p>This works in your own song, not in somebody else's session.</p>
      </div>
    );
  }
  if (!designer) return null;
  switch (page) {
    case 'ask':
      return <AskPage designer={designer} />;
    case 'services':
      return <ServicesPage designer={designer} />;
    case 'signin':
      return <SignInPage />;
    case 'service':
      return <ServicePage key={designer.provider.id} designer={designer} />;
    case 'models':
      return <ModelsPage designer={designer} />;
    case 'apps':
      return <AppsPage />;
  }
}

const BACK_TO: Record<PageName, string> = {
  roadie: 'Roadie',
  ask: 'your conversation',
  services: 'all services',
  signin: 'sign in',
  service: 'the service',
  models: 'the models',
  apps: 'AI apps',
};

function titleOf(page: PageName, designer: DesignerState | null): string {
  switch (page) {
    case 'roadie':
      return 'Roadie';
    case 'ask':
      return 'Sound design';
    case 'services':
      return 'Who should answer?';
    case 'signin':
      return 'Sign in';
    case 'service':
      return designer!.provider.name;
    case 'models':
      return 'Choose a model';
    case 'apps':
      return 'Connect an AI app';
  }
}

function DidNotStart() {
  return (
    <div className="ask-page" role="alert">
      <p className="ask-trouble">This part of the app did not start. Your song is safe. Reload the page to try again.</p>
      <Button variant="answer" onClick={reload}>
        Reload the page
      </Button>
    </div>
  );
}

/** The keyboard of a touchscreen lies over the page. The field for the wish goes on top of it. */
function useAboveTouchKeyboard(panel: { readonly current: HTMLElement | null }): void {
  useEffect(() => {
    const { visualViewport } = window;
    if (!visualViewport) return;
    const place = () => {
      const { height, offsetTop, scale } = visualViewport;
      // Two fingers make less of the page visible as well, and nothing is covered by that.
      const covered = isLarger() ? innerHeight - height * scale : innerHeight - height - offsetTop;
      panel.current?.style.setProperty('--covered', `${Math.max(0, Math.round(covered))}px`);
    };
    visualViewport.addEventListener('resize', place);
    visualViewport.addEventListener('scroll', place);
    return () => {
      visualViewport.removeEventListener('resize', place);
      visualViewport.removeEventListener('scroll', place);
    };
  }, [panel]);
}
