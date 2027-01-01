import { afterEach, expect, test, vi } from 'vitest';
import { fetchProject, forgetProjectLink, takeProjectLink } from '../src/core/projectLink';

const code = 'a'.repeat(43);

afterEach(() => vi.unstubAllGlobals());

test('only consumes a project fragment and removes it from browser history', () => {
  const replaceState = vi.fn();
  const page = {
    location: { hash: '#join=example', pathname: '/app/', search: '?lang=en' },
    history: { state: {}, replaceState },
  };
  expect(takeProjectLink(page)).toBeNull();
  expect(replaceState).not.toHaveBeenCalled();
  page.location.hash = '#project=' + code;
  expect(takeProjectLink(page)).toBe(code);
  expect(replaceState).toHaveBeenCalledWith({}, '', '/app/?lang=en');
});

test('a copy uses a same-origin request and the ordinary Roadie file format', async () => {
  const request = vi.fn(async () => new Response('{"version":1}'));
  vi.stubGlobal('fetch', request);
  const file = await fetchProject(code);
  expect(request).toHaveBeenCalledWith('/project-import', expect.objectContaining({
    method: 'POST', mode: 'same-origin', credentials: 'omit', redirect: 'error',
    headers: { 'X-Roadie-Import': code },
  }));
  expect(file.name).toMatch(/\.roadie\.json$/);
  expect(await file.text()).toBe('{"version":1}');
});

test('malformed and expired links cannot open a project', async () => {
  const request = vi.fn(async () => new Response(null, { status: 404 }));
  vi.stubGlobal('fetch', request);
  await expect(fetchProject('bad')).rejects.toThrow('Incomplete');
  expect(request).not.toHaveBeenCalled();
  await expect(fetchProject(code)).rejects.toThrow('Unavailable');
});

/** A tab with its storage, opened at an address. */
const tab = (hash: string, kept = new Map<string, string>()) => ({
  location: { hash, pathname: '/app/', search: '' },
  history: { state: {}, replaceState: vi.fn() },
  sessionStorage: {
    getItem: (key: string) => kept.get(key) ?? null,
    setItem: (key: string, value: string) => void kept.set(key, value),
    removeItem: (key: string) => void kept.delete(key),
  },
});

test('a link outlives a reload of its tab, until it is forgotten', () => {
  const kept = new Map<string, string>();
  expect(takeProjectLink(tab('#project=' + code, kept))).toBe(code);
  expect(takeProjectLink(tab('', kept))).toBe(code);
  forgetProjectLink(tab('', kept));
  expect(takeProjectLink(tab('', kept))).toBeNull();
});

test('nothing but a whole link is kept, and a full storage is no trouble', () => {
  const kept = new Map<string, string>();
  expect(takeProjectLink(tab('#project=cut-short', kept))).toBe('cut-short');
  expect(kept.size).toBe(0);
  const full = tab('#project=' + code);
  full.sessionStorage.setItem = () => { throw new DOMException('Full', 'QuotaExceededError'); };
  expect(takeProjectLink(full)).toBe(code);
});

test.each([
  ['a link that has been used or is too old', () => new Response(null, { status: 404 }), 'gone'],
  ['a server that cannot answer', () => new Response(null, { status: 503 }), 'unreached'],
  ['no connection', () => { throw new TypeError('Failed to fetch'); }, 'unreached'],
])('tells %s apart', async (_, answer, why) => {
  vi.stubGlobal('fetch', vi.fn(async () => answer()));
  await expect(fetchProject(code)).rejects.toMatchObject({ why });
});

test('a link that lost a part is told apart too', async () => {
  await expect(fetchProject('bad')).rejects.toMatchObject({ why: 'incomplete' });
});

test('an answer that breaks off is no answer', async () => {
  vi.stubGlobal('fetch', vi.fn(async () => new Response(new ReadableStream({ start: (to) => to.error(new TypeError('network error')) }))));
  await expect(fetchProject(code)).rejects.toMatchObject({ why: 'unreached' });
});

test('the player can stop it', async () => {
  vi.stubGlobal('fetch', vi.fn((_: string, { signal }: RequestInit) =>
    new Promise((_resolve, reject) => signal!.addEventListener('abort', () => reject(signal!.reason)))));
  const stop = new AbortController();
  const song = fetchProject(code, stop.signal);
  stop.abort();
  await expect(song).rejects.toMatchObject({ why: 'unreached' });
});
