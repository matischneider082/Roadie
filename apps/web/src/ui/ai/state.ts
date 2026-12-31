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

/** What was asked waits in the field again, unless something else has been typed there meanwhile. */
export function keepWish({ wish }: Pick<DesignerState, 'wish'>): void {
  if (!wishDraft.get().trim()) wishDraft.set(wish);
}

/** How many sounds to ask for at a time. */
export const ideaCount = createSavedStore('roadie.ideas', ['1', '2', '3'], '3');

/** A service has worked here before, so that a forgotten key does not look like the very first time. */
export const askedBefore = createSavedStore('roadie.asked-before', ['yes', 'no'], 'no');

/** The service that was last ready to be asked. */
export const lastInUse = createStore<ProviderId | null>(null);

/** The page that a button in the conversation opened, past those in between. Its arrow leads straight back. */
export const shortcut = createStore<AskPage | null>(null);

type Talk = Pick<DesignerState, 'ready'> & Partial<Pick<DesignerState, 'turns'>>;
/** What a chat app answered can be read and tried as well, although nobody can be asked for more. */
const hasTalk = ({ ready, turns }: Talk) => ready || Boolean(turns?.length);

/** The page to show. Nobody can ask before there is somebody to ask. */
export function pageFor(page: AskPage, talk: Talk, before: boolean): AskPage {
  if (page !== 'ask' || hasTalk(talk)) return page;
  return before ? 'service' : 'services';
}

/** Where the arrow at the top left leads. Null when there is nothing to go back to. */
export function pageBehind(page: AskPage, talk: Talk, cut: AskPage | null = null): AskPage | null {
  if (page === cut && hasTalk(talk)) return 'ask';
  switch (page) {
    case 'roadie':
      return null;
    case 'ask':
      return 'roadie';
    case 'services':
      return hasTalk(talk) ? 'ask' : 'roadie';
    case 'signin':
    case 'service':
    case 'apps':
      return 'services';
    case 'models':
      return 'service';
  }
}

/** All pages that the arrow leads over on the way to the first one, which comes first. */
export function pagesBehind(page: AskPage, talk: Talk, cut: AskPage | null = null): AskPage[] {
  const behind = pageBehind(page, talk, cut);
  return behind ? [...pagesBehind(behind, talk, cut), behind] : [];
}
