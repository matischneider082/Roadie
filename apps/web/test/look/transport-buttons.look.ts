import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { browserPath, Look, type Page } from './browser';

// Check the rendered controls because CSS overlaps and hidden focus targets survive unit tests.
describe.skipIf(!browserPath)('player buttons', { timeout: 30_000 }, () => {
  // Reuse one browser, with a private context for every song.
  let look: Look;
  let page: Page;
  beforeAll(async () => { look = await Look.start(); }, 120_000);
  afterAll(() => look?.stop(), 30_000);
  afterEach(async () => {
    await page?.close();
    expect(page?.errors).toEqual([]);
  });

  it.each([[1440, 900], [390, 844]])('puts Start first in the tab order at %i × %i', async (width, height) => {
    page = await look.home({ size: [width, height] });
    await page.send('Page.reload');
    await page.until('document.querySelector(".start-button")');
    // Use a real Tab, including its virtual key code, so the browser chooses the next target.
    const tab = { key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9 };
    await page.send('Input.dispatchKeyEvent', { ...tab, type: 'rawKeyDown' });
    await page.send('Input.dispatchKeyEvent', { ...tab, type: 'keyUp' });
    expect(await page.evaluate('document.activeElement.matches(".start-button")')).toBe(true);
    await page.key('Enter');
    await page.until('document.querySelector(".play-button") && !document.querySelector(".start-screen")');
    expect(await page.has('.song-play-entry')).toBe(false);
  });

  it('keeps transport targets distinct across the desktop, compact and phone bars', async () => {
    page = await look.home();
    for (const [width, height] of [[1440, 900], [1180, 720], [800, 560], [390, 844], [320, 568], [844, 390]] as const) {
      await page.size(width, height);
      // Measure every hit rectangle, including disabled Capture, so enabling it cannot steal the menu edge.
      const boxes = await page.evaluate<Array<[number, number, number, number]>>(`Array.from(
        document.querySelectorAll('[aria-label="Transport"] button'),
        button => {
          const { left, top, right, bottom } = button.getBoundingClientRect();
          return [left, top, right, bottom];
        })`);
      expect(boxes.length).toBeGreaterThanOrEqual(3);
      for (const [i, [left, top, right, bottom]] of boxes.entries()) {
        expect(Math.min(right - left, bottom - top)).toBeGreaterThanOrEqual(48);
        for (const [x, y, end, base] of boxes.slice(i + 1)) {
          expect(right <= x || bottom <= y || left >= end || top >= base, `overlap at ${width}px`).toBe(true);
        }
      }
    }
    await page.tap('.play-button');
    await page.until('document.querySelector(\'.play-button[aria-label="Stop"]\')');
    await page.tap('.play-button');
    await page.until('document.querySelector(\'.play-button[aria-label="Play"]\')');
  });

  it('keeps the paused rhythm actions between the status and the keyboard', async () => {
    page = await look.home({ size: [844, 390] });
    await page.evaluate("studio.dispatch({ type: 'newProject', template: 'slowSoul' })");
    await page.tap('.song-button');
    await page.tap('.song-play-entry');
    await page.until('document.querySelector("#stage-title")');
    await page.press('Current song');
    await page.until('document.querySelector(".stage-setup")');
    await page.evaluate('document.querySelector(".stage-settings [type=submit]").scrollIntoView({ block: "center" })');
    await page.press('Start playing');
    await page.until('document.querySelector(".stage-highway canvas")');
    await page.press('Pause');
    await page.press('Finish this run');
    await page.press('Switch to Rhythm');
    await page.until('document.querySelector(".stage-rhythm")');
    await page.press('Pause');
    for (const [width, height] of [[844, 390], [568, 320], [320, 568], [390, 844]] as const) {
      await page.size(width, height);
      // The note grid can be just one button high when a phone is turned sideways.
      const contained = await page.evaluate(`(() => {
        const lane = document.querySelector('.stage-highway').getBoundingClientRect();
        const actions = [...document.querySelectorAll('.stage-timeline-actions button')];
        return actions.length === 2 && actions.every(button => {
          const box = button.getBoundingClientRect();
          return box.top >= lane.top && box.bottom <= lane.bottom && box.left >= lane.left && box.right <= lane.right;
        });
      })()`);
      expect(contained, `paused at ${width}px`).toBe(true);
      expect(await page.evaluate(`[...document.querySelectorAll('.stage-run button')].filter(
        button => (button.ariaLabel || button.innerText.trim()) === 'Resume').length`)).toBe(1);
      expect(await page.evaluate('document.querySelector(".stage-rhythm button").getBoundingClientRect().bottom <= innerHeight')).toBe(true);
    }
    await page.press('Resume');
    expect(await page.has('.stage-rhythm button:enabled')).toBe(true);
  });

  it('moves the selected showroom category with keyboard focus', async () => {
    page = await look.home();
    await page.tap('.showroom-trigger');
    await page.until('document.querySelector(".showroom-tabs button")');
    await page.evaluate('document.querySelector(".showroom-tabs button").focus()');
    await page.key('ArrowRight');
    expect(await page.text('.showroom-tabs [aria-selected=true]:focus')).toBe('Basses');
    expect(await page.evaluate('document.querySelectorAll(".showroom-tabs [tabindex=\\\"0\\\"]").length')).toBe(1);
    await page.key('ArrowLeft');
    expect(await page.text('.showroom-tabs [aria-selected=true]:focus')).toBe('Guitars');
  });
});
