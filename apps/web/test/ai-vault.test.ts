/**
 * Tests for the zero-dependency AES-256-GCM browser vault and the bridge Keychain
 * API vault routes (`GET /v1/keys`, `POST /v1/keys/:provider`, `test`, `forget`, and
 * `POST /v1/ag-ui` with `forwardedProps.mode === 'apiKey'`).
 */
import { describe, expect, it } from 'vitest';
import { CARD_EVENT_NAME } from '../src/core/ai/agui';
import { SignInBridge } from '../src/core/ai/signin';
import { BrowserVault, decryptVault, encryptVault, VAULT_STORAGE_KEY } from '../src/core/ai/vault';

/** Build an in-memory `Storage` stand-in for testing persistence without touching browser state. */
function memoryShelf() {
  const map = new Map<string, string>();
  return {
    map,
    getItem: (k: string) => map.get(k) ?? null,
    setItem: (k: string, v: string) => {
      map.set(k, v);
    },
    removeItem: (k: string) => {
      map.delete(k);
    },
  };
}

describe('encrypted browser vault (PBKDF2-SHA256 + AES-256-GCM)', () => {
  it('round-trips secrets, rejects short or wrong passphrases, detects tampering, and keeps zero plaintext', async () => {
    const fakeClaude = 'fake-claude-credential-for-unit-test';
    const fakeOpenAi = 'fake-openai-credential-for-unit-test';

    await expect(encryptVault({ claude: fakeClaude }, 'short')).rejects.toThrow(/8 characters/);

    const shelf = memoryShelf();
    const vault = new BrowserVault(shelf);
    const saved = await vault.save({ claude: fakeClaude, openAi: fakeOpenAi }, 'studio-passphrase-42');
    expect(saved).toEqual(['claude', 'openAi']);
    expect(vault.hasSaved).toBe(true);
    expect(vault.unlocked).toBe(true);
    expect(vault.get('claude')).toBe(fakeClaude);

    const rawStored = shelf.map.get(VAULT_STORAGE_KEY) ?? '';
    expect(rawStored).not.toContain(fakeClaude);
    expect(rawStored).not.toContain(fakeOpenAi);
    expect(rawStored).not.toContain('studio-passphrase-42');

    vault.lock();
    expect(vault.unlocked).toBe(false);
    expect(vault.get('claude')).toBeNull();
    await expect(vault.unlock('wrong-passphrase-99')).rejects.toThrow(/Wrong passphrase/);

    const unlocked = await vault.unlock('studio-passphrase-42');
    expect(unlocked).toEqual(['claude', 'openAi']);
    expect(vault.get('openAi')).toBe(fakeOpenAi);

    const envelope = JSON.parse(rawStored);
    // The first letter and not the last: the last also holds spare bits, so one time in sixteen nothing would change.
    const flipped = (envelope.ciphertext.startsWith('A') ? 'B' : 'A') + envelope.ciphertext.slice(1);
    await expect(decryptVault({ ...envelope, ciphertext: flipped }, 'studio-passphrase-42')).rejects.toThrow(
      /Wrong passphrase/,
    );

    vault.forget();
    expect(vault.hasSaved).toBe(false);
    expect(vault.unlocked).toBe(false);
  });
});

describe('SignInBridge Keychain API vault methods', () => {
  it('lists, saves, tests, forgets, and streams AG-UI with mode=apiKey', async () => {
    const shelf = memoryShelf();
    shelf.setItem('roadie-signin-bridge-token', 'tok-keychain');
    const seenBodies: Record<string, unknown>[] = [];
    const seenPaths: string[] = [];

    const mockFetch: typeof fetch = async (input, init) => {
      const url = new URL(String(input));
      seenPaths.push(`${init?.method ?? 'GET'} ${url.pathname}`);
      if (init?.body) seenBodies.push(JSON.parse(String(init.body)));

      if (url.pathname === '/v1/keys') {
        return new Response(
          JSON.stringify({
            store: 'macOS Keychain',
            providers: [
              { id: 'claude', name: 'Claude', stored: true },
              { id: 'openAi', name: 'OpenAI', stored: false },
            ],
          }),
          { status: 200 },
        );
      }
      if (url.pathname === '/v1/keys/openai' && init?.method === 'POST') {
        return new Response(
          JSON.stringify({ ok: true, provider: 'openai', stored: true, verified: true, say: 'Verified.' }),
          { status: 200 },
        );
      }
      if (url.pathname === '/v1/keys/openai/test') {
        return new Response(
          JSON.stringify({ ok: true, provider: 'openai', verified: true, say: 'Ready.' }),
          { status: 200 },
        );
      }
      if (url.pathname === '/v1/keys/openai/forget') {
        return new Response(JSON.stringify({ ok: true, provider: 'openai', stored: false }), { status: 200 });
      }
      if (url.pathname === '/v1/ag-ui') {
        const sse = [
          'data: {"type":"RUN_STARTED","threadId":"t","runId":"r","timestamp":1}',
          `data: {"type":"CUSTOM","name":"${CARD_EVENT_NAME}","value":{"kind":"amp","title":"Tweed"}}`,
          'data: {"type":"RUN_FINISHED","threadId":"t","runId":"r","result":{"reply":{"say":"Done.","sounds":[{}]},"cards":[{"kind":"amp","title":"Tweed"}]}}',
        ].join('\n\n') + '\n\n';
        return new Response(
          new ReadableStream({
            start(controller) {
              controller.enqueue(new TextEncoder().encode(sse));
              controller.close();
            },
          }),
          { status: 200, headers: { 'Content-Type': 'text/event-stream' } },
        );
      }
      return new Response('{}', { status: 404 });
    };

    const bridge = new SignInBridge({ fetchImpl: mockFetch, shelf });
    const status = await bridge.keys();
    expect(status.store).toBe('macOS Keychain');
    expect(status.providers[0]?.stored).toBe(true);

    const saved = await bridge.saveKey('openAi', 'fake-test-value', true);
    expect(saved.ok).toBe(true);
    expect(saved.verified).toBe(true);

    const tested = await bridge.testKey('openAi');
    expect(tested.ok).toBe(true);

    await bridge.designAgUi(
      'openAi',
      'gpt-test',
      { wish: 'warm tweed', current: {} as never, turns: [], ideas: 1 },
      () => {},
      undefined,
      'apiKey',
    );
    const agUiPayload = seenBodies.at(-1) as { forwardedProps?: { mode?: string; provider?: string } };
    expect(agUiPayload.forwardedProps?.mode).toBe('apiKey');
    expect(agUiPayload.forwardedProps?.provider).toBe('openAi');

    const forgot = await bridge.forgetKey('openAi');
    expect(forgot.stored).toBe(false);
    expect(seenPaths).toEqual([
      'GET /v1/keys',
      'POST /v1/keys/openai',
      'POST /v1/keys/openai/test',
      'POST /v1/ag-ui',
      'POST /v1/keys/openai/forget',
    ]);
  });
});
