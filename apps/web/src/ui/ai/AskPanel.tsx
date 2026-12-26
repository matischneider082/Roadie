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
import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent as ReactPointerEvent } from 'react';
import type { DesignerState } from '../../core/ai';
import { useAi, useStudio } from '../../core/react';
import { Button, SidePanel } from '../controls';
import { clampAgentRect, detectDockSnap, setAgentPlacement, workspace, type AgentRect } from '../frame/workspace';
import { useIsPhone } from '../mobile/viewport';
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

/** Return the current browser viewport bounds safely (works during SSR). */
function viewportSize(): { width: number; height: number } {
  return {
    width: typeof window === 'undefined' ? 1280 : window.innerWidth,
    height: typeof window === 'undefined' ? 800 : window.innerHeight,
  };
}

/** Shared drag, edge-snap, resize, and Float/Dock controller for desktop browser viewports. */
function useFloatingAgent() {
  const layout = workspace.use();
  const isPhone = useIsPhone();
  const floating = !isPhone && layout.agentMode === 'floating';
  const [snapEdge, setSnapEdge] = useState<'left' | 'right' | null>(null);
  const [vp, setVp] = useState(viewportSize);

  useEffect(() => {
    if (!floating) return;
    const onResize = () => setVp(viewportSize());
    window.addEventListener('resize', onResize);
    return () => window.removeEventListener('resize', onResize);
  }, [floating]);

  const defaultRect: AgentRect = { x: Math.max(16, vp.width - 436), y: 80, width: 420, height: Math.min(640, vp.height - 104) };
  const rect = floating ? clampAgentRect(layout.agentRect ?? defaultRect, vp) : null;

  const toggle = () => {
    if (floating) setAgentPlacement('docked', null);
    else setAgentPlacement('floating', clampAgentRect(defaultRect, viewportSize()));
  };

  const onHeaderPointerDown = (event: ReactPointerEvent<HTMLElement>) => {
    if (!floating || !rect || event.button !== 0) return;
    if ((event.target as HTMLElement).closest('button, input, textarea, select, a')) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    const startX = event.clientX;
    const startY = event.clientY;
    const base = rect;
    const move = (e: PointerEvent) => {
      const next = clampAgentRect({ ...base, x: base.x + (e.clientX - startX), y: base.y + (e.clientY - startY) }, viewportSize());
      setSnapEdge(detectDockSnap(next, viewportSize()));
      setAgentPlacement('floating', next);
    };
    const up = (e: PointerEvent) => {
      event.currentTarget.releasePointerCapture(event.pointerId);
      event.currentTarget.removeEventListener('pointermove', move);
      event.currentTarget.removeEventListener('pointerup', up);
      const finalRect = clampAgentRect({ ...base, x: base.x + (e.clientX - startX), y: base.y + (e.clientY - startY) }, viewportSize());
      const edge = detectDockSnap(finalRect, viewportSize());
      setSnapEdge(null);
      if (edge) setAgentPlacement('docked', null, edge === 'left');
    };
    event.currentTarget.addEventListener('pointermove', move);
    event.currentTarget.addEventListener('pointerup', up);
  };

  const onResizePointerDown = (event: ReactPointerEvent<HTMLButtonElement>) => {
    if (!floating || !rect || event.button !== 0) return;
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    const startX = event.clientX;
    const startY = event.clientY;
    const base = rect;
    const move = (e: PointerEvent) => {
      const next = clampAgentRect(
        { ...base, width: base.width + (e.clientX - startX), height: base.height + (e.clientY - startY) },
        viewportSize(),
      );
      setAgentPlacement('floating', next);
    };
    const up = () => {
      event.currentTarget.releasePointerCapture(event.pointerId);
      event.currentTarget.removeEventListener('pointermove', move);
      event.currentTarget.removeEventListener('pointerup', up);
    };
    event.currentTarget.addEventListener('pointermove', move);
    event.currentTarget.addEventListener('pointerup', up);
  };

  const resizeHandle = floating ? (
    <button
      type="button"
      className="ask-resize-grip"
      aria-label="Resize Roadie panel"
      onPointerDown={onResizePointerDown}
    />
  ) : undefined;

  const style = rect ? { left: `${rect.x}px`, top: `${rect.y}px`, width: `${rect.width}px`, height: `${rect.height}px` } : undefined;
  const floatButton = isPhone ? null : (
    <Button
      className="ask-float-toggle"
      aria-label={floating ? 'Dock Roadie to side' : 'Move Roadie freely'}
      title={floating ? 'Dock Roadie to side' : 'Float and drag Roadie anywhere'}
      onClick={toggle}
    >
      {floating ? 'Dock' : 'Float'}
    </Button>
  );

  return {
    floating,
    snapEdge,
    style,
    floatButton,
    resizeHandle,
    headerProps: {
      onPointerDown: floating ? onHeaderPointerDown : undefined,
      onDoubleClick: isPhone ? undefined : toggle,
      title: floating ? 'Drag to move, drop near an edge to dock' : 'Double-click to float',
    },
  };
}

export function AskPanel() {
  const page = askPage.use();
  const panel = useRef<HTMLElement>(null);
  const move = useFloatingAgent();
  useAboveTouchKeyboard(panel);
  if (page !== 'roadie') return <SoundDesigner />;
  const classes = ['ask-panel', move.floating && 'ask-panel-floating', move.snapEdge && `ask-snap-${move.snapEdge}`]
    .filter(Boolean)
    .join(' ');
  return (
    <SidePanel
      ref={panel}
      className={classes}
      style={move.style}
      headerProps={move.headerProps}
      afterChildren={move.resizeHandle}
      title="Roadie"
      onClose={() => askPanel.set(false)}
      onKeyDown={(event) => {
        if (event.key !== 'Escape' || event.defaultPrevented) return;
        event.preventDefault();
        askPanel.set(false);
      }}
      actions={
        <>
          <Button className="ask-service" opens onClick={() => askPage.set('ask')}>Sound design</Button>
          {move.floatButton}
        </>
      }
    >
      <Roadie />
    </SidePanel>
  );
}

function SoundDesigner() {
  const studio = useStudio();
  const { designer } = useAi();
  const wanted = askPage.use();
  const before = askedBefore.use();
  const move = useFloatingAgent();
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
  const panelClass = [
    'ask-panel',
    busy && 'ask-panel-busy',
    ready && 'ask-panel-ready',
    move.floating && 'ask-panel-floating',
    move.snapEdge && `ask-snap-${move.snapEdge}`,
  ]
    .filter(Boolean)
    .join(' ');

  return (
    <SidePanel
      ref={panel}
      className={panelClass}
      style={move.style}
      headerProps={move.headerProps}
      afterChildren={move.resizeHandle}
      label="Sound design"
      title={page ? titleOf(page, designer) : 'Sound design'}
      back={back ? { to: BACK_TO[back], onClick: () => goTo(back) } : undefined}
      onClose={() => askPanel.set(false)}
      onKeyDown={onKeyDown}
      actions={
        <>
          {page === 'ask' && (
            <Button
              className="ask-service"
              opens
              title="Who answers, and with which model"
              onClick={() => goTo(designer!.subscription || designer!.keychainApi ? 'signin' : 'service')}
            >
              <span className="ask-signal" data-busy={busy || undefined} aria-hidden="true" />
              {designer!.subscription
                ? SUB_LABELS[designer!.subscription.provider]
                : designer!.keychainApi
                  ? KEY_LABELS[designer!.keychainApi.provider]
                  : designer!.provider.name}
            </Button>
          )}
          {move.floatButton}
        </>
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

const KEY_LABELS: Record<'claude' | 'openAi' | 'gemini' | 'openRouter', string> = {
  claude: 'Claude (Keychain)',
  openAi: 'OpenAI (Keychain)',
  gemini: 'Gemini (Keychain)',
  openRouter: 'OpenRouter (Keychain)',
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
