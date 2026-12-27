/** What the panel remembers while it is closed or another view is shown. */
import type { DesignerState, ProviderId } from '../../core/ai';
import { createSavedStore, createStore } from '../store';

/**
 * `ask` is the conversation. The others are about who answers: all services, subscription sign-in, the chosen
 * service, its models, and how AI apps get in.
 */
export type AskPage = 'roadie' | 'ask' | 'services' | 'signin' | 'service' | 'models' | 'apps';
export const askPage = createStore<AskPage>('roadie');

/** The wish being typed. */
export const wishDraft = createStore('');

/** How many sounds to ask for at a time. */
export const ideaCount = createSavedStore('roadie.ideas', ['1', '2', '3'], '3');

/** A service has worked here before, so that a forgotten key does not look like the very first time. */
export const askedBefore = createSavedStore('roadie.asked-before', ['yes', 'no'], 'no');

/** The service that was last ready to be asked. */
export const lastInUse = createStore<ProviderId | null>(null);

/** The page to show. Nobody can ask before there is somebody to ask. */
export function pageFor(page: AskPage, { ready }: Pick<DesignerState, 'ready'>, before: boolean): AskPage {
  if (page !== 'ask' || ready) return page;
  return before ? 'service' : 'services';
}

/** Where the arrow at the top left leads. Null when there is nothing to go back to. */
export function pageBehind(page: AskPage, { ready }: Pick<DesignerState, 'ready'>): AskPage | null {
  switch (page) {
    case 'roadie':
      return null;
    case 'ask':
      return 'roadie';
    case 'services':
      return ready ? 'ask' : 'roadie';
    case 'signin':
    case 'service':
    case 'apps':
      return 'services';
    case 'models':
      return 'service';
  }
}
