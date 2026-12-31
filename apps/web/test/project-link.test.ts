import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, expect, test, vi } from 'vitest';
import { fetchProject, takeProjectLink } from '../src/core/projectLink';
import { StudioProvider } from '../src/core/react';
import { Storage } from '../src/core/storage';
import { Studio } from '../src/core/studio';
import { StartScreen } from '../src/ui/frame/StartScreen';
import { fakeBrowser, settle } from './support/browser';
import { installDomShim, type ShimElement } from './support/dom';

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

// The link works once. So the copy in this browser is the only one, and the player has no file of it.
test('a copy that cannot be saved here is not left as if there were a file of it', async () => {
  fakeBrowser();
  vi.spyOn(console, 'error').mockImplementation(() => {});
  const core = globalThis.fetch;
  const studio = await Studio.create();
  const project = JSON.stringify({ ...studio.view.project, name: 'Arrangement' });
  vi.stubGlobal('fetch', async (url: string) => (url === '/project-import' ? new Response(project) : core(url)));
  vi.spyOn(Storage.prototype, 'saveSong').mockRejectedValue(new DOMException('full', 'QuotaExceededError'));
  const restoreDom = installDomShim();
  const root = createRoot(document.body.appendChild(document.createElement('div')));
  try {
    const children = createElement(StartScreen, { onDone: () => {}, projectLink: code });
    await act(async () => root.render(createElement(StudioProvider, { studio, children })));
    await act(async () => {
      (document.body as unknown as ShimElement).querySelectorAll('button').find((one) => one.textContent === 'Open a copy')!.click();
      await settle();
    });
    expect(studio.view.project.name).toBe('Arrangement');
    expect(await studio.replaceSong({ type: 'newProject', template: 'empty' })).toBe(false);
    expect(studio.view.project.name).toBe('Arrangement');
    expect(studio.said?.text).toMatch(/^"Arrangement" could not be saved in this browser, so it stays open/);
  } finally {
    await act(async () => root.unmount());
    restoreDom();
    await studio.dispose();
    vi.restoreAllMocks();
  }
});
