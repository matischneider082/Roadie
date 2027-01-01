/**
 * Zero-dependency browser client for `roadie-signin/v1` and AG-UI SSE (`POST /v1/ag-ui`).
 *
 * Uses WebCrypto PKCE (`S256`) + human Short Authentication String (SAS) pairing against the
 * player's localhost bridge (`127.0.0.1:47621`), or any validated `https://` self-hosted bridge.
 * Never reads or persists provider OAuth tokens; only stores the origin-bound bridge pairing token.
 */
import { CARD_EVENT_NAME, parseAgUiStream, type AgUiEvent, type GenerativeCard, type JsonPatchOp } from './agui';
import type { Brain } from './brain';
import { isSharedAddress, type Shelf } from './keys';
import type { Ask, Problem, Reply } from './types';

// ---------------------------------------------------------------- constants & types

/** Default localhost bridge address run by Roadie Desktop or `roadie --signin-bridge`. */
export const DEFAULT_BRIDGE_URL = 'http://127.0.0.1:47621';
/** Wire protocol name checked against `GET /v1/hello`. */
export const BRIDGE_PROTOCOL = 'roadie-signin/v1';
const TOKEN_STORAGE_KEY = 'roadie-signin-bridge-token';
const TOKEN_ORIGIN_KEY = 'roadie-signin-bridge-token-origin';
const BRIDGE_URL_KEY = 'roadie-signin-bridge-url';

/** In-tab bridge URL explicitly confirmed by the user (never auto-adopted from `?bridge=`). */
let sessionConfirmedBridgeUrl: string | null = null;

/** Supported subscription CLI provider identifiers. */
export type SubscriptionProviderId = 'antigravity' | 'claude' | 'chatgpt';

/** Keychain-backed API provider identifiers matching `rh_ai::Provider`. */
export type KeyProviderId = 'claude' | 'openAi' | 'gemini' | 'openRouter';

/** Public boolean presence status returned by `GET /v1/keys` (never returns key bytes). */
export interface KeyVaultProvider {
  id: KeyProviderId;
  name: string;
  stored: boolean;
}

/** Response returned by `GET /v1/keys`. */
export interface KeyVaultStatus {
  store: string;
  providers: KeyVaultProvider[];
}

/** Response returned by `POST /v1/keys/:provider` and `POST /v1/keys/:provider/test`. */
export interface KeyActionResult {
  ok: boolean;
  provider: string;
  stored?: boolean;
  verified?: boolean | null;
  say?: string;
  error?: string;
}

/** Public account status returned by `GET /v1/accounts` (never includes paths or emails). */
export interface SubscriptionAccount {
  provider: SubscriptionProviderId;
  installed: boolean;
  signedIn: boolean;
  detail: string | null;
  models: string[];
  defaultModel: string;
  loginHint: string;
  installUrl: string;
}

/** Live login progress for a subscription provider. */
export type SignInState =
  | { kind: 'idle' }
  | { kind: 'waiting'; url: string | null; deviceCode: string | null; note: string }
  | { kind: 'succeeded' }
  | { kind: 'failed'; message: string }
  | { kind: 'cancelled' };

/** Snapshot tying a provider to its current sign-in flow state. */
export interface SignInFlow {
  provider: SubscriptionProviderId;
  state: SignInState;
}

/** Pending pairing ticket returned by `POST /v1/pair/start`. */
export interface PairStartResult {
  pairId: string;
  sasCode: string;
  approvalUrl: string;
  expiresInSecs: number;
}

/** Outcome of polling `POST /v1/pair/finish`. */
export type PairFinishResult =
  | { status: 'pending' }
  | { status: 'denied'; error: string }
  | { status: 'approved'; token: string; origin: string; remember: boolean; expiresInSecs: number };

/** Result bundled at the end of an AG-UI SSE sound-design run. */
export interface AgUiDesignOutcome {
  reply: Reply;
  cards: GenerativeCard[];
  deltas: JsonPatchOp[];
}

// ---------------------------------------------------------------- WebCrypto PKCE (S256)

/** Encode raw bytes as unpadded RFC 4648 base64url. */
export function base64UrlEncode(bytes: Uint8Array): string {
  let binary = '';
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

/** Generate a cryptographically random RFC 7636 PKCE code verifier (43 chars). */
export function generateCodeVerifier(): string {
  const bytes = new Uint8Array(32);
  crypto.getRandomValues(bytes);
  return base64UrlEncode(bytes);
}

/** Derive an RFC 7636 `S256` challenge matching Rust `rh_ai::repro::sha256`. */
export async function deriveCodeChallenge(verifier: string): Promise<string> {
  const encoded = new TextEncoder().encode(verifier);
  const digest = await crypto.subtle.digest('SHA-256', encoded);
  return base64UrlEncode(new Uint8Array(digest));
}

// ---------------------------------------------------------------- bridge URL guard

/** Return whether `raw` targets this computer's loopback interface (`127.0.0.1`, `localhost`, `[::1]`). */
export function isLoopbackBridgeUrl(raw: string): boolean {
  try {
    const url = new URL(raw.trim());
    if (url.protocol !== 'http:' && url.protocol !== 'https:') return false;
    return url.hostname === '127.0.0.1' || url.hostname === 'localhost' || url.hostname === '[::1]';
  } catch {
    return false;
  }
}

/** Accept only loopback HTTP (`127.0.0.1`, `localhost`, `[::1]`) or `https://` bridge origins. */
export function validateBridgeUrl(raw: string): string | null {
  try {
    const url = new URL(raw.trim());
    if (url.username || url.password || url.search || url.hash || url.pathname !== '/') return null;
    if (url.protocol === 'https:' || (url.protocol === 'http:' && isLoopbackBridgeUrl(url.origin))) {
      return url.origin;
    }
    return null;
  } catch {
    return null;
  }
}

/** Validate a bridge-returned pairing approval URL so it stays on the bridge origin and under `/pair/`. */
export function validateApprovalUrl(raw: string, bridgeBaseUrl: string): string | null {
  try {
    const url = new URL(raw.trim());
    const bridge = new URL(bridgeBaseUrl);
    if (url.username || url.password || url.hash) return null;
    if (!url.pathname.startsWith('/pair/') || url.pathname.length <= '/pair/'.length) return null;
    if (url.pathname.split('/').includes('..')) return null;
    const sameOrigin = url.origin === bridge.origin;
    const sameLoopbackPort =
      url.protocol === 'http:' &&
      bridge.protocol === 'http:' &&
      isLoopbackBridgeUrl(url.origin) &&
      isLoopbackBridgeUrl(bridge.origin) &&
      url.port === bridge.port;
    return sameOrigin || sameLoopbackPort ? url.href : null;
  } catch {
    return null;
  }
}

/** Validate an external link returned by the bridge before opening it in a new tab. */
export function validateExternalUrl(raw: string, options: { allowLoopbackHttp?: boolean } = {}): string | null {
  try {
    const url = new URL(raw.trim());
    if (url.username || url.password) return null;
    if (url.protocol === 'https:') return url.href;
    if (options.allowLoopbackHttp && url.protocol === 'http:' && isLoopbackBridgeUrl(url.origin)) {
      return url.href;
    }
    return null;
  } catch {
    return null;
  }
}

/** Read a `?bridge=` override requested by the page URL without activating it automatically. */
export function requestedBridgeUrl(
  location: Pick<Location, 'search'> | undefined = (globalThis as { location?: Pick<Location, 'search'> }).location,
): string | null {
  if (!location?.search) return null;
  const param = new URLSearchParams(location.search).get('bridge');
  return param ? validateBridgeUrl(param) : null;
}

/** Explicitly confirm a validated bridge URL for the current tab session. */
export function confirmBridgeUrl(raw: string): string | null {
  const validated = validateBridgeUrl(raw);
  if (!validated) return null;
  sessionConfirmedBridgeUrl = validated;
  return validated;
}

/** Clear any in-tab confirmed bridge override and optionally forget a saved loopback override. */
export function clearConfirmedBridgeUrl(shelf: Shelf | null = tokenShelf()): void {
  sessionConfirmedBridgeUrl = null;
  safeRemove(shelf, BRIDGE_URL_KEY);
}

/**
 * Resolve the active trusted bridge URL from in-tab user confirmation, `window.__ROADIE_BRIDGE__`,
 * a saved loopback preference, or the default (`127.0.0.1:47621`).
 *
 * Deliberately never auto-adopts `?bridge=` from the URL query string without explicit user consent,
 * and never auto-restores a non-loopback `https://` bridge from browser storage.
 */
export function resolveBridgeUrl(shelf: Shelf | null = tokenShelf()): string {
  if (sessionConfirmedBridgeUrl) return sessionConfirmedBridgeUrl;
  const win = globalThis as { __ROADIE_BRIDGE__?: string };
  if (win.__ROADIE_BRIDGE__) {
    const validated = validateBridgeUrl(win.__ROADIE_BRIDGE__);
    if (validated) return validated;
  }
  const saved = safeGet(shelf, BRIDGE_URL_KEY);
  const validated = saved ? validateBridgeUrl(saved) : null;
  if (validated && isLoopbackBridgeUrl(validated)) return validated;
  return DEFAULT_BRIDGE_URL;
}

// ---------------------------------------------------------------- bridge HTTP/SSE client

/** Nobody answered at the address. Every browser has words of its own for that, none of which help. */
export class BridgeAway extends Error {}

/** Client wrapper managing pairing token lifecycle and typed `roadie-signin/v1` calls. */
export class SignInBridge {
  readonly baseUrl: string;
  readonly isLoopback: boolean;
  readonly #fetchImpl: typeof fetch;
  readonly #shelf: Shelf | null;
  #token: string | null;

  constructor(options: { baseUrl?: string; fetchImpl?: typeof fetch; shelf?: Shelf | null } = {}) {
    const shelf = options.shelf === undefined ? tokenShelf() : options.shelf;
    const candidate = options.baseUrl ? validateBridgeUrl(options.baseUrl) : resolveBridgeUrl(shelf);
    if (!candidate) {
      throw new Error('Bridge URL must be localhost/127.0.0.1 or https://.');
    }
    this.baseUrl = candidate;
    this.isLoopback = isLoopbackBridgeUrl(candidate);
    this.#fetchImpl = options.fetchImpl ?? globalThis.fetch.bind(globalThis);
    this.#shelf = shelf;
    this.#token = this.#loadToken();
  }

  /** Whether this browser currently holds a pairing token bound to `this.baseUrl`. */
  get paired(): boolean {
    return Boolean(this.#token);
  }

  /** Zero-leak bridge discovery check (`GET /v1/hello`). */
  async hello(): Promise<{ protocol: string; version: number; agUi?: boolean; providers: SubscriptionProviderId[] }> {
    const resp = await this.#fetch('/v1/hello', { method: 'GET' });
    if (!resp.ok) throw new Error('Bridge did not answer /v1/hello.');
    const data = (await resp.json()) as {
      protocol: string;
      version: number;
      agUi?: boolean;
      providers: SubscriptionProviderId[];
    };
    if (data.protocol !== BRIDGE_PROTOCOL) {
      throw new Error(`Unexpected bridge protocol: ${data.protocol}`);
    }
    return data;
  }

  /** Initiate PKCE + human SAS pairing; returns `{ pair, verifier }`. */
  async startPair(appName = 'Roadie Web'): Promise<{ pair: PairStartResult; verifier: string }> {
    const verifier = generateCodeVerifier();
    const codeChallenge = await deriveCodeChallenge(verifier);
    const resp = await this.#fetch('/v1/pair/start', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ codeChallenge, appName }),
    });
    if (!resp.ok) throw new Error('Could not start pairing with Roadie Desktop.');
    const pair = (await resp.json()) as PairStartResult;
    const approvalUrl = validateApprovalUrl(pair.approvalUrl, this.baseUrl);
    if (!approvalUrl) {
      throw new Error('Bridge returned an unexpected approval URL.');
    }
    return { pair: { ...pair, approvalUrl }, verifier };
  }

  /** Poll `POST /v1/pair/finish` with the PKCE verifier until approved, denied, or expired. */
  async pollPairFinish(pairId: string, codeVerifier: string): Promise<PairFinishResult> {
    const resp = await this.#fetch('/v1/pair/finish', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ pairId, codeVerifier }),
    });
    const data = (await resp.json()) as PairFinishResult & { error?: string };
    if (resp.status === 202) return { status: 'pending' };
    if (resp.status === 403 && data.status === 'denied') {
      return { status: 'denied', error: data.error ?? 'Pairing was denied.' };
    }
    if (!resp.ok || data.status !== 'approved') {
      throw new Error(data.error ?? 'Pairing failed or expired.');
    }
    this.#saveToken(data.token);
    return data;
  }

  /** Revoke the active pairing token both locally and on the bridge. */
  async revoke(): Promise<void> {
    if (this.#token) {
      await this.#fetch('/v1/pair/revoke', {
        method: 'POST',
        headers: this.#authHeaders(),
      }).catch(() => {});
    }
    this.#clearToken();
  }

  /** Fetch sanitized account statuses and active sign-in flows. */
  async accounts(): Promise<{ providers: SubscriptionAccount[]; flows: SignInFlow[] }> {
    const resp = await this.#fetch('/v1/accounts', {
      method: 'GET',
      headers: this.#authHeaders(),
    });
    if (resp.status === 401 || resp.status === 403) {
      this.#clearToken();
      throw new Error('Pairing expired. Pair this browser again.');
    }
    if (!resp.ok) throw new Error('Could not read subscription status.');
    return (await resp.json()) as { providers: SubscriptionAccount[]; flows: SignInFlow[] };
  }

  /** Trigger official browser/device OAuth login on the local bridge. */
  async startSignIn(provider: SubscriptionProviderId, openBrowser = false): Promise<SignInFlow> {
    const resp = await this.#fetch(`/v1/accounts/${provider}/signin`, {
      method: 'POST',
      headers: this.#authHeaders(true),
      body: JSON.stringify({ openBrowser }),
    });
    if (!resp.ok) throw new Error('Could not start sign-in.');
    return (await resp.json()) as SignInFlow;
  }

  /** Cancel an active login subprocess on the local bridge. */
  async cancelSignIn(provider: SubscriptionProviderId): Promise<SignInFlow> {
    const resp = await this.#fetch(`/v1/accounts/${provider}/cancel`, {
      method: 'POST',
      headers: this.#authHeaders(),
    });
    if (!resp.ok) throw new Error('Could not cancel sign-in.');
    return (await resp.json()) as SignInFlow;
  }

  /** Sign out of a subscription provider via its official logout subcommand. */
  async signOut(provider: SubscriptionProviderId): Promise<{ ok: boolean; message: string }> {
    const resp = await this.#fetch(`/v1/accounts/${provider}/signout`, {
      method: 'POST',
      headers: this.#authHeaders(),
    });
    return (await resp.json()) as { ok: boolean; message: string };
  }

  /** Fetch boolean Keychain presence for each API provider (never exposes secrets). */
  async keys(): Promise<KeyVaultStatus> {
    const resp = await this.#fetch('/v1/keys', {
      method: 'GET',
      headers: this.#authHeaders(),
    });
    if (resp.status === 401 || resp.status === 403) {
      this.#clearToken();
      throw new Error('Pairing expired. Pair this browser again.');
    }
    if (!resp.ok) throw new Error('Could not read Keychain status.');
    return (await resp.json()) as KeyVaultStatus;
  }

  /**
   * Save an API key into the bridge's credential store.
   *
   * Refuses to transmit raw API keys to non-loopback bridges unless `options.allowRemoteKeyUpload`
   * is explicitly set after clear user consent.
   */
  async saveKey(
    provider: KeyProviderId,
    key: string,
    verify = true,
    options: { allowRemoteKeyUpload?: boolean } = {},
  ): Promise<KeyActionResult> {
    if (!this.isLoopback && !options.allowRemoteKeyUpload) {
      throw new Error('Refusing to send an API key to a remote bridge without explicit confirmation.');
    }
    const resp = await this.#fetch(`/v1/keys/${keyRouteSegment(provider)}`, {
      method: 'POST',
      headers: this.#authHeaders(true),
      body: JSON.stringify({ key, verify }),
    });
    const data = (await resp.json()) as KeyActionResult;
    if (!resp.ok && !data.error) throw new Error('Could not save API key to Keychain.');
    return data;
  }

  /** Test a Keychain-stored API key without returning or exposing it. */
  async testKey(provider: KeyProviderId): Promise<KeyActionResult> {
    const resp = await this.#fetch(`/v1/keys/${keyRouteSegment(provider)}/test`, {
      method: 'POST',
      headers: this.#authHeaders(),
    });
    const data = (await resp.json()) as KeyActionResult;
    if (!resp.ok && !data.error) throw new Error('Could not test API key.');
    return data;
  }

  /** Remove a Keychain-stored API key from the OS credential store. */
  async forgetKey(provider: KeyProviderId): Promise<KeyActionResult> {
    const resp = await this.#fetch(`/v1/keys/${keyRouteSegment(provider)}/forget`, {
      method: 'POST',
      headers: this.#authHeaders(),
    });
    const data = (await resp.json()) as KeyActionResult;
    if (!resp.ok && !data.error) throw new Error('Could not remove API key.');
    return data;
  }

  /** Stream a sound-design run over AG-UI SSE (`POST /v1/ag-ui`), emitting live cards and deltas. */
  async designAgUi(
    provider: SubscriptionProviderId | KeyProviderId,
    model: string,
    ask: Ask,
    onEvent: (event: AgUiEvent) => void,
    signal?: AbortSignal,
    mode: 'subscription' | 'apiKey' = 'subscription',
  ): Promise<AgUiDesignOutcome> {
    const threadId = `roadie-${Date.now().toString(36)}`;
    const runId = `run-${Math.random().toString(36).slice(2, 10)}`;
    const forwardedProps =
      mode === 'apiKey' ? { mode: 'apiKey', provider, model, ask } : { provider, model, ask };
    const resp = await this.#fetch('/v1/ag-ui', {
      method: 'POST',
      headers: this.#authHeaders(true),
      body: JSON.stringify({
        threadId,
        runId,
        state: { currentPatch: ask.current },
        messages: [{ id: `u-${runId}`, role: 'user', content: ask.wish }],
        forwardedProps,
      }),
      signal,
    });
    if (resp.status === 401 || resp.status === 403) {
      this.#clearToken();
      throw new Error('Pairing expired. Pair this browser again.');
    }
    if (!resp.ok || !resp.body) {
      throw new Error('Could not reach the sign-in bridge.');
    }
    const cards: GenerativeCard[] = [];
    const deltas: JsonPatchOp[] = [];
    let reply: Reply | null = null;
    let runError: string | null = null;

    await parseAgUiStream(resp.body, (event) => {
      onEvent(event);
      if (event.type === 'STATE_DELTA') deltas.push(...event.delta);
      else if (event.type === 'CUSTOM' && event.name === CARD_EVENT_NAME && event.value) {
        cards.push(event.value as GenerativeCard);
      } else if (event.type === 'RUN_FINISHED' && event.result?.reply) {
        reply = event.result.reply;
        if (event.result.cards && cards.length === 0) cards.push(...event.result.cards);
      } else if (event.type === 'RUN_ERROR') {
        runError = event.message;
      }
    });
    if (runError) throw new Error(runError);
    if (!reply) throw new Error('The AG-UI stream ended without a sound reply.');
    return { reply, cards, deltas };
  }

  /** Send a bridge request with no cookies, no caching, no referrer, and no redirect following. */
  async #fetch(path: string, init: RequestInit): Promise<Response> {
    const resp = await this.#fetchImpl(`${this.baseUrl}${path}`, {
      ...init,
      credentials: 'omit',
      referrerPolicy: 'no-referrer',
      cache: 'no-store',
      redirect: 'manual',
    }).catch((reason: unknown) => {
      if (init.signal?.aborted) throw reason;
      throw new BridgeAway(
        this.isLoopback
          ? 'The Roadie desktop app does not answer. Is it still open?'
          : `${this.baseUrl} does not answer.`,
      );
    });
    if (resp.type === 'opaqueredirect' || (resp.status >= 300 && resp.status < 400)) {
      throw new Error('Bridge redirected the request; refusing to follow redirects.');
    }
    return resp;
  }

  /** Load a stored token only if it is bound to `this.baseUrl` (or legacy unbound default loopback). */
  #loadToken(): string | null {
    const token = safeGet(this.#shelf, TOKEN_STORAGE_KEY);
    if (!token) return null;
    const storedOrigin = safeGet(this.#shelf, TOKEN_ORIGIN_KEY);
    if (storedOrigin === this.baseUrl) return token;
    if (storedOrigin === null && this.baseUrl === DEFAULT_BRIDGE_URL) return token;
    return null;
  }

  /** Persist a newly minted token bound strictly to `this.baseUrl`; persist URL only for loopback bridges. */
  #saveToken(token: string): void {
    this.#token = token;
    safeSet(this.#shelf, TOKEN_STORAGE_KEY, token);
    safeSet(this.#shelf, TOKEN_ORIGIN_KEY, this.baseUrl);
    if (this.isLoopback) {
      safeSet(this.#shelf, BRIDGE_URL_KEY, this.baseUrl);
    }
  }

  /** Forget the in-memory token and remove stored token only if it belongs to `this.baseUrl`. */
  #clearToken(): void {
    this.#token = null;
    const storedOrigin = safeGet(this.#shelf, TOKEN_ORIGIN_KEY);
    if (storedOrigin === this.baseUrl || (storedOrigin === null && this.baseUrl === DEFAULT_BRIDGE_URL)) {
      safeRemove(this.#shelf, TOKEN_STORAGE_KEY);
      safeRemove(this.#shelf, TOKEN_ORIGIN_KEY);
    }
  }

  /** Build exact Authorization header (plus optional JSON Content-Type). */
  #authHeaders(json = false): Record<string, string> {
    const headers: Record<string, string> = {};
    if (this.#token) headers.Authorization = `Bearer ${this.#token}`;
    if (json) headers['Content-Type'] = 'application/json';
    return headers;
  }
}

// ---------------------------------------------------------------- zero-install chat-app helpers

/** Map a camelCase web `KeyProviderId` to its lowercase bridge route segment. */
function keyRouteSegment(provider: KeyProviderId): string {
  return provider.toLowerCase();
}

/** Build a ready-to-paste sound-design prompt for Claude, ChatGPT, or Antigravity mobile/web apps. */
export async function buildChatAppPrompt(ask: Ask, brain: Brain): Promise<string> {
  const { prompt } = await brain.buildPrompt(ask);
  return prompt;
}

/** Validate, repair, and loudness-level a reply pasted back from a chat app. */
export async function parseChatAppReply(
  rawText: string,
  brain: Brain,
): Promise<{ reply: Reply } | { problem: Problem }> {
  return brain.readReply(rawText);
}

// ---------------------------------------------------------------- origin-scoped storage

/** Keep bridge tokens in `localStorage` on private hosts, and `sessionStorage` on shared origins. */
function tokenShelf(): Shelf | null {
  try {
    return isSharedAddress() ? globalThis.sessionStorage ?? null : globalThis.localStorage ?? null;
  } catch {
    return null;
  }
}

/** Safely read a string key when storage may be disabled. */
function safeGet(shelf: Shelf | null, key: string): string | null {
  try {
    return shelf?.getItem(key) ?? null;
  } catch {
    return null;
  }
}

/** Safely persist a string key when storage may be disabled. */
function safeSet(shelf: Shelf | null, key: string, value: string): void {
  try {
    shelf?.setItem(key, value);
  } catch {
    // Storage disabled; pairing stays active for the lifetime of this tab.
  }
}

/** Safely remove a string key when storage may be disabled. */
function safeRemove(shelf: Shelf | null, key: string): void {
  try {
    shelf?.removeItem(key);
  } catch {
    // Nothing persisted to remove.
  }
}
