/**
 * Tests for WebCrypto PKCE (`S256`), bridge URL validation, AG-UI SSE parsing,
 * RFC 6902 state delta patching, `roadie-signin/v1` pairing/streaming, and the
 * zero-install Copy/Paste chat-app fallback using `LocalBrain`.
 */
import { describe, expect, it } from 'vitest';
import { applyJsonPatch, CARD_EVENT_NAME, cardFromPatch, parseAgUiStream, type AgUiEvent, type GenerativeCard } from '../src/core/ai/agui';
import { localBrain } from '../src/core/ai/brain';
import {
  BRIDGE_PROTOCOL,
  buildChatAppPrompt,
  deriveCodeChallenge,
  parseChatAppReply,
  SignInBridge,
  validateBridgeUrl,
} from '../src/core/ai/signin';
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
    expect(validateBridgeUrl('http://evil.example.org')).toBeNull();
    expect(validateBridgeUrl('http://192.0.2.5:47621')).toBeNull();
    expect(validateBridgeUrl('javascript:alert(1)')).toBeNull();
    expect(validateBridgeUrl('https://user:pass@bridge.example.org')).toBeNull();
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
  it('builds a prompt and parses/levels a pasted JSON reply into a GearCard', async () => {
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
