/**
 * The way in: the secret after the `#` of the link, and the ticket that lets a guest come back.
 *
 *     https://host/#join=<secret>
 *     https://host/#join=<secret>&from=Sam       the host's name, for the first page to say who invites
 *
 * Browsers never send what follows the `#` anywhere, so the secret reaches nobody but this page. It is
 * taken out of the visible address at once and lives in this page's memory only: not in any storage, and
 * not in anything that is logged. When Roadie itself loads the page anew, the link stands in the address
 * again for that moment, as when it was opened.
 *
 * After being let in, the guest has a ticket of their own, which is good for coming back but not for
 * inviting anybody. It is kept in `sessionStorage`: it survives a reload and ends with the tab.
 */

/** What a link says. The secret is null when only a part of it arrived. `from` is just what somebody wrote. */
export interface Invitation {
  secret: string | null;
  from?: string;
  /** True when the link carries `&mode=controller` for companion pedalboard pairing. */
  controller?: boolean;
  /** Never in the link: what the guest calls themselves, and when the host was asked, if they have not answered. */
  name?: string;
  asked?: number;
}

/** What this page came with. */
export type Entry = Invitation | { ticket: string; name: string; host?: string; controller?: boolean };

/** At least 128 bits, as hex or base64 for addresses. */
const SECRET = /^[A-Za-z0-9_-]{22,128}$/;
const TICKET_KEY = 'roadie.jam-ticket';
const DRAFT_KEY = 'roadie.jam-draft';

/** What this needs from the page, so that tests can bring their own. */
export interface PageAddress {
  location: Pick<Location, 'hash' | 'pathname' | 'search'>;
  history: Pick<History, 'replaceState' | 'state'>;
  sessionStorage: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;
}

/** What this page would need if it were loaded anew now. */
let invitation: Invitation | null = null;

/** Null when this page is nobody's guest. */
export function takeEntry(page: PageAddress = globalThis as unknown as PageAddress): Entry | null {
  return takeInvitation(page) ?? readTicket(page);
}

/** Pages on this computer itself are never somebody else's. */
const AT_HOME = /^(localhost|127\.0\.0\.1|\[::1\])$/;
const ANSWER_MS = 3000;

/**
 * Whether this page comes from a session's own server, though without a secret: it was reloaded before
 * the guest was let in, or opened from the list of recent pages. Only such a server knows `/jam`.
 */
export async function isAtAHost(): Promise<boolean> {
  const { hostname, pathname } = globalThis.location ?? {};
  // A host serves the page at the top of its address. Below that it is a website like any other.
  if (!hostname || AT_HOME.test(hostname) || !/^\/(index\.html)?$/.test(pathname)) return false;
  try {
    const { status } = await fetch('/jam', { method: 'HEAD', cache: 'no-store', signal: AbortSignal.timeout(ANSWER_MS) });
    return status === 426;
  } catch {
    return false;
  }
}

/**
 * Null when the address has none. It is gone from the address, and from the history, afterwards, and takes
 * the place of whatever this tab was in before.
 */
export function takeInvitation(page: PageAddress = globalThis as unknown as PageAddress): Invitation | null {
  const { location, history } = page;
  const [, found, rest] = /^#join=([^&]*)(.*)$/s.exec(location?.hash ?? '') ?? [];
  if (found === undefined) return null;
  history.replaceState(history.state, '', location.pathname + location.search);
  const params = new URLSearchParams(rest);
  const from = params.get('from') ?? undefined;
  const controller = params.get('mode') === 'controller';
  forgetTicket(page);
  invitation = {
    ...readDraft(page),
    secret: SECRET.test(found) ? found : null,
    ...(from && { from }),
    ...(controller && { controller: true }),
  };
  return invitation;
}

/** From joining on, what the guest has typed belongs to it as well. */
export function keepInvitation(latest: Invitation): void {
  invitation = latest;
}

export function forgetInvitation(): void {
  invitation = null;
}

/** Whoever loads this page anew calls this right before, or a guest who has not been let in yet needs the link once more. */
export function putLinkBack({ location, history, sessionStorage }: PageAddress = globalThis as unknown as PageAddress): void {
  if (!invitation?.secret) return;
  const { secret, from, controller, name, asked } = invitation;
  const rest = String(new URLSearchParams({ ...(from && { from }), ...(controller && { mode: 'controller' }) }));
  history.replaceState(history.state, '', `${location.pathname}${location.search}#join=${secret}${rest && `&${rest}`}`);
  try {
    // Beside the link and not in it, or a link could knock at a door by itself.
    sessionStorage.setItem(DRAFT_KEY, JSON.stringify({ name, asked }));
  } catch {
    // A browser without room for it: the name has to be typed once more.
  }
}

/** Good for one page: the next one that is opened with a link begins at the beginning. */
function readDraft({ sessionStorage }: PageAddress): Pick<Invitation, 'name' | 'asked'> {
  const { name, asked } = readKept(sessionStorage, DRAFT_KEY);
  sessionStorage?.removeItem(DRAFT_KEY);
  return { ...(typeof name === 'string' && { name }), ...(typeof asked === 'number' && { asked }) };
}

export function keepTicket(
  ticket: string,
  name: string,
  host: string | null = null,
  { sessionStorage }: PageAddress = globalThis as unknown as PageAddress,
  controller = false,
): void {
  try {
    sessionStorage.setItem(TICKET_KEY, JSON.stringify({ ticket, name, host, ...(controller && { controller: true }) }));
  } catch {
    // A browser without room for it: coming back after a reload needs the link again.
  }
}

export function forgetTicket({ sessionStorage }: PageAddress = globalThis as unknown as PageAddress): void {
  sessionStorage?.removeItem(TICKET_KEY);
}

function readTicket({ sessionStorage }: PageAddress): Entry | null {
  const { ticket, name, host, controller } = readKept(sessionStorage, TICKET_KEY);
  if (typeof ticket !== 'string' || typeof name !== 'string') return null;
  return {
    ticket,
    name,
    ...(typeof host === 'string' && { host }),
    ...(controller === true && { controller: true }),
  };
}

/** What is there, or nothing at all when it is not something this page has written. */
function readKept(storage: PageAddress['sessionStorage'] | undefined, key: string): Record<string, unknown> {
  try {
    return (JSON.parse(storage?.getItem(key) ?? 'null') as Record<string, unknown> | null) ?? {};
  } catch {
    return {};
  }
}
