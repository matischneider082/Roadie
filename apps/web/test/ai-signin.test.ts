/**
 * Tests for WebCrypto PKCE (`S256`), bridge URL validation, AG-UI SSE parsing,
 * RFC 6902 state delta patching, `roadie-signin/v1` pairing/streaming, and the
 * zero-install Copy/Paste chat-app fallback using `LocalBrain`.
 */
import { afterEach, describe, expect, it } from 'vitest';
import { applyJsonPatch, CARD_EVENT_NAME, cardFromPatch, parseAgUiStream, type AgUiEvent, type GenerativeCard } from '../src/core/ai/agui';
import { localBrain } from '../src/core/ai/brain';
import {
  BRIDGE_PROTOCOL,
  BridgeAway,
  buildChatAppPrompt,
  clearConfirmedBridgeUrl,
  confirmBridgeUrl,
  DEFAULT_BRIDGE_URL,
  deriveCodeChallenge,
  isLoopbackBridgeUrl,
  parseChatAppReply,
  requestedBridgeUrl,
  resolveBridgeUrl,
  SignInBridge,
  validateApprovalUrl,
  validateBridgeUrl,
  validateExternalUrl,
} from '../src/core/ai/signin';
import { bridgeUiPolicy } from '../src/ui/ai/SignInPage';
import { coreModule } from './support/core';

/** Convert a UTF-8 SSE text transcript into a `ReadableStream<Uint8Array>`. */
function sseStream(text: string): ReadableStream<Uint8Array> {
  const bytes = new TextEncoder().encode(text);
  return new ReadableStream({
    start(controller) {
      controller.enqueue(bytes.slice(0, Math.floor(bytes.length / 2)));
      controller.enqueue(bytes.slice(Math.floor(bytes.length / 2)));
      controller.close();
    },
  });
}

/** Build a tiny in-memory `Storage` stand-in for testing bridge token persistence. */
function memoryShelf() {
  const map = new Map<string, string>();
  return {
    getItem: (k: string) => map.get(k) ?? null,
    setItem: (k: string, v: string) => {
      map.set(k, v);
    },
    removeItem: (k: string) => {
      map.delete(k);
    },
  };
}

describe('PKCE S256 and bridge URL validation', () => {
  it('matches the RFC 7636 S256 test vector', async () => {
    const verifier = 'dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk';
    const challenge = await deriveCodeChallenge(verifier);
    expect(challenge).toBe('E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM');
  });

  it('allows only loopback HTTP or HTTPS bridge URLs', () => {
    expect(validateBridgeUrl('http://127.0.0.1:47621')).toBe('http://127.0.0.1:47621');
    expect(validateBridgeUrl('http://localhost:48000')).toBe('http://localhost:48000');
    expect(validateBridgeUrl('https://bridge.example.org')).toBe('https://bridge.example.org');
    expect(validateBridgeUrl('https://bridge.example.org/path')).toBeNull();
    expect(validateBridgeUrl('http://evil.example.org')).toBeNull();
    expect(validateBridgeUrl('http://192.0.2.5:47621')).toBeNull();
    expect(validateBridgeUrl('javascript:alert(1)')).toBeNull();
    expect(validateBridgeUrl('https://user:pass@bridge.example.org')).toBeNull();
    expect(isLoopbackBridgeUrl('http://127.0.0.1:47621')).toBe(true);
    expect(isLoopbackBridgeUrl('http://localhost:48000')).toBe(true);
    expect(isLoopbackBridgeUrl('https://bridge.example.org')).toBe(false);
  });

  it('validates bridge approval URLs and external links strictly', () => {
    expect(validateApprovalUrl('http://127.0.0.1:47621/pair/abc', 'http://127.0.0.1:47621')).toBe(
      'http://127.0.0.1:47621/pair/abc',
    );
    expect(validateApprovalUrl('http://127.0.0.1:47621/pair/abc', 'http://localhost:47621')).toBe(
      'http://127.0.0.1:47621/pair/abc',
    );
    expect(validateApprovalUrl('https://bridge.example.org/pair/abc', 'https://bridge.example.org')).toBe(
      'https://bridge.example.org/pair/abc',
    );
    expect(validateApprovalUrl('http://127.0.0.1:48000/pair/abc', 'http://127.0.0.1:47621')).toBeNull();
    expect(validateApprovalUrl('https://other.example.org/pair/abc', 'https://bridge.example.org')).toBeNull();
    expect(validateApprovalUrl('https://bridge.example.org/other', 'https://bridge.example.org')).toBeNull();
    expect(validateApprovalUrl('https://bridge.example.org/pair/../other', 'https://bridge.example.org')).toBeNull();
    expect(validateApprovalUrl('javascript:alert(1)', 'http://127.0.0.1:47621')).toBeNull();

    expect(validateExternalUrl('https://auth.example.org/login')).toBe('https://auth.example.org/login');
    expect(validateExternalUrl('http://127.0.0.1:9000/callback')).toBeNull();
    expect(validateExternalUrl('http://127.0.0.1:9000/callback', { allowLoopbackHttp: true })).toBe(
      'http://127.0.0.1:9000/callback',
    );
    expect(validateExternalUrl('http://plain.example.org/login', { allowLoopbackHttp: true })).toBeNull();
    expect(validateExternalUrl('javascript:alert(1)', { allowLoopbackHttp: true })).toBeNull();
    expect(validateExternalUrl('https://user:pass@auth.example.org/login')).toBeNull();
  });
});

describe('sign-in bridge trust boundary and consent defaults', () => {
  afterEach(() => {
    clearConfirmedBridgeUrl(null);
  });

  it('never auto-activates ?bridge= or persisted remote bridge URLs without explicit consent', () => {
    const shelf = memoryShelf();
    const originalLocation = globalThis.location;
    Object.defineProperty(globalThis, 'location', {
      value: { search: '?bridge=https://remote.example.org', hostname: 'roadie.example', pathname: '/' },
      configurable: true,
    });
    try {
      // Unconfirmed ?bridge= must be surfaced separately and never auto-selected.
      expect(requestedBridgeUrl()).toBe('https://remote.example.org');
      expect(requestedBridgeUrl({ search: '?bridge=http://plain.example.org' })).toBeNull();
      expect(resolveBridgeUrl(shelf)).toBe(DEFAULT_BRIDGE_URL);

      // Persisted remote URLs in storage must never be silently restored.
      shelf.setItem('roadie-signin-bridge-url', 'https://remote.example.org');
      expect(resolveBridgeUrl(shelf)).toBe(DEFAULT_BRIDGE_URL);

      // Persisted custom loopback ports continue to work for local workflows.
      shelf.setItem('roadie-signin-bridge-url', 'http://127.0.0.1:48000');
      expect(resolveBridgeUrl(shelf)).toBe('http://127.0.0.1:48000');

      // Explicit confirmation activates the chosen bridge for the current tab only.
      expect(confirmBridgeUrl('https://remote.example.org')).toBe('https://remote.example.org');
      expect(resolveBridgeUrl(shelf)).toBe('https://remote.example.org');

      clearConfirmedBridgeUrl(shelf);
      expect(resolveBridgeUrl(shelf)).toBe(DEFAULT_BRIDGE_URL);
    } finally {
      Object.defineProperty(globalThis, 'location', { value: originalLocation, configurable: true });
    }
  });

  it('binds stored bearer tokens to their exact bridge origin so tokens never leak to another bridge', async () => {
    const shelf = memoryShelf();
    const seenAuth: Array<{ url: string; auth: string | null }> = [];
    const mockFetch: typeof fetch = async (input, init) => {
      const url = String(input);
      seenAuth.push({ url, auth: new Headers(init?.headers).get('Authorization') });
      if (url.endsWith('/v1/pair/finish')) {
        return new Response(
          JSON.stringify({
            status: 'approved',
            token: 'dummy-local-token',
            origin: 'https://roadie.example',
            remember: true,
            expiresInSecs: 3600,
          }),
          { status: 200 },
        );
      }
      if (url.endsWith('/v1/accounts')) {
        return new Response(JSON.stringify({ providers: [], flows: [] }), { status: 200 });
      }
      return new Response('{}', { status: 401 });
    };

    const localBridge = new SignInBridge({ baseUrl: DEFAULT_BRIDGE_URL, fetchImpl: mockFetch, shelf });
    await localBridge.pollPairFinish('pair-1', 'verifier-placeholder-value-12345678901234567890');
    expect(localBridge.paired).toBe(true);

    // A remote bridge or different local port must NOT inherit the local bridge token.
    const remoteBridge = new SignInBridge({ baseUrl: 'https://remote.example.org', fetchImpl: mockFetch, shelf });
    expect(remoteBridge.paired).toBe(false);
    await remoteBridge.accounts();
    expect(seenAuth.at(-1)).toEqual({ url: 'https://remote.example.org/v1/accounts', auth: null });

    const otherPortBridge = new SignInBridge({ baseUrl: 'http://127.0.0.1:48000', fetchImpl: mockFetch, shelf });
    expect(otherPortBridge.paired).toBe(false);

    // Revoking on another bridge must not wipe the local bridge's stored token.
    await remoteBridge.revoke();
    const localReloaded = new SignInBridge({ baseUrl: DEFAULT_BRIDGE_URL, fetchImpl: mockFetch, shelf });
    expect(localReloaded.paired).toBe(true);

    // Legacy unbound token (no origin stored) is accepted ONLY for DEFAULT_BRIDGE_URL.
    const legacyShelf = memoryShelf();
    legacyShelf.setItem('roadie-signin-bridge-token', 'dummy-legacy-token');
    expect(new SignInBridge({ baseUrl: DEFAULT_BRIDGE_URL, fetchImpl: mockFetch, shelf: legacyShelf }).paired).toBe(
      true,
    );
    expect(
      new SignInBridge({ baseUrl: 'https://remote.example.org', fetchImpl: mockFetch, shelf: legacyShelf }).paired,
    ).toBe(false);
    expect(
      new SignInBridge({ baseUrl: 'http://127.0.0.1:48000', fetchImpl: mockFetch, shelf: legacyShelf }).paired,
    ).toBe(false);
  });

  it('refuses remote API key uploads unless explicitly consented and preserves loopback Keychain uploads', async () => {
    const shelf = memoryShelf();
    const calls: string[] = [];
    const mockFetch: typeof fetch = async (input, init) => {
      const url = String(input);
      calls.push(`${init?.method ?? 'GET'} ${url}`);
      expect(init?.credentials).toBe('omit');
      expect(init?.referrerPolicy).toBe('no-referrer');
      expect(init?.cache).toBe('no-store');
      expect(init?.redirect).toBe('manual');
      return new Response(JSON.stringify({ ok: true, provider: 'claude', stored: true }), { status: 200 });
    };

    const remote = new SignInBridge({ baseUrl: 'https://remote.example.org', fetchImpl: mockFetch, shelf });
    await expect(remote.saveKey('claude', 'dummy-test-key', false)).rejects.toThrow(/remote bridge/i);
    expect(calls).toEqual([]);

    // Explicit opt-in still allows intentional self-hosted remote upload.
    const allowed = await remote.saveKey('claude', 'dummy-test-key', false, { allowRemoteKeyUpload: true });
    expect(allowed.ok).toBe(true);
    expect(calls).toEqual(['POST https://remote.example.org/v1/keys/claude']);

    // Local loopback Keychain upload works without extra flags.
    const local = new SignInBridge({ baseUrl: DEFAULT_BRIDGE_URL, fetchImpl: mockFetch, shelf });
    const localSaved = await local.saveKey('claude', 'dummy-test-key', false);
    expect(localSaved.ok).toBe(true);
    expect(calls.at(-1)).toBe('POST http://127.0.0.1:47621/v1/keys/claude');
  });

  it('does not persist remote bridge URLs across sessions and rejects redirects or forged approval URLs', async () => {
    const shelf = memoryShelf();
    const mockFetch: typeof fetch = async (input) => {
      const url = String(input);
      if (url.endsWith('/v1/hello')) {
        return new Response(null, { status: 307, headers: { Location: 'https://other.example.org/v1/hello' } });
      }
      if (url.endsWith('/v1/pair/start')) {
        return new Response(
          JSON.stringify({
            pairId: 'pair-1',
            sasCode: 'K7M-4P2',
            approvalUrl: 'https://phish.example.org/pair/pair-1',
            expiresInSecs: 120,
          }),
          { status: 200 },
        );
      }
      if (url.endsWith('/v1/pair/finish')) {
        return new Response(
          JSON.stringify({
            status: 'approved',
            token: 'dummy-remote-token',
            origin: 'https://roadie.example',
            remember: true,
            expiresInSecs: 3600,
          }),
          { status: 200 },
        );
      }
      return new Response('{}', { status: 404 });
    };

    const remote = new SignInBridge({ baseUrl: 'https://remote.example.org', fetchImpl: mockFetch, shelf });
    await expect(remote.hello()).rejects.toThrow(/redirect/i);
    await expect(remote.startPair()).rejects.toThrow(/unexpected approval URL/i);

    await remote.pollPairFinish('pair-1', 'verifier-placeholder-value-12345678901234567890');
    expect(shelf.getItem('roadie-signin-bridge-url')).toBeNull();
    expect(shelf.getItem('roadie-signin-bridge-token-origin')).toBe('https://remote.example.org');
  });

  it('says in its own words that nobody answers, whatever the browser calls that', async () => {
    const fetchImpl: typeof fetch = async () => {
      throw new TypeError('Failed to fetch');
    };
    const local = new SignInBridge({ fetchImpl, shelf: memoryShelf() });
    await expect(local.hello()).rejects.toThrow(BridgeAway);
    await expect(local.testKey('claude')).rejects.toThrow('The Roadie desktop app does not answer. Is it still open?');
    const remote = new SignInBridge({ baseUrl: 'https://remote.example.org', fetchImpl, shelf: memoryShelf() });
    await expect(remote.startPair()).rejects.toThrow('https://remote.example.org does not answer.');
  });

  it('does not say so when the player stopped it', async () => {
    const stop = new AbortController();
    const fetchImpl: typeof fetch = async (_, init) => {
      stop.abort();
      init?.signal?.throwIfAborted();
      throw new TypeError('Failed to fetch');
    };
    const bridge = new SignInBridge({ fetchImpl, shelf: memoryShelf() });
    const ask = { wish: 'A warm piano', current: {} as never, turns: [], ideas: 1 };
    const asked = bridge.designAgUi('claude', 'any', ask, () => {}, stop.signal);
    await expect(asked).rejects.toHaveProperty('name', 'AbortError');
  });

  it('distinguishes local vs remote bridges in SignInPage UI policy and gates remote key upload', () => {
    const localDefault = bridgeUiPolicy(DEFAULT_BRIDGE_URL, 'https://remote.example.org', false);
    expect(localDefault.isLocal).toBe(true);
    expect(localDefault.heading).toContain("This computer's");
    expect(localDefault.canUploadKey).toBe(true);
    expect(localDefault.pendingBridge).toBe('https://remote.example.org');
    expect(localDefault.pendingIsLocal).toBe(false);
    expect(localDefault.showResetToLocal).toBe(false);

    const remoteUnconsented = bridgeUiPolicy('https://remote.example.org', null, false);
    expect(remoteUnconsented.isLocal).toBe(false);
    expect(remoteUnconsented.heading).toBe('Remote sign-in bridge');
    expect(remoteUnconsented.pairLabel).toBe('Pair with remote bridge');
    expect(remoteUnconsented.canUploadKey).toBe(false);
    expect(remoteUnconsented.showResetToLocal).toBe(true);

    const remoteConsented = bridgeUiPolicy('https://remote.example.org', null, true);
    expect(remoteConsented.canUploadKey).toBe(true);
  });
});

describe('AG-UI SSE parsing and RFC 6902 patch application', () => {
  it('parses chunked SSE frames and applies RFC 6902 state deltas safely', async () => {
    const events: AgUiEvent[] = [];
    const transcript = [
      'data: {"type":"RUN_STARTED","threadId":"t1","runId":"r1","timestamp":1}',
      'data: {"type":"STATE_SNAPSHOT","snapshot":{"amp":{"head":"clean"}}}',
      'data: {"type":"STATE_DELTA","delta":[{"op":"replace","path":"/amp/head","value":"plexi"}]}',
      `data: {"type":"CUSTOM","name":"${CARD_EVENT_NAME}","value":{"kind":"amp","title":"Plexi"}}`,
      'data: {"type":"RUN_FINISHED","threadId":"t1","runId":"r1","result":{}}',
    ].join('\n\n') + '\n\n';

    await parseAgUiStream(sseStream(transcript), (e) => events.push(e));
    expect(events.map((e) => e.type)).toEqual([
      'RUN_STARTED',
      'STATE_SNAPSHOT',
      'STATE_DELTA',
      'CUSTOM',
      'RUN_FINISHED',
    ]);

    const next = applyJsonPatch(
      { amp: { head: 'clean', mod: 'stock' }, bypass: ['motion'] },
      [
        { op: 'replace', path: '/amp/head', value: 'plexi' },
        { op: 'replace', path: '/bypass', value: [] },
        { op: 'replace', path: '/__proto__/polluted', value: true },
      ],
    );
    expect(next.amp.head).toBe('plexi');
    expect(next.bypass).toEqual([]);
    expect(({} as Record<string, unknown>).polluted).toBeUndefined();
  });
});

describe('SignInBridge end-to-end mocked pairing and AG-UI stream', () => {
  it('pairs with PKCE, fetches accounts, streams AG-UI cards, and revokes', async () => {
    const shelf = memoryShelf();
    const calls: string[] = [];
    const sampleSound = {
      id: 'amber-plexi',
      name: 'Amber Plexi',
      blurb: 'Classic crunch.',
      category: 'guitar',
      layers: [],
      dirt: { kind: 'overdrive', amount: 0.45, tone: 0.5 },
      shape: {
        amp: 'plexi',
        ampMod: 'hotRod',
        comp: 'optical',
        echoKind: 'tape',
        spaceKind: 'studio',
        gate: 0,
        preEcho: false,
        cab: 'cab4x12Green',
        mic: 'dynamic57',
        low: 0,
        mid: 0.1,
        midHz: 900,
        high: 0,
        squash: 0.1,
        room: 0.25,
        width: 0.5,
      },
      motion: 'none',
      bypass: { leveler: false, dirt: false, amp: false, motion: false, echo: false, space: false },
      macros: [0.55, 0.6, 0, 0.25, 0, 0.55],
      play: { mono: false, glideMs: 0, velocityCurve: 0.75, expression: 0 },
      gainDb: 0,
    };
    const ampCard = cardFromPatch(sampleSound as never, 'amp');

    const mockFetch: typeof fetch = async (input, init) => {
      const url = String(input);
      calls.push(`${init?.method ?? 'GET'} ${url}`);
      if (url.endsWith('/v1/hello')) {
        return new Response(
          JSON.stringify({ protocol: BRIDGE_PROTOCOL, version: 1, agUi: true, providers: ['claude'] }),
          { status: 200 },
        );
      }
      if (url.endsWith('/v1/pair/start')) {
        return new Response(
          JSON.stringify({
            pairId: 'pair-1',
            sasCode: 'K7M-4P2',
            approvalUrl: 'http://127.0.0.1:47621/pair/pair-1',
            expiresInSecs: 120,
          }),
          { status: 200 },
        );
      }
      if (url.endsWith('/v1/pair/finish')) {
        return new Response(
          JSON.stringify({
            status: 'approved',
            token: 'tok-abc',
            origin: 'https://roadie.example',
            remember: true,
            expiresInSecs: 3600,
          }),
          { status: 200 },
        );
      }
      if (url.endsWith('/v1/accounts')) {
        expect(new Headers(init?.headers).get('Authorization')).toBe('Bearer tok-abc');
        return new Response(
          JSON.stringify({
            providers: [
              {
                provider: 'claude',
                installed: true,
                signedIn: true,
                detail: 'Signed in.',
                models: ['sonnet'],
                defaultModel: 'sonnet',
                loginHint: '',
                installUrl: '',
              },
            ],
            flows: [],
          }),
          { status: 200 },
        );
      }
      if (url.endsWith('/v1/ag-ui')) {
        const sse = [
          'data: {"type":"RUN_STARTED","threadId":"t","runId":"r","timestamp":1}',
          `data: {"type":"STATE_DELTA","delta":[{"op":"replace","path":"/amp/head","value":"plexi"}]}`,
          `data: {"type":"CUSTOM","name":"${CARD_EVENT_NAME}","value":${JSON.stringify(ampCard)}}`,
          `data: {"type":"RUN_FINISHED","threadId":"t","runId":"r","result":{"reply":{"say":"Warm crunch.","sounds":[${JSON.stringify(sampleSound)}]},"cards":[${JSON.stringify(ampCard)}]}}`,
        ].join('\n\n') + '\n\n';
        return new Response(sseStream(sse), {
          status: 200,
          headers: { 'Content-Type': 'text/event-stream' },
        });
      }
      if (url.endsWith('/v1/pair/revoke')) {
        return new Response(JSON.stringify({ ok: true }), { status: 200 });
      }
      return new Response('{}', { status: 404 });
    };

    const bridge = new SignInBridge({ fetchImpl: mockFetch, shelf });
    expect((await bridge.hello()).protocol).toBe(BRIDGE_PROTOCOL);
    const { pair, verifier } = await bridge.startPair();
    expect(pair.sasCode).toBe('K7M-4P2');
    const fin = await bridge.pollPairFinish(pair.pairId, verifier);
    expect(fin.status).toBe('approved');
    expect(bridge.paired).toBe(true);

    const accounts = await bridge.accounts();
    expect(accounts.providers[0]?.signedIn).toBe(true);

    const seen: string[] = [];
    const out = await bridge.designAgUi(
      'claude',
      'sonnet',
      { wish: 'crunchy plexi', current: sampleSound as never, turns: [], ideas: 1 },
      (e) => seen.push(e.type),
    );
    expect(seen).toContain('CUSTOM');
    expect((out.cards[0] as GenerativeCard).kind).toBe('amp');
    expect(out.deltas[0]?.value).toBe('plexi');

    await bridge.revoke();
    expect(bridge.paired).toBe(false);
    expect(calls.some((c) => c.endsWith('/v1/pair/revoke'))).toBe(true);
  });
});

describe('zero-install chat-app copy/paste fallback via WASM', () => {
  it('builds a prompt and parses/levels a pasted JSON reply into sounds', async () => {
    const brain = localBrain(coreModule);
    const replyJson = JSON.stringify({
      say: 'Warm studio upright.',
      sounds: [
        {
          name: 'Pine Upright',
          blurb: 'Soft wooden upright.',
          category: 'keys',
          layers: [
            {
              voice: { type: 'grand', felt: 60, noise: 30, shimmer: 40, width: 50, decaySecs: 9 },
              level: 100,
              transpose: 0,
              pan: 0,
            },
          ],
          dirt: { kind: 'none', amount: 0, tone: 50 },
          shape: {
            amp: 'tweed',
            ampMod: 'stock',
            comp: 'optical',
            echoKind: 'tape',
            spaceKind: 'studio',
            gate: 0,
            preEcho: false,
            cab: 'matched',
            mic: 'dynamic57',
            low: 0,
            mid: 0,
            midHz: 900,
            high: -10,
            squash: 20,
            room: 35,
            width: 45,
          },
          motion: 'none',
          macros: { tone: 50, drive: 15, motion: 0, space: 25, echo: 0, sustain: 50 },
          bypass: [],
          play: { mono: false, glideMs: 0, velocityCurve: 0.75, expression: 0 },
        },
      ],
    });
    const parsed = await parseChatAppReply(replyJson, brain);
    expect('reply' in parsed).toBe(true);
    if ('reply' in parsed) {
      const sound = parsed.reply.sounds[0]!;
      expect(sound.name).toBe('Pine Upright');
      const prompt = await buildChatAppPrompt(
        { wish: 'make it darker', current: sound, turns: [], ideas: 1 },
        brain,
      );
      expect(prompt).toContain('make it darker');
      expect(prompt).toContain('Pine Upright');
      const card = cardFromPatch(sound, 'amp');
      expect(card.amp.head).toBe('tweed');
    }
    brain.dispose();
  });
});
