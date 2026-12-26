/**
 * The way in: the secret after the `#` of the link, and the ticket that lets a guest come back.
 *
 *     https://host/#join=<secret>
 *     https://host/#join=<secret>&from=Sam       the host's name, for the first page to say who invites
 *
 * Browsers never send what follows the `#` anywhere, so the secret reaches nobody but this page. It is
 * taken out of the visible address at once and lives in this page's memory only. After being let in, the
 * guest has a ticket of their own, which is good for coming back but not for inviting anybody. It is
 * kept in `sessionStorage`: it survives a reload and ends with the tab.
 */

/** What a link says. The secret is null when only a part of it arrived. The name is just what somebody wrote. */
export interface Invitation {
  secret: string | null;
  from?: string;
  /** True when the link carries `&mode=controller` for companion pedalboard pairing. */
  controller?: boolean;
}

/** What this page came with. */
export type Entry = Invitation | { ticket: string; name: string; host?: string; controller?: boolean };

/** At least 128 bits, as hex or base64 for addresses. */
const SECRET = /^[A-Za-z0-9_-]{22,128}$/;
const TICKET_KEY = 'roadie.jam-ticket';

/** What this needs from the page, so that tests can bring their own. */
export interface PageAddress {
  location: Pick<Location, 'hash' | 'pathname' | 'search'>;
  history: Pick<History, 'replaceState' | 'state'>;
  sessionStorage: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;
}

/** Null when this page is nobody's guest. */
export function takeEntry(page: PageAddress = globalThis as unknown as PageAddress): Entry | null {
  const invitation = takeInvitation(page);
  if (!invitation) return readTicket(page);
  forgetTicket(page);
  return invitation;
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

/** Null when the address has none. It is gone from the address, and from the history, afterwards. */
export function takeInvitation({ location, history }: PageAddress = globalThis as unknown as PageAddress): Invitation | null {
  const [, found, rest] = /^#join=([^&]*)(.*)$/s.exec(location?.hash ?? '') ?? [];
  if (found === undefined) return null;
  history.replaceState(history.state, '', location.pathname + location.search);
  const params = new URLSearchParams(rest);
  const from = params.get('from') ?? undefined;
  const controller = params.get('mode') === 'controller';
  return {
    secret: SECRET.test(found) ? found : null,
    ...(from && { from }),
    ...(controller && { controller: true }),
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
  try {
    const kept = JSON.parse(sessionStorage?.getItem(TICKET_KEY) ?? 'null') as Record<string, unknown> | null;
    if (typeof kept?.ticket !== 'string' || typeof kept.name !== 'string') return null;
    return {
      ticket: kept.ticket,
      name: kept.name,
      ...(typeof kept.host === 'string' && { host: kept.host }),
      ...(kept.controller === true && { controller: true }),
    };
  } catch {
    return null;
  }
}
