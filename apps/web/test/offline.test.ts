import { runInNewContext } from 'node:vm';
import { expect, test } from 'vitest';
import { isolationHeaders, serviceWorker } from '../build/offline';

function navigate(page: Response, offline: boolean): Promise<Response> {
  type Fetch = (event: { request: object; respondWith: (result: Promise<Response>) => void }) => void;
  let handle!: Fetch;
  const origin = 'https://roadie.example';
  runInNewContext(serviceWorker('test', ['./']), {
    self: { addEventListener(type: string, fn: Fetch) { if (type === 'fetch') handle = fn; } },
    location: { origin },
    fetch: async () => {
      if (offline) throw new Error('Offline');
      return page;
    },
    caches: { open: async () => ({ match: async () => page }) },
    URL, Response, Headers,
  });
  let result!: Promise<Response>;
  handle({
    request: { method: 'GET', mode: 'navigate', url: origin + '/roadie/' },
    respondWith: (response) => { result = response; },
  });
  return result;
}

test.each([false, true])('static hosting enables shared MIDI on return visits (offline %s)', async (offline) => {
  const response = await navigate(new Response('Roadie', {
    headers: { 'Content-Type': 'text/html; charset=utf-8', 'Content-Security-Policy': "default-src 'self'" },
  }), offline);
  expect(await response.text()).toBe('Roadie');
  expect(response.headers.get('Content-Security-Policy')).toBe("default-src 'self'");
  for (const [key, value] of Object.entries(isolationHeaders)) expect(response.headers.get(key)).toBe(value);
});

test('preserves host policy, errors and other files', async () => {
  for (const page of [
    new Response('host', { headers: { 'Content-Type': 'text/html', 'Cross-Origin-Opener-Policy': 'unsafe-none' } }),
    Response.error(),
    new Response('plain text'),
  ]) expect(await navigate(page, false)).toBe(page);
});

// Invoke the generated service worker fetch handler for a non-navigation request to inspect subresource isolation.
function fetchAsset(options: {
  request?: { method?: string; mode?: string; destination?: string; url?: string };
  hit?: Response;
  legacyHit?: Response;
  network?: Response;
}): Promise<Response> | undefined {
  type Fetch = (event: { request: object; respondWith: (result: Promise<Response>) => void }) => void;
  let handle!: Fetch;
  const origin = 'https://roadie.example';
  runInNewContext(serviceWorker('test', ['./']), {
    self: { addEventListener(type: string, fn: Fetch) { if (type === 'fetch') handle = fn; } },
    location: { origin },
    fetch: async () => options.network ?? Response.error(),
    caches: {
      open: async () => ({ match: async () => options.hit }),
      keys: async () => ['roadie-previous', 'roadie-test', 'other-app'],
      match: async (_request: unknown, { cacheName }: { cacheName: string }) => {
        expect(cacheName).toBe('roadie-previous');
        return options.legacyHit;
      },
    },
    URL, Response, Headers,
  });
  let result: Promise<Response> | undefined;
  handle({
    request: {
      method: options.request?.method ?? 'GET',
      mode: options.request?.mode ?? 'same-origin',
      destination: options.request?.destination ?? 'worker',
      url: options.request?.url ?? `${origin}/assets/practice.worker.js`,
    },
    respondWith: (response) => { result = response; },
  });
  return result;
}

test.each(['worker', 'audioworklet', 'script', 'empty'])('isolates %s cache hits, fallback cache hits, and network fetches without COOP', async (destination) => {
  for (const source of ['hit', 'legacyHit', 'network'] as const) {
    const raw = new Response('export default 1;', { headers: { 'Content-Type': 'text/javascript' } });
    const response = await fetchAsset({ request: { destination }, [source]: raw });
    expect(response).toBeDefined();
    expect(await response!.text()).toBe('export default 1;');
    expect(response!.headers.get('Content-Type')).toBe('text/javascript');
    expect(response!.headers.get('Cross-Origin-Embedder-Policy')).toBe('require-corp');
    expect(response!.headers.get('Cross-Origin-Resource-Policy')).toBe('same-origin');
    expect(response!.headers.has('Cross-Origin-Opener-Policy')).toBe(false);
  }
});

// Keep account responses out of both worklet isolation and the offline navigation fallback.
test.each(['/room', '/room/options', '/api', '/api/studio', '/oauth2/callback?code=test'])('leaves %s to the host', (path) => {
  for (const mode of ['navigate', 'same-origin']) {
    expect(fetchAsset({ request: { mode, url: 'https://roadie.example' + path } })).toBeUndefined();
  }
});

test('preserves host opt-out, existing CORP, and avoids no-op cloning', async () => {
  const optOut = new Response('worker', { headers: { 'Cross-Origin-Embedder-Policy': 'unsafe-none' } });
  expect(await fetchAsset({ hit: optOut })).toBe(optOut);

  const credentialless = new Response('worker', { headers: { 'Cross-Origin-Embedder-Policy': 'credentialless' } });
  expect(await fetchAsset({ hit: credentialless })).toBe(credentialless);

  const hostCorp = new Response('worker', { headers: { 'Cross-Origin-Resource-Policy': 'cross-origin' } });
  const isolatedHostCorp = await fetchAsset({ hit: hostCorp });
  expect(isolatedHostCorp!.headers.get('Cross-Origin-Embedder-Policy')).toBe('require-corp');
  expect(isolatedHostCorp!.headers.get('Cross-Origin-Resource-Policy')).toBe('cross-origin');

  const alreadyIsolated = new Response('worker', {
    headers: { 'Cross-Origin-Embedder-Policy': 'require-corp', 'Cross-Origin-Resource-Policy': 'same-origin' },
  });
  expect(await fetchAsset({ hit: alreadyIsolated })).toBe(alreadyIsolated);
});

test('guards against errors, 404s, opaque, cors, redirected, and cross-origin responses', async () => {
  const error = Response.error();
  const notFound = new Response('missing', { status: 404 });
  const opaque = { ok: false, status: 0, statusText: '', type: 'opaque', redirected: false, url: '', headers: new Headers(), body: null } as unknown as Response;
  const cors = { ok: true, status: 200, statusText: 'OK', type: 'cors', redirected: false, url: 'https://roadie.example/a.js', headers: new Headers(), body: null } as unknown as Response;
  const redirected = { ok: true, status: 200, statusText: 'OK', type: 'basic', redirected: true, url: 'https://roadie.example/a.js', headers: new Headers(), body: null } as unknown as Response;
  const crossOrigin = { ok: true, status: 200, statusText: 'OK', type: 'basic', redirected: false, url: 'https://cdn.example/a.js', headers: new Headers(), body: null } as unknown as Response;

  for (const response of [error, notFound, opaque, cors, redirected, crossOrigin]) {
    expect(await fetchAsset({ hit: response })).toBe(response);
  }
  expect(fetchAsset({ request: { url: 'https://api.example/v1' } })).toBeUndefined();
});
