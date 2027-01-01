/** Browsers that are set to keep nothing for a page: there, even looking at the storage throws. */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { standInForSiteData } from '../src/core/siteData';

const NAMES = ['localStorage', 'sessionStorage'] as const;
const real = NAMES.map((name) => Object.getOwnPropertyDescriptor(globalThis, name));
const refuse = (name: (typeof NAMES)[number]) =>
  Object.defineProperty(globalThis, name, {
    configurable: true,
    get() {
      throw new DOMException('Access is denied for this document.', 'SecurityError');
    },
  });

beforeEach(() => vi.resetModules());
afterEach(() => {
  NAMES.forEach((name, i) => {
    if (real[i]) Object.defineProperty(globalThis, name, real[i]);
    else delete (globalThis as Partial<typeof globalThis>)[name];
  });
});

describe('without site data', () => {
  it('the interface still loads, and begins with Play', async () => {
    refuse('localStorage');
    const { getSelection, setSelection } = await import('../src/ui/selection');
    expect(getSelection().view).toBe('play');
    setSelection({ view: 'mix' });
    expect(getSelection().view).toBe('mix');
  });

  it('something remembers in its place for as long as the page is open', () => {
    refuse('localStorage');
    refuse('sessionStorage');
    expect(standInForSiteData()).toBe(true);
    localStorage.setItem('roadie.port', 'one');
    sessionStorage.setItem('roadie.ticket', 'two');
    expect([localStorage.getItem('roadie.port'), sessionStorage.getItem('roadie.ticket')]).toEqual(['one', 'two']);
    expect(localStorage.getItem('roadie.ticket')).toBeNull();
    localStorage.removeItem('roadie.port');
    expect(localStorage.length).toBe(0);
  });

  it('nothing takes the place of a storage that works', () => {
    const kept = { getItem: () => 'here', length: 1 };
    Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: kept });
    Object.defineProperty(globalThis, 'sessionStorage', { configurable: true, value: kept });
    expect(standInForSiteData()).toBe(false);
    expect(localStorage).toBe(kept);
  });
});
