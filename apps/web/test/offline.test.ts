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
