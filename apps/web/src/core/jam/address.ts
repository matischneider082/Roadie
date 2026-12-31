/**
 * The way in: the secret after the `#` of the link, and the ticket that lets a guest come back.
 *
 *     https://host/#join=<secret>
 *     https://host/#join=<secret>&from=Sam       the host's name, for the first page to say who invites
 *
 * Browsers never send what follows the `#` anywhere, so the secret reaches nobody but this page. It is
 * taken out of the visible address at once. After being let in, the guest has a ticket of their own,
 * which is good for coming back but not for inviting anybody.
 *
 * Both are kept in `sessionStorage`, which survives a reload and ends with the tab: the invitation until
 * the guest is let in, leaves or hears that it is over, and from the host's yes on the ticket. The secret
 * belongs nowhere else: not in the address, not in `localStorage` and not in anything that is logged.
 */

/** What a link says. The secret is null when only a part of it arrived. `from` is just what somebody wrote. */
export interface Invitation {
  secret: string | null;
  from?: string;
  /** True when the link carries `&mode=controller` for companion pedalboard pairing. */
  controller?: boolean;
  /** Only one that was kept knows these: what the guest calls themselves, and when the host was asked, if they have not answered. */
  name?: string;
  asked?: number;
}

/** What this page came with. */
export type Entry = Invitation | { ticket: string; name: string; host?: string; controller?: boolean };

/** At least 128 bits, as hex or base64 for addresses. */
const SECRET = /^[A-Za-z0-9_-]{22,128}$/;
const TICKET_KEY = 'roadie.jam-ticket';
const INVITATION_KEY = 'roadie.jam-invitation';

/** What this needs from the page, so that tests can bring their own. */
export interface PageAddress {
  location: Pick<Location, 'hash' | 'pathname' | 'search'>;
  history: Pick<History, 'replaceState' | 'state'>;
  sessionStorage: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;
}

/** Null when this page is nobody's guest. */
export function takeEntry(page: PageAddress = globalThis as unknown as PageAddress): Entry | null {
  return takeInvitation(page) ?? readTicket(page) ?? readInvitation(page);
}

/** Pages on this computer itself are never somebody else's. */
const AT_HOME = /^(localhost|127\.0\.0\.1|\[::1\])$/;
const ANSWER_MS = 3000;

/**
 * Whether this page comes from a session's own server, though without a secret: it was reloaded after the
 * end, or opened from the list of recent pages. Only such a server knows `/jam`.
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
  const invitation: Invitation = {
    secret: SECRET.test(found) ? found : null,
    ...(from && { from }),
    ...(controller && { controller: true }),
  };
  forgetTicket(page);
  // At once: the rest of the app still has to be loaded, and a reload in the meantime must not lose it.
  keepInvitation(invitation, page);
  return invitation;
}

/** For a page that is reloaded before the host has said yes. One without its secret is of no use. */
export function keepInvitation(
  invitation: Invitation,
  { sessionStorage }: PageAddress = globalThis as unknown as PageAddress,
): void {
  try {
    if (invitation.secret === null) sessionStorage.removeItem(INVITATION_KEY);
    else sessionStorage.setItem(INVITATION_KEY, JSON.stringify(invitation));
  } catch {
    // A browser without room for it: after a reload the link has to be opened again.
  }
}

export function forgetInvitation({ sessionStorage }: PageAddress = globalThis as unknown as PageAddress): void {
  sessionStorage?.removeItem(INVITATION_KEY);
}

function readInvitation({ sessionStorage }: PageAddress): Invitation | null {
  const { secret, from, controller, name, asked } = readKept(sessionStorage, INVITATION_KEY);
  if (typeof secret !== 'string' || !SECRET.test(secret)) return null;
  return {
    secret,
    ...(typeof from === 'string' && { from }),
    ...(controller === true && { controller: true }),
    ...(typeof name === 'string' && { name }),
    ...(typeof asked === 'number' && { asked }),
  };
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
