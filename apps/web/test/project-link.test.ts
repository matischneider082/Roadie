import { afterEach, expect, test, vi } from 'vitest';
import { fetchProject, takeProjectLink } from '../src/core/projectLink';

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
