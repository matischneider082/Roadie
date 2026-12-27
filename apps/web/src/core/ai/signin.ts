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
const BRIDGE_URL_KEY = 'roadie-signin-bridge-url';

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

/** Accept only loopback HTTP (`127.0.0.1`, `localhost`, `[::1]`) or `https://` bridge URLs. */
export function validateBridgeUrl(raw: string): string | null {
  try {
    const url = new URL(raw.trim());
    if (url.username || url.password || url.search || url.hash) return null;
    const isLoopback =
      url.hostname === '127.0.0.1' || url.hostname === 'localhost' || url.hostname === '[::1]';
    if (url.protocol === 'https:' || (url.protocol === 'http:' && isLoopback)) {
      return url.origin;
    }
    return null;
  } catch {
    return null;
  }
}

/** Resolve the bridge URL from `?bridge=`, `window.__ROADIE_BRIDGE__`, saved preference, or default. */
export function resolveBridgeUrl(): string {
  const win = globalThis as { __ROADIE_BRIDGE__?: string; location?: Location };
  if (win.location?.search) {
    const param = new URLSearchParams(win.location.search).get('bridge');
    const validated = param ? validateBridgeUrl(param) : null;
    if (validated) return validated;
  }
  if (win.__ROADIE_BRIDGE__) {
    const validated = validateBridgeUrl(win.__ROADIE_BRIDGE__);
    if (validated) return validated;
  }
  const shelf = tokenShelf();
  const saved = safeGet(shelf, BRIDGE_URL_KEY);
  const validated = saved ? validateBridgeUrl(saved) : null;
  return validated ?? DEFAULT_BRIDGE_URL;
}

// ---------------------------------------------------------------- bridge HTTP/SSE client

/** Client wrapper managing pairing token lifecycle and typed `roadie-signin/v1` calls. */
export class SignInBridge {
  readonly baseUrl: string;
  readonly #fetchImpl: typeof fetch;
  readonly #shelf: Shelf | null;
  #token: string | null;

  constructor(options: { baseUrl?: string; fetchImpl?: typeof fetch; shelf?: Shelf | null } = {}) {
    const candidate = options.baseUrl ? validateBridgeUrl(options.baseUrl) : resolveBridgeUrl();
    if (!candidate) {
      throw new Error('Bridge URL must be localhost/127.0.0.1 or https://.');
    }
    this.baseUrl = candidate;
    this.#fetchImpl = options.fetchImpl ?? globalThis.fetch.bind(globalThis);
    this.#shelf = options.shelf === undefined ? tokenShelf() : options.shelf;
    this.#token = safeGet(this.#shelf, TOKEN_STORAGE_KEY);
  }

  /** Whether this browser currently holds a pairing token. */
  get paired(): boolean {
    return Boolean(this.#token);
  }

  /** Zero-leak bridge discovery check (`GET /v1/hello`). */
  async hello(): Promise<{ protocol: string; version: number; agUi?: boolean; providers: SubscriptionProviderId[] }> {
    const resp = await this.#fetchImpl(`${this.baseUrl}/v1/hello`, { method: 'GET' });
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
    const resp = await this.#fetchImpl(`${this.baseUrl}/v1/pair/start`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ codeChallenge, appName }),
    });
    if (!resp.ok) throw new Error('Could not start pairing with Roadie Desktop.');
    return { pair: (await resp.json()) as PairStartResult, verifier };
  }

  /** Poll `POST /v1/pair/finish` with the PKCE verifier until approved, denied, or expired. */
  async pollPairFinish(pairId: string, codeVerifier: string): Promise<PairFinishResult> {
    const resp = await this.#fetchImpl(`${this.baseUrl}/v1/pair/finish`, {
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
    this.#token = data.token;
    safeSet(this.#shelf, TOKEN_STORAGE_KEY, data.token);
    safeSet(this.#shelf, BRIDGE_URL_KEY, this.baseUrl);
    return data;
  }

  /** Revoke the active pairing token both locally and on the bridge. */
  async revoke(): Promise<void> {
    if (this.#token) {
      await this.#fetchImpl(`${this.baseUrl}/v1/pair/revoke`, {
        method: 'POST',
        headers: this.#authHeaders(),
      }).catch(() => {});
    }
    this.#token = null;
    safeRemove(this.#shelf, TOKEN_STORAGE_KEY);
  }

  /** Fetch sanitized account statuses and active sign-in flows. */
  async accounts(): Promise<{ providers: SubscriptionAccount[]; flows: SignInFlow[] }> {
    const resp = await this.#fetchImpl(`${this.baseUrl}/v1/accounts`, {
      method: 'GET',
      headers: this.#authHeaders(),
    });
    if (resp.status === 401 || resp.status === 403) {
      this.#token = null;
      safeRemove(this.#shelf, TOKEN_STORAGE_KEY);
      throw new Error('Pairing expired. Pair this browser again.');
    }
    if (!resp.ok) throw new Error('Could not read subscription status.');
    return (await resp.json()) as { providers: SubscriptionAccount[]; flows: SignInFlow[] };
  }

  /** Trigger official browser/device OAuth login on the local bridge. */
  async startSignIn(provider: SubscriptionProviderId, openBrowser = false): Promise<SignInFlow> {
    const resp = await this.#fetchImpl(`${this.baseUrl}/v1/accounts/${provider}/signin`, {
      method: 'POST',
      headers: this.#authHeaders(true),
      body: JSON.stringify({ openBrowser }),
    });
    if (!resp.ok) throw new Error('Could not start sign-in.');
    return (await resp.json()) as SignInFlow;
  }

  /** Cancel an active login subprocess on the local bridge. */
  async cancelSignIn(provider: SubscriptionProviderId): Promise<SignInFlow> {
    const resp = await this.#fetchImpl(`${this.baseUrl}/v1/accounts/${provider}/cancel`, {
      method: 'POST',
      headers: this.#authHeaders(),
    });
    if (!resp.ok) throw new Error('Could not cancel sign-in.');
    return (await resp.json()) as SignInFlow;
  }

  /** Sign out of a subscription provider via its official logout subcommand. */
  async signOut(provider: SubscriptionProviderId): Promise<{ ok: boolean; message: string }> {
    const resp = await this.#fetchImpl(`${this.baseUrl}/v1/accounts/${provider}/signout`, {
      method: 'POST',
      headers: this.#authHeaders(),
    });
    return (await resp.json()) as { ok: boolean; message: string };
  }

  /** Fetch boolean Keychain presence for each API provider (never exposes secrets). */
  async keys(): Promise<KeyVaultStatus> {
    const resp = await this.#fetchImpl(`${this.baseUrl}/v1/keys`, {
      method: 'GET',
      headers: this.#authHeaders(),
    });
    if (resp.status === 401 || resp.status === 403) {
      this.#token = null;
      safeRemove(this.#shelf, TOKEN_STORAGE_KEY);
      throw new Error('Pairing expired. Pair this browser again.');
    }
    if (!resp.ok) throw new Error('Could not read Keychain status.');
    return (await resp.json()) as KeyVaultStatus;
  }

  /** Save an API key straight into the OS Keychain via the paired loopback bridge. */
  async saveKey(provider: KeyProviderId, key: string, verify = true): Promise<KeyActionResult> {
    const resp = await this.#fetchImpl(`${this.baseUrl}/v1/keys/${keyRouteSegment(provider)}`, {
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
    const resp = await this.#fetchImpl(`${this.baseUrl}/v1/keys/${keyRouteSegment(provider)}/test`, {
      method: 'POST',
      headers: this.#authHeaders(),
    });
    const data = (await resp.json()) as KeyActionResult;
    if (!resp.ok && !data.error) throw new Error('Could not test API key.');
    return data;
  }

  /** Remove a Keychain-stored API key from the OS credential store. */
  async forgetKey(provider: KeyProviderId): Promise<KeyActionResult> {
    const resp = await this.#fetchImpl(`${this.baseUrl}/v1/keys/${keyRouteSegment(provider)}/forget`, {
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
    const resp = await this.#fetchImpl(`${this.baseUrl}/v1/ag-ui`, {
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
    if (!resp.ok || !resp.body) {
      throw new Error('Could not reach the local AG-UI bridge.');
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
