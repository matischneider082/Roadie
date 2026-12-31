/** The page that stands in for an app that could not start says why, as far as it can be told. */
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { causeOf, StartupError } from '../src/StartupError';
import { AT_REST } from '../src/ui/controls/palette';

const page = (error: Error, isLate = false) =>
  renderToStaticMarkup(createElement(StartupError, { reason: error.message, cause: causeOf(error, isLate), isLate }));
afterEach(() => vi.unstubAllGlobals());

describe('an app that could not start', () => {
  // The same mishap in Chrome, Firefox and Safari, for a file and for a part of the app, and a page of the Wi-Fi in its place.
  it.each([
    'Failed to fetch',
    'NetworkError when attempting to fetch resource.',
    'Load failed',
    'Failed to fetch dynamically imported module: http://127.0.0.1/assets/guest-abc.js',
    'error loading dynamically imported module: http://127.0.0.1/assets/guest-abc.js',
    'Importing a module script failed.',
    'roadie.wasm is missing. Build it with "npm run wasm".',
  ])('names the connection for "%s"', (message) => {
    const html = page(new TypeError(message));
    expect(html).toContain('Roadie could not be loaded');
    expect(html).toContain('Check your connection, then try again.');
    expect(html).not.toContain(message.replaceAll('"', '&quot;'));
    expect(html).not.toContain('restart the browser');
  });

  it('names a browser that cannot run it', () => {
    const pages = [page(new WebAssembly.CompileError('invalid opcode'))];
    vi.stubGlobal('WebAssembly', undefined);
    pages.push(page(new ReferenceError('WebAssembly is not defined')));
    for (const html of pages) {
      expect(html).toContain('This browser cannot run Roadie');
      expect(html).toContain('Update it');
      expect(html).not.toMatch(/invalid opcode|not defined/);
    }
  });

  // As from the address of a session on the same Wi-Fi, without the rest of its link.
  it('names a plain http address, where browsers withhold what the studio needs', () => {
    vi.stubGlobal('isSecureContext', false);
    const withheld = new TypeError('crypto.randomUUID is not a function');
    expect(page(withheld)).toContain('Roadie cannot run on this link');
    expect(page(withheld)).toMatch(/starts with https.*whole link/);
    expect(page(withheld)).not.toContain('randomUUID');
    // A guest's app does run there.
    expect(page(withheld, true)).toContain('The app stopped working');
    expect(page(new RangeError('Out of memory'))).toContain('Roadie could not start');
  });

  it('keeps the words of an unknown mishap for those who ask for them', () => {
    const html = page(new RangeError('Out of memory'));
    expect(html).toContain('Roadie could not start');
    expect(html).toMatch(/<details.*Details.*Out of memory.*<\/details>/);
    expect(page(new TypeError('Cannot read properties of undefined'), true)).toContain('The app stopped working');
  });

  it('lies over the strings, and begins on a phone where everything else does', () => {
    const html = page(new Error('?'));
    expect(html.match(/<line/g)).toHaveLength(6);
    for (const color of AT_REST.slice(1)) expect(html).toContain(color);
    vi.stubGlobal('innerWidth', 390);
    expect(page(new Error('?'))).toContain('40px 16px');
  });
});
