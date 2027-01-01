/** A one-use import can only fetch one revision of one project from this origin. */
type Page = {
  location: Pick<Location, 'hash' | 'pathname' | 'search'>;
  history: Pick<History, 'replaceState' | 'state'>;
  sessionStorage?: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;
};

/**
 * Why no project came. `incomplete`: the link lost a part on its way. `gone`: it has been used, is too old, or the
 * project has changed since; the server does not say which. `unreached`: no proper answer, so another try may help.
 */
export type NoProjectReason = 'incomplete' | 'gone' | 'unreached';

export class NoProject extends Error {
  constructor(message: string, readonly why: NoProjectReason, options?: ErrorOptions) {
    super(message, options);
  }
}

const KEY = 'roadie.project-link';
/** Not cut short on its way through a message or a chat. */
export const isWholeLink = (code: string): boolean => /^[A-Za-z0-9_-]{43}$/.test(code);

/**
 * The code of the link this page was opened with. It leaves the address, and with it the history, at once. The tab keeps
 * it until `forgetProjectLink`, because a page that is slow to open is soon reloaded.
 */
export function takeProjectLink({ location, history, sessionStorage }: Page = window): string | null {
  if (!location.hash.startsWith('#project=')) return sessionStorage?.getItem(KEY) ?? null;
  const code = location.hash.slice('#project='.length);
  try {
    if (isWholeLink(code)) sessionStorage?.setItem(KEY, code);
  } catch {
    // A browser without room for it: after a reload the link is needed again.
  }
  history.replaceState(history.state, '', location.pathname + location.search);
  return code;
}

/** The song is here, or will not come. */
export function forgetProjectLink({ sessionStorage }: Pick<Page, 'sessionStorage'> = window): void {
  sessionStorage?.removeItem(KEY);
}

/** Rejects with a `NoProject`, also when `stop` ends it. */
export async function fetchProject(code: string, stop?: AbortSignal): Promise<File> {
  if (!isWholeLink(code)) throw new NoProject('Incomplete link', 'incomplete');
  const tooLate = AbortSignal.timeout(15000);
  let response: Response;
  let project: Blob;
  try {
    response = await fetch('/project-import', {
      method: 'POST',
      mode: 'same-origin',
      credentials: 'omit',
      redirect: 'error',
      cache: 'no-store',
      signal: stop ? AbortSignal.any([stop, tooLate]) : tooLate,
      headers: { 'X-Roadie-Import': code },
    });
    project = await response.blob();
  } catch (cause) {
    throw new NoProject('No answer', 'unreached', { cause });
  }
  if (response.status === 404) throw new NoProject('Unavailable project', 'gone');
  if (!response.ok) throw new NoProject(`The server answered ${response.status}`, 'unreached');
  return new File([project], 'Arrangement.roadie.json', { type: 'application/json' });
}
