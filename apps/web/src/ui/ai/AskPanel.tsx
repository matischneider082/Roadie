/**
 * Roadie beside any view. Only open the optional sound designer on request.
 *
 *     AskPanel          the heading, and one page:
 *       AskPage           the conversation and the field for the next wish
 *       ServicesPage      who can answer
 *       ServicePage       the key, the model and a test for one of them
 *       ModelsPage        all models of that service
 *       AppsPage          how AI apps get in
 *
 * `studio.ai` holds the conversation and the settings, so nothing is lost while the panel is closed.
 */
import { useEffect, useRef, useState, type KeyboardEvent } from 'react';
import type { DesignerState } from '../../core/ai';
import { useAi, useStudio } from '../../core/react';
import { Button, SidePanel } from '../controls';
import { askPanel } from '../store';
import { AppsPage } from './AppsPage';
import './ask.css';
import { AskPage } from './AskPage';
import './devService';
import { Roadie } from './Roadie';
import { ModelsPage } from './ModelsPage';
import { ServicePage } from './ServicePage';
import { ServicesPage } from './ServicesPage';
import { SignInPage } from './SignInPage';
import { askedBefore, askPage, lastInUse, pageBehind, pageFor, type AskPage as PageName } from './state';

export function AskPanel() {
  const page = askPage.use();
  const panel = useRef<HTMLElement>(null);
  useAboveTouchKeyboard(panel);
  if (page !== 'roadie') return <SoundDesigner />;
  return (
    <SidePanel ref={panel} className="ask-panel" title="Roadie" onClose={() => askPanel.set(false)}
      onKeyDown={(event) => {
        if (event.key !== 'Escape' || event.defaultPrevented) return;
        event.preventDefault();
        askPanel.set(false);
      }}
      actions={<Button className="ask-service" opens onClick={() => askPage.set('ask')}>Sound design</Button>}>
      <Roadie />
    </SidePanel>
  );
}

function SoundDesigner() {
  const studio = useStudio();
  const { designer } = useAi();
  const wanted = askPage.use();
  const before = askedBefore.use();
  /** Why there is nobody to ask, if so. A guest in somebody else's song has no designer. */
  const [without, setWithout] = useState<'failed' | 'guest' | null>(null);
  const panel = useRef<HTMLElement>(null);
  useEffect(() => {
    studio.ai.open().then(
      () => setWithout(studio.ai.designer ? null : 'guest'),
      () => setWithout('failed'),
    );
    return () => {
      // Whoever closes the panel does not want an answer to change the sound later on. A look at the
      // mixer meanwhile is fine.
      if (!askPanel.get() || askPage.get() === 'roadie') studio.ai.cancel();
    };
  }, [studio]);
  useAboveTouchKeyboard(panel);
  const inUse = designer?.ready ? designer.provider.id : null;
  useEffect(() => {
    if (inUse) lastInUse.set(inUse);
  }, [inUse]);

  const page = designer && pageFor(wanted, designer, before === 'yes');
  const back = designer && page ? pageBehind(page, designer) : 'roadie';
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== 'Escape' || event.defaultPrevented) return;
    event.preventDefault();
    if (back) goTo(back);
    else askPanel.set(false);
  };
  const goTo = (next: PageName) => {
    // A problem belongs to the page on which it came up.
    if (next === 'ask' || next === 'services') studio.ai.designer?.dismissProblem();
    // Only looked at, not set up: the one that works stays in use.
    const working = lastInUse.get();
    if (next === 'services' && working && !designer?.ready) studio.ai.designer?.choose(working);
    askPage.set(next);
  };
  // Reflect live synthesis and provider readiness on the panel's luminous rail and status dot.
  const busy = Boolean(designer && designer.phase !== 'idle');
  const ready = Boolean(designer?.ready);
  const panelClass = ['ask-panel', busy && 'ask-panel-busy', ready && 'ask-panel-ready'].filter(Boolean).join(' ');

  return (
    <SidePanel
      ref={panel}
      className={panelClass}
      label="Sound design"
      title={page ? titleOf(page, designer) : 'Sound design'}
      back={back ? { to: BACK_TO[back], onClick: () => goTo(back) } : undefined}
      onClose={() => askPanel.set(false)}
      onKeyDown={onKeyDown}
      actions={
        page === 'ask' && (
          <Button
            className="ask-service"
            opens
            title="Who answers, and with which model"
            onClick={() => goTo(designer!.subscription ? 'signin' : 'service')}
          >
            <span className="ask-signal" data-busy={busy || undefined} aria-hidden="true" />
            {designer!.subscription
              ? SUB_LABELS[designer!.subscription.provider]
              : designer!.provider.name}
          </Button>
        )
      }
    >
      {without === 'failed' && <DidNotStart />}
      {without === 'guest' && (
        <div className="ask-page">
          <p>This works in your own song, not in somebody else's session.</p>
        </div>
      )}
      {designer && page === 'ask' && <AskPage designer={designer} />}
      {designer && page === 'services' && <ServicesPage designer={designer} />}
      {designer && page === 'signin' && <SignInPage />}
      {designer && page === 'service' && <ServicePage key={designer.provider.id} designer={designer} />}
      {designer && page === 'models' && <ModelsPage designer={designer} />}
      {page === 'apps' && <AppsPage />}
    </SidePanel>
  );
}

const SUB_LABELS: Record<'antigravity' | 'claude' | 'chatgpt', string> = {
  antigravity: 'Antigravity',
  claude: 'Claude',
  chatgpt: 'ChatGPT',
};

const BACK_TO: Record<PageName, string> = {
  roadie: 'Roadie',
  ask: 'your conversation',
  services: 'all services',
  signin: 'sign in',
  service: 'the service',
  models: 'the models',
  apps: 'AI apps',
};

function titleOf(page: PageName, designer: DesignerState): string {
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
      return designer.provider.name;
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
      <Button variant="answer" onClick={() => location.reload()}>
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
      const covered = innerHeight - visualViewport.height - visualViewport.offsetTop;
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
