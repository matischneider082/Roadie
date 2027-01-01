/**
 * Scores of one's own in the song sheet:
 *
 *     npm run test:look
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { browserPath, Look, type Page } from './browser';

/** Three newly written parts of one note each. */
const track = (name: string, program: number, key: number) => {
  const events = [0, 0xff, 3, name.length, ...Buffer.from(name), 0, 0xc0, program, 0, 0x90, key, 90, 0x83, 0x60, 0x80, key, 0, 0, 0xff, 0x2f, 0];
  return [77, 84, 114, 107, 0, 0, 0, events.length, ...events];
};
const MIDI = [77, 84, 104, 100, 0, 0, 0, 6, 0, 1, 0, 3, 1, 0xe0, ...track('Keys', 4, 60), ...track('Bass', 33, 36), ...track('Strings', 48, 67)];

const SIZES: [string, [number, number]][] = [
  ['a computer', [1536, 864]], ['a small computer', [1180, 720]], ['an upright tablet', [820, 1180]],
  ['a phone', [390, 844]], ['a phone on its side', [844, 390]], ['a narrow phone', [320, 640]],
];

describe.skipIf(!browserPath)('a score of one’s own', () => {
  let look: Look;
  let page: Page;
  beforeAll(async () => {
    look = await Look.start();
  }, 120_000);
  afterAll(() => look?.stop(), 30_000);
  afterEach(async () => {
    const errors = page?.errors ?? [];
    await page?.close();
    expect(errors).toEqual([]);
  });

  const openImport = async (size: [number, number]) => {
    page = await look.home({ size });
    await page.tap('.song-button');
    await page.until('document.querySelector(".sheet .song-score-import")');
    await page.evaluate('document.querySelector(".song-score-import summary").click()');
    await page.rest();
  };
  const choose = (name: string, bytes: number[]) => page.evaluate(`(() => {
    const files = new DataTransfer();
    files.items.add(new File([new Uint8Array(${JSON.stringify(bytes)})], ${JSON.stringify(name)}));
    const input = document.querySelector('[aria-label="Local score file"]');
    input.files = files.files;
    input.dispatchEvent(new Event('change', { bubbles: true }));
  })()`);

  it.each(SIZES)('fits into the sheet on %s', async (_, size) => {
    await openImport(size);
    await page.evaluate('document.querySelector(".score-import .practice-row").scrollIntoView()');
    await page.press('Paste a tab');
    const over = await page.evaluate<string[]>(`(() => {
      const end = document.querySelector('.sheet .sheet-body').getBoundingClientRect().right;
      return [...document.querySelectorAll('.song-score-import[open] *')].filter((one) => one.getBoundingClientRect().right > end + 1).map((one) => one.className || one.tagName);
    })()`);
    expect(over).toEqual([]);
  }, 60_000);

  it.each(SIZES)('shows its parts as soon as it was read on %s', async (_, size) => {
    await openImport(size);
    await choose('Three parts.mid', MIDI);
    await page.until('document.querySelectorAll(".practice-part").length === 3', 15_000);
    await page.rest();
    const [first, all] = await page.evaluate<[boolean, number]>(`(() => {
      const body = document.querySelector('.sheet .sheet-body').getBoundingClientRect();
      const preview = document.querySelector('.practice-preview');
      const part = preview.querySelector('.practice-part').getBoundingClientRect();
      return [part.top >= body.top && part.bottom <= body.bottom, preview.scrollHeight];
    })()`);
    expect(first).toBe(true);
    // Three lines, two hints and two buttons.
    expect(all).toBeLessThan(620);
    expect(await page.evaluate('document.activeElement?.textContent')).toBe('Three parts');
  }, 60_000);
});
