/**
 * Sends the web requests `crates/rh-ai` has written. Claude has its own way, see `claude.ts`.
 *
 * A key goes over an encrypted connection or stays on this computer, and never travels on with a redirect.
 */
import type { Answer, HttpRequest } from './types';

/** An answer longer than this is not about sounds. */
const LONGEST_BODY = 20_000_000;

/** This computer itself, by any of its names. */
const HERE = /^(localhost|.+\.localhost|127(\.\d{1,3}){3}|\[::1\])$/;

const KEY_IN_THE_OPEN = 'This address begins with http, so your key would travel unprotected. Use one that begins with https.';
const TOO_FAR = 'Without https a web page can only reach programs on this computer. Use an address that begins with https, or the desktop app.';

/** Why nothing may be sent to this address, in words for the player, or null when it is fine. */
export function whyNotSend(url: string, withKey: boolean): string | null {
  if (!URL.canParse(url)) return null;
  const { protocol, hostname } = new URL(url);
  if (protocol === 'https:' || (protocol === 'http:' && HERE.test(hostname))) return null;
  return withKey ? KEY_IN_THE_OPEN : TOO_FAR;
}

/** The address leads to another one. Following would show the key to whoever is there. */
export interface Moved {
  type: 'moved';
}
export const MOVED = 'This address sends requests on to another one, and your key must not travel along. Type in the address it leads to.';

/** Never throws. A cancelled request ends as `unreachable`; the caller knows that it cancelled. */
export async function send(request: HttpRequest, signal: AbortSignal): Promise<Answer | Moved> {
  const tooLate = AbortSignal.timeout(request.timeoutSecs * 1000);
  try {
    const response = await fetch(request.url, {
      method: request.method,
      headers: request.headers,
      body: request.body,
      signal: AbortSignal.any([signal, tooLate]),
      // The key is all a service needs to know about us.
      credentials: 'omit',
      referrerPolicy: 'no-referrer',
      cache: 'no-store',
      redirect: 'manual',
    });
    if (response.type === 'opaqueredirect' || [301, 302, 303, 307, 308].includes(response.status)) return { type: 'moved' };
    return {
      type: 'http',
      status: response.status,
      // Some services do not let a page read this.
      retryAfter: response.headers.get('retry-after'),
      body: await readText(response),
    };
  } catch {
    // The browser says only "Failed to fetch", whatever the reason.
    return tooLate.aborted && !signal.aborted ? { type: 'timedOut' } : { type: 'unreachable' };
  }
}

/** Empty when there is no end to it. */
async function readText(response: Response): Promise<string> {
  const reader = response.body?.getReader();
  if (!reader) return '';
  const decoder = new TextDecoder();
  let text = '';
  for (;;) {
    const { value, done } = await reader.read();
    if (done) return text + decoder.decode();
    text += decoder.decode(value, { stream: true });
    if (text.length <= LONGEST_BODY) continue;
    void reader.cancel().catch(() => {});
    return '';
  }
}

/** Resolves after a while, or at once when cancelled. */
export function pause(secs: number, signal: AbortSignal): Promise<void> {
  return new Promise((resolve) => {
    if (signal.aborted) return resolve();
    const done = () => {
      clearTimeout(timer);
      signal.removeEventListener('abort', done);
      resolve();
    };
    const timer = setTimeout(done, secs * 1000);
    signal.addEventListener('abort', done);
  });
}
