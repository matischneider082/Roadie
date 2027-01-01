/**
 * What only a real browser can tell. Not part of `npm test`, because it needs Edge or Chrome:
 *
 *     npm run test:look
 *
 * The large size is an ordinary laptop screen, the small one the least the app has to fit into.
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { PretendHost, SECRET } from '../jam-host';
import { browserPath, Look, type Page } from './browser';

const LARGE = [1536, 864] as [number, number];
const SMALL = [1180, 720] as [number, number];
const SIZES: [string, [number, number]][] = [['large', LARGE], ['small', SMALL]];

/** Helpers in the page. `isWhole`: all of its text can be read. */
const HELP = `
  window.trackNow = () => studio.view.project.tracks.find(({ id }) => id === studio.view.armed);
  window.isThere = (e) => Boolean(e?.getClientRects().length);
  window.isWhole = (e) => isThere(e) && e.scrollWidth <= e.clientWidth + 1 && e.scrollHeight <= e.clientHeight + 2;
  window.drawn = () => new Promise((done) => setTimeout(done, 12));
  window.overlap = (a, b) => {
    const [p, q] = [a, b].map((s) => document.querySelector(s).getBoundingClientRect());
    return p.left < q.right && q.left < p.right && p.top < q.bottom && q.top < p.bottom;
  };
`;
/** Another song is open only once this one is saved, which `dispatch` does not wait for. */
const dispatch = (page: Page, action: { type: string; [more: string]: unknown }) =>
  page.evaluate(`studio.${action.type === 'newProject' ? 'replaceSong' : 'dispatch'}(${JSON.stringify(action)})`).then(page.rest);
const showBoard = (page: Page) => page.press('Pedalboard');
/** Where something is: left, top, right, bottom. */
const boxOf = (page: Page, selector: string) =>
  page.evaluate<[number, number, number, number]>(`(() => {
    const { left, top, right, bottom } = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect();
    return [left, top, right, bottom];
  })()`);
const middleOf = async (page: Page, selector: string): Promise<[number, number]> => {
  const [left, top, right, bottom] = await boxOf(page, selector);
  return [(left + right) / 2, (top + bottom) / 2];
};
/** A finger, or the mouse, that goes `dy` up or down. */
async function drag(page: Page, [x, y]: [number, number], dy: number): Promise<void> {
  const mouse = (type: string, at: number, buttons: number) =>
    page.send('Input.dispatchMouseEvent', { type, x, y: at, button: 'left', buttons, clickCount: 1 });
  await mouse('mousePressed', y, 1);
  for (let i = 1; i <= 6; i++) await mouse('mouseMoved', y + (dy * i) / 6, 1);
  await mouse('mouseReleased', y + dy, 0);
  await page.rest();
}
const saveSound = (page: Page, name: string) =>
  page.evaluate(`studio.dispatch({ type: 'saveSound', patch: { ...trackNow().patch, id: '', name: '${name}' } })`).then(page.rest);
const showView = (page: Page, view: string) => page.tap(`.second-row [data-value=${view}]`);

describe.skipIf(!browserPath)('in a real browser', () => {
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
  const home = async (options?: Parameters<Look['home']>[0]) => {
    page = await look.home(options);
    await page.evaluate(HELP);
  };
  const guest = async (options?: Parameters<Look['guest']>[0]) => {
    page = await look.guest(options);
    await page.evaluate(HELP);
  };

  // A second link must replace the prompt without importing either sound.
  it('follows sound links within one tab, even with Song open', async () => {
    await home({ size: [1024, 768] });
    // Use a real patch so these links exercise the normal import preview.
    const follow = (name: string) => page.evaluate(`location.hash = 'preset=' + encodeURIComponent(JSON.stringify({
      version: 1, sounds: [{ ...trackNow().patch, name: ${JSON.stringify(name)} }]
    }))`);
    const revision = await page.evaluate('studio.view.revision');
    await follow('First take');
    await page.until("document.body.innerText.includes('Import First take')");
    await follow('Next take');
    await page.until("document.body.innerText.includes('Import Next take')");
    await page.press('Dismiss');
    expect(await page.evaluate('location.hash')).toBe('');
    await follow('Last take');
    await page.until("document.body.innerText.includes('Import Last take')");
    expect(await page.evaluate('studio.view.revision')).toBe(revision);
  });

  it.each([
    ['desktop', LARGE], ['phone', [390, 844] as [number, number]], ['landscape phone', [844, 390] as [number, number]],
  ])('plays a song without changing the project on a %s', async (_, size) => {
    await home({ size });
    await page.openSlowSoul();
    const before = await page.evaluate('JSON.stringify(studio.view.project)');
    await page.tap('.song-button');
    await page.tap('.song-play-entry');
    await page.until('document.querySelector("#stage-title")');
    expect(await page.text('#stage-title')).toBe('Play a song');
    expect(await page.evaluate(`Boolean(document.querySelector('input[accept*=".mp3"][accept*=".wav"]'))`)).toBe(true);
    expect(await page.evaluate(`Array.from(document.querySelectorAll('.stage-source-list > .row')).every(
      (row) => row.getBoundingClientRect().height >= 48)`)).toBe(true);
    await page.tap('[aria-labelledby=stage-ready] .row');
    await page.until('document.querySelector(".stage-setup")');
    await page.evaluate('document.querySelector(".stage-settings [type=submit]")?.scrollIntoView({ block: "center" })');
    await page.press('Start playing');
    await page.until('document.querySelector(".stage-highway canvas")');
    const track = await boxOf(page, '.stage-highway');
    const instrument = await boxOf(page, '.stage-run .surface');
    expect(track[3]).toBeLessThanOrEqual(instrument[1] + 1);
    expect(instrument[3]).toBeLessThanOrEqual(size[1] + 1);
    await page.key('r');
    await page.press('Pause');
    await page.press('Finish this run');
    await page.until('document.querySelector(".stage-results-score")');
    await page.press('Songs');
    await page.press('Back to Song menu');
    await page.until('document.querySelector(".song-play-entry")');
    expect(await page.evaluate('JSON.stringify(studio.view.project)')).toBe(before);
    expect(await page.evaluate('studio.view.recording')).toBeNull();
  }, 30_000);

  it.each([
    ['desktop', SMALL], ['phone', [390, 844] as [number, number]], ['narrow phone', [320, 568] as [number, number]],
  ])('counts separate tracks and can be cancelled on a %s', async (_, size) => {
    await home({ size });
    await page.openSlowSoul();
    const track = await page.evaluate<number>('studio.view.project.tracks[1].id');
    await dispatch(page, { type: 'renameTrack', track, name: 'A bass with a name that goes on and on and on for ever' });
    await page.evaluate('window.downloads = 0; HTMLAnchorElement.prototype.click = () => void downloads++');
    await page.tap('.song-button');
    const button = `[...document.querySelectorAll('.song-actions .button')].find((b) => b.innerText.trim() === 'Export separate tracks')`;
    expect(await page.evaluate(`isWhole(${button}.querySelector('.button-label'))`)).toBe(true);
    await page.evaluate(`${button}.scrollIntoView({ block: 'center' })`);
    await page.press('Export separate tracks');
    await page.until(`document.querySelector('[role=progressbar]')?.ariaValueText.startsWith('Track 1 of 3: A bass')`);
    const cancel = '.making-tracks .button';
    const [left, top, right, bottom] = await boxOf(page, cancel);
    expect(Math.min(right - left, bottom - top)).toBeGreaterThanOrEqual(48);
    expect(right).toBeLessThanOrEqual(size[0]);
    expect(await page.evaluate(`document.activeElement === document.querySelector('${cancel}')`)).toBe(true);
    await page.evaluate(`document.querySelector('${cancel}').scrollIntoView({ block: 'center' })`);
    await page.tap(cancel);
    await page.until(`!document.querySelector('.making-tracks') && studio.exporting === null`);
    await page.rest();
    expect(await page.evaluate(`document.activeElement === ${button}`)).toBe(true);
    expect(await page.evaluate('downloads')).toBe(0);
  }, 30_000);

  it('keeps what is said while a song is played until it can be read', async () => {
    await home({ size: SMALL });
    await page.openSlowSoul();
    await page.tap('.song-button');
    await page.tap('.song-play-entry');
    await page.until('document.querySelector("#stage-title")');
    // The row of the open song, which carries its name.
    await page.evaluate(`[...document.querySelectorAll('.stage-sources .row')].find((row) => /Current song/.test(row.innerText)).click()`);
    await page.until('document.querySelector("#stage-song")');
    await page.press('Start playing');
    await page.until('document.querySelector(".stage-highway canvas")');
    // As when it was chosen a moment before this began.
    expect(await page.evaluate(`studio.replaceSong({ type: 'newProject', template: 'empty' })`)).toBe(false);
    expect(await page.has('.notice')).toBe(false);
    await page.press('Pause');
    await page.press('Finish this run');
    await page.until('document.querySelector(".stage-results-score")');
    await page.press('Songs');
    await page.until('document.querySelector("#stage-title")');
    await page.press('Back to Song menu');
    await page.until('document.querySelector(".notice")');
    expect(await page.text('.notice')).toBe('Finish practising first, then open the other song again.');
    expect(await page.evaluate('studio.view.project.name')).toBe('Slow soul');
  }, 30_000);

  it('says why the last song did not open, also to somebody who takes their time over the first tap', async () => {
    await home();
    // It was saved by a newer version.
    await page.evaluate(`new Promise((done, failed) => {
      const request = indexedDB.open('roadie');
      request.onsuccess = () => {
        const change = request.result.transaction(['songs', 'projects', 'values'], 'readwrite');
        change.objectStore('songs').put({ id: 'newer', name: 'Rainy day', savedAt: 1 }, 'newer');
        change.objectStore('projects').put('{"version":2}', 'newer');
        change.objectStore('values').put('newer', 'last-song');
        change.oncomplete = done;
        change.onabort = failed;
      };
    })`);
    // Ten seconds of reading pass in one.
    await page.send('Page.addScriptToEvaluateOnNewDocument', {
      source: 'const wait = setTimeout; window.setTimeout = (f, ms, ...rest) => wait(f, ms > 3000 ? ms / 10 : ms, ...rest);',
    });
    await page.send('Page.reload');
    await page.until('window.studio?.view.notice && document.querySelector(".start-button")');
    await new Promise((resolve) => setTimeout(resolve, 1500));
    await page.tap('.start-button');
    await page.until('!document.querySelector(".start-screen")');
    expect(await page.text('.notice')).toMatch(/newer version of Roadie/);
    await page.until('!document.querySelector(".notice")');
  }, 30_000);

  it('keeps a song that was changed in two tabs twice, and says so', async () => {
    await home();
    await dispatch(page, { type: 'renameProject', name: 'Rainy day' });
    await page.evaluate('studio.listSaved()');
    const id = await page.evaluate<string>('studio.currentSong');
    const second = await look.home({ profile: page.profile });
    // Quick enough for the first to have only just opened it, which is no sign of trouble.
    expect(await second.evaluate('[studio.currentSong, studio.heldBack]')).toEqual([id, null]);
    await second.evaluate(`studio.dispatch({ type: 'addRegion', track: studio.view.project.tracks[0].id, start: 0, len: 3840 })`);
    await second.evaluate('studio.listSaved()');
    await dispatch(page, { type: 'setTempo', bpm: 77 });
    await page.until('document.querySelector(".notice")');
    expect(await page.text('.notice')).toBe('"Rainy day" was also changed in another tab. Both are kept under Your songs.');
    const songs = `studio.listSaved().then((all) => Promise.all(all.map(async ({ id }) => {
      const { tempo, tracks } = JSON.parse(await studio.practice.file(id));
      return [id, tempo === 77, tracks[0].regions.length];
    })))`;
    expect(await page.evaluate(songs)).toEqual([[await page.evaluate('studio.currentSong'), true, 0], [id, false, 1]]);
    expect(await page.evaluate('studio.view.canUndo')).toBe(true);
    expect(await second.has('.notice')).toBe(false);
    // Deleting is no second version, and nothing brings the song back but a change.
    await second.evaluate('studio.listSaved().then((all) => Promise.all(all.map(({ id }) => studio.deleteSaved(id))))');
    await page.evaluate('document.querySelector(".notice")?.click()');
    expect(await page.evaluate('studio.listSaved()')).toEqual([]);
    await dispatch(page, { type: 'setTempo', bpm: 78 });
    await page.until('document.querySelector(".notice")');
    expect(await page.text('.notice')).toBe('"Rainy day" was deleted in another tab. You changed it here, so this one is kept under Your songs.');
    expect(await page.evaluate('studio.listSaved().then((all) => all.map(({ id }) => id === studio.currentSong))')).toEqual([true]);
    expect(second.errors).toEqual([]);
    await second.close();
  }, 60_000);

  it.each([
    ['large window', LARGE], ['small window', SMALL], ['phone', [390, 844] as [number, number]],
    ['laptop', [1440, 900] as [number, number]], ['small laptop', [1280, 800] as [number, number]],
  ])('does not leave a song that cannot be saved before there is a file of it, on a %s', async (_, size) => {
    await home({ size });
    await dispatch(page, { type: 'renameProject', name: 'Rainy day' });
    await page.evaluate('studio.listSaved()');
    await page.evaluate(`(async () => {
      await studio.replaceSong({ type: 'newProject', template: 'empty' });
      studio.dispatch({ type: 'renameProject', name: 'Mine' });
      // As with a full disk, and the browser does not open its database again by itself either.
      const start = IDBDatabase.prototype.transaction;
      IDBDatabase.prototype.transaction = function (stores, mode) {
        const transaction = start.call(this, stores, mode);
        if (mode === 'readwrite') setTimeout(() => { try { transaction.abort(); } catch {} this.close(); });
        return transaction;
      };
      window.files = 0;
      HTMLAnchorElement.prototype.click = () => { files++; };
    })()`);
    await page.tap('.song-button');
    await page.until('document.querySelector(".saved-song")');
    const choose = async () => {
      await page.evaluate(`document.querySelector('.saved-song:not([aria-current])').scrollIntoView({ block: 'center' })`);
      await page.tap('.saved-song:not([aria-current])');
    };
    for (let i = 0; i < 2; i++) {
      await choose();
      await page.until('document.querySelector(".notice")');
      expect(await page.text('.notice')).toBe('"Mine" could not be saved in this browser, so it stays open. Save it as a file, then open the other one again.');
      expect(await page.evaluate('studio.view.project.name')).toBe('Mine');
      expect(await page.has('.sheet')).toBe(true);
      // Whoever wants to go on with this song after all does not have to put the notice away first.
      expect(await page.evaluate('overlap(".notice", ".sheet [aria-label=Close]")')).toBe(false);
      // Read, and put away.
      await page.tap('.notice');
      expect(await page.has('.notice')).toBe(false);
    }
    await page.evaluate(`document.querySelector('.song-actions').scrollIntoView({ block: 'center' })`);
    await page.press('Save as a file');
    expect(await page.evaluate('files')).toBe(1);
    await choose();
    await page.until('studio.view.project.name === "Rainy day" && !document.querySelector(".sheet")');
  }, 60_000);

  it('imports a local MIDI exercise and saves a best after the full run', async () => {
    await home({ size: SMALL });
    const revision = await page.evaluate('studio.view.revision');
    await page.tap('.song-button');
    await page.tap('.song-play-entry');
    await page.until('document.querySelector("#stage-title")');
    await page.send('Page.setInterceptFileChooserDialog', { enabled: true });
    const loadExercise = () => page.evaluate(`(() => {
      // Format 0: one original held note, then the end of the track.
      const events = [0, 0xc0, 25, 0, 0x90, 64, 90, 0x83, 0x60, 0x80, 64, 0, 0, 0xff, 0x2f, 0];
      const bytes = new Uint8Array([
        77, 84, 104, 100, 0, 0, 0, 6, 0, 0, 0, 1, 1, 224,
        77, 84, 114, 107, 0, 0, 0, events.length, ...events,
      ]);
      const picker = document.querySelector('input[aria-label="Song file from this device"]');
      const picked = new DataTransfer();
      picked.items.add(new File([bytes], 'One note exercise.mid', { type: 'audio/midi' }));
      picker.files = picked.files;
      picker.dispatchEvent(new Event('change', { bubbles: true }));
    })()`);
    await page.tap('[aria-labelledby=stage-hits] .row:first-child');
    await loadExercise();
    await page.until('document.querySelector(".stage-sources [role=alert]")');
    expect(await page.text('.stage-sources [role=alert]')).toContain('Is it your copy of Blinding Lights?');
    expect(await page.has('.stage-setup')).toBe(false);

    await page.tap('[aria-labelledby=stage-your-music] .row');
    await loadExercise();
    await page.until('document.querySelector("#stage-song")');
    expect(await page.text('#stage-song')).toBe('One note exercise');
    await page.evaluate(`(() => {
      const { start } = AudioBufferSourceNode.prototype;
      AudioBufferSourceNode.prototype.start = function (when, ...rest) { window.startsAt = when; return start.call(this, when, ...rest); };
    })()`);
    await page.press('Start playing');
    await page.until('document.querySelector(".stage-run")');
    // Only what was played can be a best. The one note comes after two seconds of count-in.
    await page.evaluate(`(async () => {
      while (studio.practice.time() < startsAt + 2) await new Promise((done) => setTimeout(done, 4));
      studio.touchOn(9, 64, 100);
      setTimeout(() => studio.touchOff(9), 60);
    })()`);
    await page.until('document.querySelector(".stage-results-score")', 15_000);
    expect(await page.text('.stage-results-score strong')).toBe('100%');
    expect(await page.text('.stage-results-score small')).toBe('Best run so far');
    const best = await page.evaluate(`Object.keys(localStorage).filter((key) => key.includes('roadie.play-song.v1/best/')).length`);
    expect(best).toBe(1);
    expect(await page.evaluate('studio.view.revision')).toBe(revision);
  }, 30_000);

  it('snaps controls and sections, folds either panel, and resets without changing the song', async () => {
    await home({ size: SMALL });
    const revision = await page.evaluate('studio.view.revision');
    await page.press('Collapse sounds');
    expect(await page.has('.macros')).toBe(false);
    await page.press('Collapse instrument');
    expect(await page.has('canvas.neck')).toBe(false);
    expect(await page.has('.macros')).toBe(true);
    await page.press('Show instrument');
    await page.press('Layout');
    // The rows scroll on a small screen.
    const layout = async (selector: string) => {
      await page.evaluate(`document.querySelector('.layout-panel ${selector}').scrollIntoView({ block: 'nearest' })`);
      await page.tap(`.layout-panel ${selector}`);
    };
    for (const [part, side] of [['Neck or keys', 'Top'], ['Sliders', 'Left'], ['Sound name', 'Bottom'], ['Roadie and Session', 'Left'], ['Transport', 'Bottom'], ['Views', 'Bottom']]) {
      await layout(`[aria-label="${part}"] [data-value=${side}]`);
    }
    for (const name of ['Tone', 'Echo']) await layout(`[aria-label="Move ${name}"]`);
    await page.press('Done');
    expect(await page.text('.macro:first-child .slider-name')).toBe('Echo');
    expect((await boxOf(page, '.top-bar'))[1]).toBeGreaterThan(600);
    expect((await boxOf(page, '.surface'))[1]).toBeLessThan(50);
    expect(await page.evaluate('overlap(".sound-title", ".macros")')).toBe(false);
    await page.press('Roadie');
    await page.until('document.querySelector(".roadie-talk")');
    expect((await boxOf(page, '.ask-panel'))[0]).toBe(0);
    await page.press('Roadie');
    await page.press('Layout');
    await page.press('Reset layout');
    await page.press('Done');
    expect(await page.text('.macro:first-child .slider-name')).toBe('Tone');
    expect((await boxOf(page, '.top-bar'))[1]).toBe(0);
    expect(await page.evaluate('studio.view.revision')).toBe(revision);
  }, 30_000);

  it.each(SIZES)('writes a song from words, plays it and opens it in the arranger, on the %s screen', async (_, size) => {
    await home({ size });
    await page.tap('.second-row [data-value=create]');
    await page.until('document.querySelector(".create-words")');
    // The song that plays stays in sight along the bottom, under the three columns.
    const [, top, , bottom] = await boxOf(page, '.top-bar');
    expect([top > size[1] / 2, bottom]).toEqual([true, size[1]]);
    for (const [a, b] of [['.create-nav', '.create-main'], ['.create-main', '.create-songs'], ['.create-songs', '.top-bar']] as const) {
      expect(await page.evaluate(`overlap('${a}', '${b}')`), `${a} and ${b}`).toBe(false);
    }
    await page.tap('.create-words');
    await page.type('Slow blues in E with harmonica and lyrics');
    expect(await page.text('.create-heard ul')).toContain('E major');
    expect(await page.text('.create-missing')).toContain('cannot sing');
    await page.tap('.create-go');
    await page.until('studio.status.state === "playing" && studio.status.tick > 0');
    expect(await page.text('.create-news')).toContain('5 tracks');
    expect(await page.evaluate('studio.view.project.tracks.map((t) => t.patch.id).includes("reed-harp")')).toBe(true);
    await page.tap('.create-cover-button');
    await page.until('studio.status.state === "stopped"');

    // Another song would lose the undo steps, so it asks first, and Escape is a no.
    await dispatch(page, { type: 'setTempo', bpm: 77 });
    await page.tap('.create-go');
    expect(await page.text('.create-ask')).toContain('undo steps are lost');
    await page.key('Escape');
    expect(await page.has('.create-ask')).toBe(false);
    expect(await page.evaluate('studio.view.project.tempo')).toBe(77);

    await page.press('Edit the tracks');
    await page.until('document.querySelector(".arrange, .timeline, canvas")');
    expect(await page.has('.create')).toBe(false);
    expect((await boxOf(page, '.top-bar'))[1]).toBe(0);
  }, 40_000);

  it('Create keeps the ways to the rest of the app, and everything in it is large enough to touch', async () => {
    await home({ size: SMALL });
    await page.tap('.second-row [data-value=create]');
    await page.until('document.querySelector(".create-words")');
    await page.press('Advanced');
    const small = await page.evaluate<string[]>(`[...document.querySelectorAll('.create button, .create-nav button, .create select')]
      .filter(isThere).filter((e) => { const { width, height } = e.getBoundingClientRect(); return width < 48 || height < 48; })
      .map((e) => e.className + ' ' + e.textContent)`);
    expect(small).toEqual([]);
    await page.press('Showroom');
    await page.until('document.querySelector(".guitar-showroom[open]")');
    await page.key('Escape');
    await page.press('Ask Roadie');
    await page.until('document.querySelector(".roadie-talk")');
    expect(await page.has('.create')).toBe(true);
    await page.press('Ask Roadie');
    await page.tap('.create-nav [title=Mix]');
    await page.until('document.querySelector(".second-row")');
    expect(await page.has('.create-nav')).toBe(false);
  }, 40_000);

  it.each(SIZES)('has Roadie as a pick in the corner that reacts and can be changed, on the %s screen', async (_, size) => {
    await home({ size });
    const face = () => page.evaluate<string>('document.querySelector(".roadie-button .pick").dataset.face');
    const [left, top, right, bottom] = await boxOf(page, '.roadie-button .pick');
    expect([left > size[0] - 180, right <= size[0], top > 0, bottom < 160]).toEqual([true, true, true, true]);
    expect(await face()).toBe('rests');
    await page.press('Roadie');
    await page.until('document.querySelector(".roadie-look")');
    await page.press('Change how Roadie looks');
    await page.tap('.pick-choice input[aria-label="Violet"]');
    await page.tap('.pick-choice input[aria-label="Teardrop"]');
    expect(await page.evaluate('document.querySelector(".roadie-button .pick").dataset.colour')).toBe('violet');
    await page.press('Change how Roadie looks');
    expect(await page.has('.pick-chooser')).toBe(false);
    // One that changes the sound. Other suggestions only answer.
    await page.evaluate(`{
      const wish = [...document.querySelectorAll('.roadie-talk .ask-welcome button')].find((one) => one.innerText.startsWith('Warm tape echo'));
      wish.dataset.wish = '';
      wish.scrollIntoView({ block: 'center' });
    }`);
    await page.tap('[data-wish]');
    await page.until('document.querySelector(".roadie-button .pick").dataset.face === "glad"');
    await page.until('document.querySelector(".roadie-button .pick").dataset.face === "rests"');
    // The next visit finds it as it was left.
    expect(await page.evaluate('[localStorage.getItem("roadie.pick-colour"), localStorage.getItem("roadie.pick-shape")]')).toEqual(['violet', 'drop']);
  }, 30_000);

  it.each(SIZES)('fixes the timing of a block from Arrange, and Undo brings it back, on the %s screen', async (_, size) => {
    await home({ size });
    await page.evaluate(`(() => {
      const track = studio.view.project.tracks[0].id;
      studio.dispatch({ type: 'addRegion', track, start: 0, len: 15360 });
      const region = studio.view.project.tracks[0].regions[0].id;
      const loose = [0, 55, -48, 20, 61, -35, 44, -52];
      for (let i = 0; i < 24; i++) studio.dispatch({ type: 'addNote', region, note: { key: 60, vel: 90, start: Math.max(0, i * 640 + loose[i % 8]), len: 200, string: 0 } });
      studio.dispatch({ type: 'endGesture' });
    })()`);
    const grid = () => page.evaluate('studio.view.project.tracks[0].regions[0].quantize.grid');
    await showView(page, 'arrange');
    await page.until('document.querySelector(".track")');
    await page.evaluate(`import('/src/ui/selection.ts').then((m) => m.setSelection({ region: studio.view.project.tracks[0].regions[0].id }))`);
    await page.until('document.querySelector(".action-bar")');
    const undo = () => page.evaluate<string | null>('studio.view.undoLabel');
    const before = await undo();
    const tidy = async () => {
      await page.press('More');
      await page.press('Tidy timing');
    };
    await tidy();
    await page.press('Fix it');
    // Every second triplet.
    expect(await grid()).toBe(320);
    expect(await page.text('.panel-bar [data-value="320"]')).toBe('1/8 triplet');
    // So far it is a preview: Cancel leaves the notes and the undo steps as they were.
    await page.press('Cancel');
    expect([await grid(), await undo()]).toEqual([0, before]);

    await tidy();
    await page.press('Fix it');
    await page.press('Apply tidy timing');
    expect(await page.has('.panel-bar')).toBe(false);
    expect(await undo()).not.toBe(before);
    await page.tap('[aria-label^="Undo"]');
    expect([await grid(), await undo()]).toEqual([0, before]);
  }, 30_000);

  it('records a looping GIF of the keys without opening an input device', async () => {
    await home({ size: SMALL });
    await page.tap('.surface [data-value=keys]');
    await page.press('Clip');
    await page.press('Silent GIF');
    await page.tap('.surface canvas');
    await page.tap('.capturing');
    await page.until('document.querySelector(".clip-panel img")?.naturalWidth');
    expect(await page.evaluate('document.querySelector(".clip-panel img").naturalWidth')).toBe(480);
    expect(await page.text('.clip-panel')).toContain('.gif');
    await page.press('New clip');
    await page.key('Escape');
    await page.tap('.surface [data-value=neck]');
  }, 15_000);

  it('Roadie Radio previews a result by tap or Enter without writing drums into the song', async () => {
    await home({ size: SMALL });
    await page.press('Roadie Radio');
    expect(await page.evaluate('document.querySelectorAll(".station-mark").length')).toBe(23);
    await page.tap('.which-song');
    await page.type('Electric Feel');
    await page.tap('.song-results button');
    await page.until('studio.status.previewingGroove && studio.demoIsPlaying');
    // The first bass part should load its tuned sound, even though it shares a factory preset.
    expect(await page.evaluate('trackNow().patch.id')).toBe('song-001-1');
    expect(await page.text('.pinned-song b')).toBe('Electric Feel');
    expect(await page.evaluate('document.querySelector(".pinned a").href')).toBe('https://music.youtube.com/search?q=MGMT%20Electric%20Feel');
    await page.press('Stop preview');
    await page.until('!studio.status.previewingGroove && !studio.demoIsPlaying');
    await page.size(...LARGE);
    await page.rest();
    await page.tap('.pinned-song');
    await page.key('Enter');
    await page.until('studio.status.previewingGroove && studio.demoIsPlaying');
    await page.press('Let go of this song');
    await page.until('!studio.status.previewingGroove && !studio.demoIsPlaying');
    expect(await page.evaluate('studio.view.project.tracks.every(t => !t.regions.length)')).toBe(true);
  });

  it('learns a chord, changes bass and fingering, then explores modes', async () => {
    await home({ size: SMALL, query: '?guitar=jamstik' });
    await page.press('Learn');
    expect(await page.text('.lesson h1')).toBe('C');
    await page.evaluate('guitar.pluck(5, 3, 90, 2000)');
    await page.until('document.querySelector(".lesson p[aria-live]").textContent.includes("E, G")');
    await page.evaluate('guitar.pluck(4, 2); guitar.pluck(3, 0)');
    await page.until('document.querySelector(".lesson p[aria-live]").textContent.includes("including the bass")');
    await page.until('!document.querySelector(".practice [data-sounding]")');
    await page.tap('.practice button');
    expect(await page.text('.lesson-name button')).toContain('Listen');
    await page.press('Root (C)');
    await page.press('1st (E)');
    expect(await page.text('.lesson h1')).toBe('C/E');
    await page.press('Fingering: more');
    expect(await page.text('.lesson .stepper output')).toContain('Shape 2');
    await page.press('Listen');
    await page.press('Stop example');
    await page.tap('.lesson-links button');
    expect(await page.text('.lesson h1')).toBe('Am');
    await page.press('Back');
    expect(await page.text('.lesson h1')).toBe('C/E');
    await page.press('Modes');
    await page.press('Ionian');
    await page.press('Dorian');
    await page.press('Degrees');
    expect(await page.text('.lesson h1')).toBe('C Dorian');
    expect(await page.has('.practice button[data-root]')).toBe(true);
    await page.press('Neck');
    expect(await page.has('.neck')).toBe(true);
  }, 120_000);

  describe('a footswitch', { timeout: 120_000 }, () => {
    it('says what it did in every view where the board cannot be seen', async () => {
      await home();
      const press = async () => {
        await page.until('!document.querySelector(".pedal-notice")');
        await dispatch(page, { type: 'runRemote', command: 'stomp5' });
        return page.text('.pedal-notice');
      };
      expect(await press()).toBe('Echo off');
      await showView(page, 'arrange');
      expect(await press()).toBe('Echo on');
      await showView(page, 'mix');
      expect(await press()).toBe('Echo off');
      await page.press('Tuner');
      expect(await press()).toBe('Echo on');
      await showView(page, 'play');
      await showBoard(page);
      expect(await press()).toBeNull();
      // "Which song?" lies over the board.
      await page.evaluate(`import('/src/ui/play/songs.ts').then((m) => m.isSearching.set(true))`);
      await page.rest();
      expect(await press()).toBe('Echo on');
    });
    it.each(SIZES)('says so large enough for the stool, and never on top of another notice, in a %s window', async (_, size) => {
      await home({ size, query: '?guitar=jamstik' });
      const overlaps = () => page.evaluate<boolean>('overlap(".pedal-notice", ".notice:not(.pedal-notice)")');
      const press = () => dispatch(page, { type: 'runRemote', command: 'stomp5' });
      await saveSound(page, 'Dusty tape');
      await press();
      expect(await page.evaluate('getComputedStyle(document.querySelector(".pedal-notice")).fontSize')).toBe('26px');
      expect(await overlaps()).toBe(false);
      await page.until('!document.querySelector(".pedal-notice")');
      await page.tap('.guitar-button');
      await page.until('document.querySelector(".guitar-pages")');
      await saveSound(page, 'Dusty tape');
      await press();
      expect(await overlaps(), 'beside a sheet').toBe(false);
    });
    it('is not pressed by the figures while a menu lies over the board', async () => {
      await home();
      await showBoard(page);
      const bypass = () => page.evaluate<Record<string, boolean>>('trackNow().patch.bypass');
      await page.key('6');
      expect(await bypass()).toMatchObject({ space: true });
      await page.tap('[data-unit=amp] .button');
      await page.key('6');
      await page.key('2');
      expect(await bypass()).toMatchObject({ space: true, dirt: false });
      expect(await page.has('.board')).toBe(true);
      await page.key('Escape');
      await page.key('6');
      expect(await bypass()).toMatchObject({ space: false });
    });
    it('that was pressed on the board is no news in the next view', async () => {
      await home();
      await showBoard(page);
      await page.key('6');
      await page.press('Sounds');
      expect(await page.text('.macro[data-off]')).toBe('Off Space');
      expect(await page.has('.pedal-notice')).toBe(false);
    });
    it('that is off shows on its slider, and a tap there switches it on again', async () => {
      await home({ size: SMALL });
      await dispatch(page, { type: 'runRemote', command: 'stomp6' });
      expect(await page.text('.macro[data-off]')).toBe('Off Space');
      await page.click(...(await middleOf(page, '.macro[data-off] .slider-value')));
      expect(await page.has('.macro[data-off]')).toBe(false);
      expect(await page.evaluate('trackNow().patch.bypass.space')).toBe(false);
    });
  });

  describe('a slider', { timeout: 120_000 }, () => {
    const space = () => page.evaluate<number>('trackNow().patch.macros[3]');
    const TOP = '.macro:nth-child(4) .slider-value';
    const NAME = '.macro:nth-child(4) .slider-name';
    it('that is off can be dragged from its top without switching anything on', async () => {
      await home({ size: SMALL });
      await dispatch(page, { type: 'runRemote', command: 'stomp6' });
      const before = await space();
      await drag(page, await middleOf(page, TOP), 60);
      expect(await space()).toBeLessThan(before - 0.1);
      expect(await page.evaluate('trackNow().patch.bypass.space')).toBe(true);
    });
    it('can be dragged from its number and its name, and a tap on either puts it back', async () => {
      await home();
      const usual = await space();
      for (const [place, way] of [[TOP, 60], [NAME, -60]] as const) {
        await drag(page, await middleOf(page, place), way);
        expect(Math.abs((await space()) - usual), place).toBeGreaterThan(0.1);
        await page.click(...(await middleOf(page, place)));
        expect(await space(), place).toBeCloseTo(usual, 3);
      }
      // One step for the drag and one for the way back, twice.
      for (let i = 0; i < 4; i++) await dispatch(page, { type: 'undo' });
      expect(await space()).toBeCloseTo(usual, 3);
      expect(await page.evaluate('studio.view.canUndo')).toBe(false);
    });
  });

  describe('the arrow keys', { timeout: 120_000 }, () => {
    it('do not reach the tracks under an open menu', async () => {
      await home();
      await page.openSlowSoul();
      const armed = () => page.evaluate<number>('studio.view.armed');
      const first = await armed();
      await page.key('ArrowDown');
      const second = await armed();
      expect(second).not.toBe(first);
      for (const opener of ['.tempo-button', '.track-menu', '.session-button']) {
        await page.tap(opener);
        await page.until('document.querySelector(".popover")');
        // Also after a tap on something in it that takes no keys.
        await page.evaluate('document.activeElement.blur()');
        await page.key('ArrowDown');
        await page.key('ArrowUp');
        await page.key('ArrowUp');
        expect(await armed(), opener).toBe(second);
        await page.key('Escape');
        await page.until('!document.querySelector(".popover")');
      }
    });
  });

  describe.each(SIZES)('in a %s window', { timeout: 240_000 }, (name, size) => {
    it('the pinned song shows its title, its artist and every tip in full', async () => {
      await home({ size });
      const cut = await page.evaluate<{ titles: string[]; artists: string[]; tips: string[] }>(`(async () => {
        const { playableSongs, playPart } = await import('/src/ui/play/songs.ts');
        const cut = { titles: [], artists: [], tips: [] };
        for (const song of playableSongs(studio.catalog)) {
          for (const i of song.parts.keys()) {
            playPart(studio, song, i);
            await drawn();
            if (!isWhole(document.querySelector('.pinned > p'))) cut.tips.push(song.parts[i].hint);
          }
          if (!isWhole(document.querySelector('.pinned-song b'))) cut.titles.push(song.title);
          if (!isWhole(document.querySelector('.pinned-song span'))) cut.artists.push(song.artist);
        }
        return cut;
      })()`);
      expect(cut.tips).toEqual([]);
      expect(cut.artists).toEqual([]);
      // One title has 49 letters.
      expect(cut.titles.length).toBeLessThanOrEqual(name === 'small' ? 1 : 0);
    });
    it('the tip of the pinned song can also be read beside the panel for asking', async () => {
      await home({ size });
      await page.key('s');
      await page.until('document.querySelector(".ask-panel")');
      const cut = await page.evaluate<string[]>(`(async () => {
        const { playableSongs, playPart } = await import('/src/ui/play/songs.ts');
        // Otherwise it says first what is being loaded.
        const ready = new Map(studio.catalog.instruments.map(({ id }) => [id, { state: 'ready' }]));
        Object.defineProperty(studio, 'instruments', { get: () => ready });
        const cut = [];
        for (const song of playableSongs(studio.catalog).slice(0, 80)) {
          playPart(studio, song, 0);
          await drawn();
          const places = ['.pinned > p', '.sound-title p:has(.sound-hint)'].map((one) => document.querySelector(one));
          if (!places.some(isWhole)) cut.push(song.parts[0].hint);
        }
        return cut;
      })()`);
      expect(cut).toEqual([]);
    });
    it('a pinned song beside the panel for asking keeps its title and its artist, and its sliders to themselves', async () => {
      await home({ size });
      await page.key('s');
      await page.until('document.querySelector(".ask-panel")');
      const cut = await page.evaluate<{ titles: string[]; artists: string[]; covered: string[] }>(`(async () => {
        const { playableSongs, playPart } = await import('/src/ui/play/songs.ts');
        const cut = { titles: [], artists: [], covered: [] };
        for (const song of playableSongs(studio.catalog)) {
          playPart(studio, song, 0);
          await drawn();
          if (!isWhole(document.querySelector('.pinned-song b'))) cut.titles.push(song.title);
          if (!isWhole(document.querySelector('.pinned-song span'))) cut.artists.push(song.artist);
          if (overlap('.sound-title', '.macros')) cut.covered.push(song.title);
        }
        return cut;
      })()`);
      expect(cut.covered).toEqual([]);
      expect(cut.titles.length).toBeLessThanOrEqual(name === 'small' ? 15 : 1);
      expect(cut.artists.length).toBeLessThanOrEqual(name === 'small' ? 7 : 0);
    });
    it('a track that cannot be heard says so, whole, and offers the way out', async () => {
      await home({ size });
      await page.openSlowSoul();
      const mixes = () => page.evaluate<{ mute: boolean; solo: boolean }[]>('studio.view.project.tracks.map(({ mix }) => mix)');
      const mix = (track: string, change: object) =>
        page.evaluate(`{ const { id, mix } = studio.view.project.tracks${track}; studio.dispatch({ type: 'setMix', track: id, mix: { ...mix, ...${JSON.stringify(change)} } }); }`).then(page.rest);
      for (const showsBoard of [false, true]) {
        if (showsBoard) await showBoard(page);
        expect(await page.has('.sound-unheard')).toBe(false);
        await mix('[0]', { mute: true });
        expect(await page.text('.sound-unheard')).toContain('This track is muted.');
        expect(await page.evaluate(`isWhole(document.querySelector('.sound-unheard span'))`)).toBe(true);
        await page.tap('.sound-unheard .button');
        expect((await mixes())[0]!.mute).toBe(false);
        await mix('[1]', { solo: true });
        expect(await page.text('.sound-unheard')).toContain('is on solo');
        await page.tap('.sound-unheard .button');
        expect((await mixes()).some(({ solo }) => solo)).toBe(false);
        await mix('[0]', { solo: true });
        expect(await page.has('.sound-unheard'), 'on solo itself').toBe(false);
        await mix('[0]', { solo: false });
      }
    });
    it('the menu of instruments has one line about each', async () => {
      await home({ size });
      await showBoard(page);
      await page.tap('[data-unit=instrument] .button');
      await page.rest();
      const { all, high, seen } = await page.evaluate<{ all: number; high: string[]; seen: number }>(`(() => {
        const rows = [...document.querySelectorAll('.menu .row')];
        const menu = document.querySelector('.menu').getBoundingClientRect();
        const lines = (e) => Math.round(e.getBoundingClientRect().height / parseFloat(getComputedStyle(e).lineHeight));
        return {
          all: rows.length,
          high: rows.filter((row) => [...row.querySelectorAll('b, small')].some((e) => lines(e) > 1)).map((row) => row.innerText),
          seen: rows.filter((row) => row.getBoundingClientRect().bottom <= menu.bottom).length,
        };
      })()`);
      expect(all).toBeGreaterThan(20);
      expect(high).toEqual([]);
      expect(seen).toBeGreaterThanOrEqual(name === 'small' ? 10 : 12);
    });
    it('the menu of instruments opens where the one that plays is', async () => {
      await home({ size });
      await showBoard(page);
      const bass = await page.evaluate<string>(`studio.catalog.patches.find(({ category }) => category === 'bass').id`);
      await dispatch(page, { type: 'setPreset', track: await page.evaluate('trackNow().id'), preset: bass });
      await page.tap('[data-unit=instrument] .button');
      await page.rest();
      expect(await page.evaluate(`(() => {
        const [menu, one] = ['.popover', '[aria-checked=true][role=menuitemradio]'].map((s) => document.querySelector(s).getBoundingClientRect());
        return one.top >= menu.top - 1 && one.bottom <= menu.bottom + 1;
      })()`)).toBe(true);
    });
    it('every sound of every station says in full what to do with it', async () => {
      await home({ size });
      await page.press('Roadie Radio');
      const cut = await page.evaluate<string[]>(`(async () => {
        const cut = [];
        for (const station of document.querySelectorAll('.stations button')) {
          station.click();
          await drawn();
          const rows = [...document.querySelectorAll('.along-sounds .row')];
          for (const row of rows) {
            const [box, text] = [row, row.querySelector('small')].map((e) => e.getBoundingClientRect());
            if (!isWhole(row.querySelector('small')) || text.bottom > box.bottom) cut.push(row.innerText);
          }
        }
        return cut;
      })()`);
      expect(cut).toEqual([]);
    });
    it('the board names every instrument in full, also under a pinned song, and clear of the description', async () => {
      await home({ size });
      await showBoard(page);
      const cut = () => page.evaluate<string[]>(`(async () => {
        const cut = [];
        for (const { id } of studio.catalog.patches) {
          studio.dispatch({ type: 'setPreset', track: trackNow().id, preset: id });
          await drawn();
          const name = document.querySelector('[data-unit=instrument] b');
          if (!isWhole(name)) cut.push(id + ': ' + name.textContent);
          if (overlap('[data-unit=instrument] b', '.sound-title p')) cut.push(id + ' lies on the description');
        }
        return cut;
      })()`);
      expect(await cut()).toEqual([]);
      await page.evaluate(`import('/src/ui/play/songs.ts').then((m) => m.playPart(studio, m.playableSongs(studio.catalog)[0], 0))`);
      await page.rest();
      expect(await cut(), 'under a pinned song').toEqual([]);
    });
    it('the arrows of the sound stay where they are when the board opens', async () => {
      await home({ size });
      const before = await boxOf(page, '.sound-steps');
      await showBoard(page);
      expect(await boxOf(page, '.sound-steps')).toEqual(before);
    });
    it('a notice covers nothing that can be touched', async () => {
      await home({ size, query: '?guitar=jamstik' });
      await page.openSlowSoul();
      const covered = () => page.evaluate<string[]>(`(async () => {
        // Until its typeface is here, the words are wider.
        await document.fonts.ready;
        const notice = document.querySelector('.notice');
        const p = notice.getBoundingClientRect();
        return [...document.querySelectorAll('.app button, .app [role=slider]')].filter((e) => {
          const q = e.getBoundingClientRect();
          return isThere(e) && !notice.contains(e) && p.left < q.right - 1 && q.left < p.right - 1 && p.top < q.bottom - 1 && q.top < p.bottom - 1;
        }).map((e) => e.ariaLabel || e.innerText);
      })()`);
      for (const view of ['play', 'arrange', 'mix']) {
        await showView(page, view);
        await saveSound(page, 'A sound with quite a long name');
        expect(await page.text('.notice'), view).toMatch(/My sounds/);
        expect(await covered(), view).toEqual([]);
      }
      await page.tap('.session-button');
      expect(await page.has('.session-about')).toBe(true);
      await page.key('Escape');
      await page.evaluate(`{
        const audio = { state: 'failed', message: 'The sound output stopped.' };
        Object.defineProperty(studio, 'audio', { configurable: true, get: () => audio });
        studio.dispatch({ type: 'setTempo', bpm: 87 });
      }`);
      await page.rest();
      expect(await page.text('.notice')).toBe('The sound output stopped. Try again');
      expect(await covered(), 'trouble').toEqual([]);
    });
  });

  describe.each(SIZES)('the tuner in a %s window', { timeout: 120_000 }, (_, size) => {
    const tune = async (cents: number) => {
      await page.evaluate(`guitar.pluck(5, 0, 90, 60000); guitar.bend(5, ${cents / 100})`);
      await page.until(`document.querySelector('.tuner-note')`);
    };
    /** The colour of the band, clear of every string, and of the note, as three numbers each. */
    const colors = () => page.evaluate<{ band: number[]; note: number[]; word: string }>(`(() => {
      const canvas = document.querySelector('.tuner-strings canvas');
      const [first, second] = [...document.querySelectorAll('.tuner-strings button')].map((e) => e.getBoundingClientRect());
      const y = (first.bottom + second.top) / 2 - canvas.getBoundingClientRect().top;
      const band = [...canvas.getContext('2d').getImageData(canvas.width / 2, Math.round(y * devicePixelRatio), 1, 1).data].slice(0, 3);
      const note = getComputedStyle(document.querySelector('.tuner-note')).color.match(/\\d+/g).slice(0, 3).map(Number);
      return { band, note, word: document.querySelector('.tuner-instruction p').textContent };
    })()`);
    const LAMP = [0xff, 0xc7, 0x74];

    it('shows the note in the colour of its string, and turns to the lamp once it is right', async () => {
      await home({ size, query: '?guitar=jamstik' });
      await page.evaluate(`studio.dispatch({ type: 'setInput', config: { ...studio.view.input, mode: 'mpe', stringOrder: 'highFirst', cleanup: 'off' } })`);
      await page.press('Tuner');
      await page.until('document.querySelector(".tuner")');
      await tune(-8);
      await page.until('document.querySelector(".tuner-cents b").textContent === "8"');
      expect(await page.text('.tuner-cents')).toBe('8 cents low');
      const off = await colors();
      expect(off.word).toBe('Tighten');
      expect(off.note).toEqual([0xf3, 0x9b, 0x43]);
      expect(off.band).not.toEqual(LAMP);
      await tune(0.5);
      await page.until('document.querySelector(".tuner-target").dataset.state === "inTune"');
      await page.rest();
      expect(await colors()).toEqual({ band: LAMP, note: LAMP, word: 'In tune' });
    });
    it('has the note over the band, and nothing on top of it', async () => {
      await home({ size, query: '?guitar=jamstik' });
      await page.evaluate(`studio.dispatch({ type: 'setInput', config: { ...studio.view.input, mode: 'mpe', stringOrder: 'highFirst', cleanup: 'off' } })`);
      await page.press('Tuner');
      await page.until('document.querySelector(".tuner")');
      // Before it is known which string is which there is no note to show.
      await page.evaluate('guitar.pluck(1, 0, 60, 60)');
      await page.until('studio.status.modeKnown');
      await page.tap('.tuner-strings button:nth-child(5)');
      await page.until('document.querySelector(".tuner-note")');
      const off = await page.evaluate<number>(`(() => {
        const { left, right } = document.querySelector('.tuner-note b').getBoundingClientRect();
        return Math.abs((left + right) / 2 - innerWidth / 2);
      })()`);
      expect(off).toBeLessThan(1);
      expect(await page.evaluate('overlap(".tuner-note", ".tuner-bar") || overlap(".tuner-note", ".tuner-strings")')).toBe(false);
      expect(await page.text('.tuner-foot')).toBe('String 5 is held. Tap it again to let go.');
      await page.tap('.tuner-strings button:nth-child(5)');
      expect(await page.evaluate('studio.tuner.state.config.choice')).toBe('auto');
    });
  });

  describe.each(SIZES)('the pedalboard in a %s window', { timeout: 120_000 }, (_, size) => {
    it('has its footswitches, also those that are missing, on one line, and its valves clear of the first knob', async () => {
      await home({ size });
      await showBoard(page);
      const middles = () => page.evaluate<number[]>(`[...document.querySelectorAll('.footswitch, .board-hear-it, .board-empty-place .button > .icon:not(.caret)')].map((e) => {
        const { top, height } = e.getBoundingClientRect();
        return top + height / 2;
      })`);
      const line = await middles();
      expect(line).toHaveLength(7);
      expect(Math.max(...line) - Math.min(...line)).toBeLessThan(1);
      expect(await page.evaluate(`(() => {
        const [valves, knob] = ['.board-valves', '[data-unit=amp] .knob-dial'].map((s) => document.querySelector(s).getBoundingClientRect());
        return knob.left - valves.right;
      })()`)).toBeGreaterThan(4);
    });
  });

  describe('"Which song?"', { timeout: 120_000 }, () => {
    const search = async () => {
      await home();
      await page.evaluate(`import('/src/ui/play/songs.ts').then((m) => m.isSearching.set(true))`);
      await page.until('document.querySelector(".song-field input") === document.activeElement');
    };
    const marked = () => page.evaluate<number>(`[...document.querySelectorAll('.song-results button')].findIndex((one) => one.matches('[data-marked]'))`);

    it('gets every letter, even when a tap beside the field has taken the cursor', async () => {
      await search();
      await page.type('mett');
      await page.tap('.song-count');
      expect(await page.evaluate('document.activeElement === document.body')).toBe(true);
      for (const key of 'rock') await page.key(key);
      expect(await page.evaluate('document.querySelector(".song-field input").value')).toBe('mettrock');
      expect(await page.evaluate('[studio.status.state, studio.view.project.cycle.on]')).toEqual(['stopped', false]);
    });
    it('gets Backspace and Space as well, which then start nothing', async () => {
      await search();
      await page.type('hey');
      await page.tap('.song-count');
      await page.key(' ');
      await page.key('j');
      await page.tap('.song-count');
      await page.key('Backspace');
      expect(await page.evaluate('document.querySelector(".song-field input").value')).toBe('hey ');
      expect(await page.evaluate('studio.status.state')).toBe('stopped');
    });
    it('marks what Enter takes, and the arrows move the mark from row to row', async () => {
      await search();
      expect(await marked()).toBe(-1);
      await page.type('the');
      expect(await marked()).toBe(0);
      const columns = await page.evaluate<number>(`(() => {
        const all = [...document.querySelectorAll('.song-results button')];
        return all.filter((one) => one.offsetTop === all[0].offsetTop).length;
      })()`);
      expect(columns).toBeGreaterThan(1);
      await page.key('ArrowDown');
      expect(await marked()).toBe(columns);
      const title = await page.text('[data-marked] b');
      await page.key('Enter');
      expect(await page.text('.pinned-song b')).toBe(title);
    });
    it('leaves a drummer their drums, and the arrows then go through drums', async () => {
      await home();
      const drums = await page.evaluate<string>(`studio.catalog.patches.find(({ category }) => category === 'drums').id`);
      await dispatch(page, { type: 'setPreset', track: await page.evaluate('trackNow().id'), preset: drums });
      await page.evaluate(`import('/src/ui/play/songs.ts').then((m) => m.playPart(studio, m.playableSongs(studio.catalog).find(({ parts }) => parts.length > 1), 0))`);
      await page.rest();
      expect(await page.text('.pinned > p')).toBe('This is the drummer. Choose another track to play a part.');
      expect(await page.evaluate(`[...document.querySelectorAll('.pinned-parts button')].every((one) => one.disabled)`)).toBe(true);
      await page.press('Next sound');
      expect(await page.evaluate('[trackNow().patch.category, trackNow().patch.id]')).toEqual(['drums', expect.not.stringMatching(drums)]);
    });
  });

  describe.each(SIZES)('what can be touched in a %s window', { timeout: 240_000 }, (_, size) => {
    /** Everything that takes a finger, as boxes, and what is wrong with them. */
    const faults = () => page.evaluate<string[]>(`(() => {
      const LARGE = '.transport-button, .footswitch, .sound-steps button';
      const all = [...document.querySelectorAll('button, a[href], input, textarea, [role=slider]')].filter((e) => {
        if (!e.getClientRects().length || e.closest('[inert]') || e.disabled) return false;
        if (getComputedStyle(e).pointerEvents === 'none') return false;
        // What has scrolled out of its area cannot be touched.
        const { left, top, width, height } = e.getBoundingClientRect();
        const there = document.elementFromPoint(left + width / 2, top + height / 2);
        return there !== null && (e.contains(there) || there.contains(e));
      });
      const name = (e) => (e.ariaLabel || e.innerText || e.className).replace(/\\s+/g, ' ').slice(0, 40);
      const box = (e) => e.closest('.field-box, .knob') ?? e;
      const found = [];
      for (const e of all) {
        const { width, height } = box(e).getBoundingClientRect();
        const least = e.matches(LARGE) ? 64 : 48;
        if (height < least - 0.5 || width < Math.min(least, 48) - 0.5) found.push(name(e) + ' is ' + Math.round(width) + ' x ' + Math.round(height));
      }
      all.forEach((a, i) => all.slice(i + 1).forEach((b) => {
        const [p, q] = [box(a), box(b)];
        if (p === q || p.contains(q) || q.contains(p)) return;
        const [r, s] = [p, q].map((one) => {
          // Only what shows of it.
          const { left, right, top, bottom } = one.getBoundingClientRect();
          const area = one.closest('.scrolls, .track-column')?.getBoundingClientRect() ?? { left: 0, right: innerWidth, top: 0, bottom: innerHeight };
          return { left: Math.max(left, area.left), right: Math.min(right, area.right), top: Math.max(top, area.top), bottom: Math.min(bottom, area.bottom) };
        });
        const wide = Math.min(r.right, s.right) - Math.max(r.left, s.left);
        const high = Math.min(r.bottom, s.bottom) - Math.max(r.top, s.top);
        if (wide > 1 && high > 1) found.push(name(a) + ' and ' + name(b) + ' share ' + Math.round(wide) + ' x ' + Math.round(high));
      }));
      return found;
    })()`);
    const start = async () => {
      await home({ size, query: '?guitar=jamstik' });
        await page.openSlowSoul();
    };

    it('is large enough and has its place to itself, while playing', async () => {
      await start();
      expect(await faults()).toEqual([]);
      await page.press('Pedalboard');
      expect(await faults(), 'the pedalboard').toEqual([]);
      await page.evaluate(`import('/src/ui/play/songs.ts').then((m) => m.playPart(studio, m.playableSongs(studio.catalog).find(({ title }) => title.startsWith("I Guess That's Why")), 0))`);
      await page.rest();
      expect(await faults(), 'the pedalboard under a pinned song').toEqual([]);
      await page.press('Sounds');
      expect(await faults(), 'the sliders under a pinned song').toEqual([]);
      await page.key('s');
      await page.until('document.querySelector(".roadie-talk")');
      expect(await faults(), 'beside Roadie').toEqual([]);
      await page.press('Change how Roadie looks');
      expect(await faults(), 'while choosing a pick').toEqual([]);
      await page.press('Sound design');
      await page.until('document.querySelector(".ask-panel .row")');
      expect(await faults(), 'beside Sound design').toEqual([]);
    });
    it('is so on every shelf of sounds, with keys, and while looking for a song', async () => {
      await start();
      await page.press('Roadie Radio');
      expect(await faults(), 'play along').toEqual([]);
      await page.press('My sounds');
      expect(await faults(), 'no sounds of one\'s own').toEqual([]);
      for (const name of ['Dusty tape', 'A sound with quite a long name']) {
        await page.evaluate(`studio.dispatch({ type: 'saveSound', patch: { ...trackNow().patch, id: '', name: '${name}' } })`);
      }
      await page.until('document.querySelectorAll(".own-tile").length === 2 && !document.querySelector(".notice")');
      expect(await faults(), 'my sounds').toEqual([]);
      await page.tap('.surface .chooser [data-value=keys]');
      expect(await faults(), 'keys').toEqual([]);
      await page.press('Roadie Radio');
      await page.tap('.which-song');
      await page.type('the');
      expect(await faults(), 'the search').toEqual([]);
    });
    it('is so in the tuner without a guitar and with a string that is held', async () => {
      await home({ size, query: '?guitar=none' });
      await page.press('Tuner');
      await page.until('document.querySelector(".tuner-trouble")');
      expect(await faults(), 'nothing to listen to').toEqual([]);
      expect(await page.evaluate('overlap(".tuner-trouble > div", ".tuner-strings button")')).toBe(false);
      await page.close();
      await home({ size, query: '?guitar=jamstik' });
      await page.press('Tuner');
      await page.until('document.querySelector(".tuner")');
      await page.tap('.tuner-strings button:nth-child(2)');
      expect(await faults(), 'a held string').toEqual([]);
    });
    it('is so in the other views as well', async () => {
      await start();
      await showView(page, 'arrange');
      await page.until('document.querySelector(".track")');
      expect(await faults(), 'arrange').toEqual([]);
      await page.evaluate(`import('/src/ui/selection.ts').then((m) => m.setSelection({ region: studio.view.project.tracks[1].regions[0].id }))`);
      await page.rest();
      expect(await faults(), 'arrange with a region').toEqual([]);
      await page.press('Edit');
      await page.until('document.querySelector(".editor")');
      expect(await faults(), 'the note editor').toEqual([]);
      await page.press('Full height');
      expect(await faults(), 'the note editor over all of the view').toEqual([]);
      await page.press('Tidy timing');
      expect(await faults(), 'tidying in the note editor').toEqual([]);
      await showView(page, 'mix');
      await page.until('document.querySelector(".strip")');
      expect(await faults(), 'mix').toEqual([]);
      const preset = await page.evaluate<string>('studio.catalog.patches[0].id');
      for (const count of [8, 16]) {
        const more = count - (await page.evaluate<number>('studio.view.project.tracks.length'));
        for (let i = 0; i < more; i++) await dispatch(page, { type: 'addTrack', preset });
        expect(await faults(), `mix with ${count} tracks`).toEqual([]);
      }
      await showView(page, 'arrange');
      expect(await faults(), 'arrange with 16 tracks').toEqual([]);
      await page.press('Tuner');
      await page.until('document.querySelector(".tuner")');
      expect(await faults(), 'tuner').toEqual([]);
    });
    it('is so in what opens over the views', async () => {
      await start();
      for (const [opener, thing] of [['.tempo-button', '.tempo-editor'], ['.record-start', '.menu'], ['.track-menu', '.menu'], ['.session-button', '.session-about']]) {
        await page.tap(opener!);
        await page.until(`document.querySelector('${thing}')`);
        await new Promise((resolve) => setTimeout(resolve, 200));
        expect(await page.evaluate(`(() => {
          const over = document.querySelector('${thing}');
          const { left, top, right, bottom } = over.getBoundingClientRect();
          return left >= 0 && top >= 0 && right <= innerWidth && bottom <= innerHeight && over.scrollWidth <= over.clientWidth + 1;
        })()`), thing).toBe(true);
        expect((await faults()).filter((fault) => !fault.includes(' share ')), thing).toEqual([]);
        await page.key('Escape');
      }
    });
    it('is so for a guest in a full session', async () => {
      const host = new PretendHost();
      await guest({ size, host });
      const names = ['Ana', 'Bartholomew', 'Chioma', 'Dee', 'Emil', 'Fatou', 'Gustav'];
      const guests = names.map((name, i) => ({ ...host.me, id: i + 2, name }));
      host.say({ type: 'players', players: [host.host, ...guests], settings: { rights: 'play', everyoneTransport: false, timing: 'auto' } });
      // All eight, those the strip only counts among them.
      await page.until('document.querySelectorAll(".person").length + Number(document.querySelector(".people-more")?.textContent ?? 0) === 8');
      expect(await faults()).toEqual([]);
      await showView(page, 'arrange');
      await page.until('document.querySelector(".track")');
      expect(await faults(), 'arrange').toEqual([]);
      await showView(page, 'mix');
      await page.until('document.querySelector(".strip")');
      expect(await faults(), 'mix').toEqual([]);
    });
    it('is so on the sheets for the song and the guitar', async () => {
      await start();
      await page.tap('.song-button');
      await page.until('document.querySelector(".templates")');
      expect(await faults(), 'the song').toEqual([]);
      await page.key('Escape');
      await page.tap('.guitar-button');
      await page.until('document.querySelector(".guitar-pages")');
      for (const about of ['guitar', 'feel', 'remote', 'others']) {
        await page.tap(`.guitar-pages [data-value=${about}]`);
        expect(await faults(), about).toEqual([]);
      }
    });
    it('is so at the door, where the words do not lie on the strings', async () => {
      await guest({ size });
      await page.evaluate(`sessionStorage.clear(); location.hash = '#join=${SECRET}'; location.reload()`).catch(() => {});
      await page.until('document.querySelector(".door input")');
      expect(await faults()).toEqual([]);
      expect(await page.evaluate(`document.querySelector('.door-hint').getBoundingClientRect().bottom < document.querySelector('.start-strings').getBoundingClientRect().top`)).toBe(true);
    });
    it('has bar 1 of the timeline, the first bar of the notes and the nut of the neck below each other', async () => {
      await start();
      await showView(page, 'arrange');
      await page.until('document.querySelector(".track")');
      const side = await page.evaluate<number>("parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--side'))");
      const leftOf = (selector: string) => page.evaluate<number>(`document.querySelector('${selector}').getBoundingClientRect().left`);
      expect(await leftOf('.playhead')).toBeCloseTo(side - 0.75, 1);
      // Where a header ends its lane does.
      const heights = await page.evaluate<number[]>(`[...document.querySelectorAll('.track')].map((e) => e.getBoundingClientRect().height)`);
      expect(new Set(heights).size).toBe(1);
      expect(heights[0]).toBeGreaterThanOrEqual(96);
      if (await page.has('.neck-strip')) expect(await leftOf('.neck-strip canvas')).toBeCloseTo(side - 8, 1);
      else expect(size).toBe(SMALL);
      await page.evaluate(`import('/src/ui/selection.ts').then((m) => { const { id } = studio.view.project.tracks[1].regions[0]; m.setSelection({ region: id, editor: id }); })`);
      await page.until('document.querySelector(".editor .playhead")');
      await page.rest();
      expect(await leftOf('.editor .playhead')).toBeCloseTo(side - 0.75, 1);
    });
    it('has the faders of all tracks and the main one on the same scale', async () => {
      await start();
      await showView(page, 'mix');
      await page.until('document.querySelector(".strip")');
      const lines = () => page.evaluate<number[]>(`(() => {
        const zero = [...document.querySelectorAll('.mix-scale span')].find((e) => e.textContent.trim() === '0').getBoundingClientRect();
        const middles = [...document.querySelectorAll('.strip')].map((strip) => {
          const { top, height } = strip.querySelector('.fader-handle').getBoundingClientRect();
          return top + height / 2;
        });
        return [zero.top + zero.height / 2, ...middles];
      })()`);
      const level = async (count: number) => {
        const { tracks } = await page.evaluate<{ tracks: { id: number; mix: object }[] }>('studio.view.project');
        expect(tracks).toHaveLength(count);
        for (const { id, mix } of tracks) await dispatch(page, { type: 'setMix', track: id, mix: { ...mix, volume: 0.8 } });
        await page.rest();
        const [zero, ...middles] = await lines();
        for (const middle of middles) expect(Math.abs(middle - zero!), `${count} tracks`).toBeLessThan(1.1);
      };
      await level(4);
      const preset = await page.evaluate<string>('studio.catalog.patches[0].id');
      for (let i = 0; i < 4; i++) await dispatch(page, { type: 'addTrack', preset });
      await page.rest();
      await level(8);
      for (let i = 0; i < 8; i++) await dispatch(page, { type: 'addTrack', preset });
      await page.rest();
      await level(16);
    });
    it('has a first line in which nothing meets, however far the song goes', async () => {
      await start();
      await dispatch(page, { type: 'setTempo', bpm: 186.5 });
      await dispatch(page, { type: 'renameProject', name: 'A rather long name for a song' });
      await page.evaluate('document.querySelector(".position").textContent = "128.4"');
      const edges = await page.evaluate<[string, number, number][]>(`['.song b', '.transport', '.position', '.tempo-button', '.toggles', '.master'].map((one) => {
        const range = document.createRange();
        range.selectNodeContents(document.querySelector(one));
        const { left, right } = one === '.song b' ? document.querySelector(one).getBoundingClientRect() : range.getBoundingClientRect();
        return [one, left, right];
      })`);
      // The figure is set anew with every frame, so its width is measured apart.
      const width = await page.evaluate<number>(`(() => {
        const copy = document.querySelector('.position').cloneNode();
        copy.textContent = '128.4';
        copy.style.cssText = 'position: absolute; width: max-content';
        document.body.append(copy);
        const { width } = copy.getBoundingClientRect();
        copy.remove();
        return width;
      })()`);
      const position = edges.find(([one]) => one === '.position')!;
      position[2] = position[1] + width;
      edges.slice(1).forEach(([one, left], i) => expect(left, `${edges[i]![0]} and ${one}`).toBeGreaterThanOrEqual(edges[i]![2]));
    });
  });

  describe('extras', { timeout: 60_000 }, () => {
    const PHONE = [390, 844] as [number, number];
    /** Taps one of the switches in the Layout panel. */
    const flip = async (name: string) => {
      await page.press('Layout');
      const at = await page.evaluate<number>(`[...document.querySelectorAll('.extra-switches [role=switch]')].findIndex((one) => one.innerText.startsWith('${name}'))`);
      // Extras sit below the dock rows on smaller screens. Scroll, then hit-test the actual switch.
      const selector = `.extra-switches [role=switch]:nth-child(${at + 1})`;
      await page.evaluate(`document.querySelector('${selector}').scrollIntoView({ block: 'center' })`);
      await page.tap(selector);
      await page.press('Done');
    };
    const ground = () => page.evaluate<string>(`getComputedStyle(document.documentElement).getPropertyValue('--ground')`);

    it('are not there until somebody turns them on, and gone without a trace afterwards', async () => {
      await home({ size: LARGE });
      await showView(page, 'arrange');
      await page.until('document.querySelector(".neck-strip")');
      const room = await boxOf(page, '.arrange-main');
      expect([await page.has('.band'), await ground()]).toEqual([false, '#1b201f']);
      expect(await page.evaluate('performance.getEntriesByType("resource").some(({ name }) => name.includes("/pictures/"))')).toBe(false);
      const revision = await page.evaluate('studio.view.revision');

      await flip('The band');
      await page.until('document.querySelector(".band-member")');
      expect((await boxOf(page, '.arrange-main'))[3]).toBeLessThan(room[3]);
      await flip('Graphite');
      expect(await ground()).toBe('#14171c');
      await page.until('document.querySelector(".band-member")');

      await flip('Graphite');
      await flip('The band');
      expect([await page.has('.band'), await ground()]).toEqual([false, '#1b201f']);
      expect(await boxOf(page, '.arrange-main')).toEqual(room);
      expect(await page.evaluate('studio.view.revision')).toBe(revision);
    });

    it.each(SIZES)('has a roadie for each track, who takes you there, on the %s screen', async (_, size) => {
      await home({ size });
      await page.evaluate(`['bass', 'drums', 'guitar'].forEach((kind) =>
        studio.dispatch({ type: 'addTrack', preset: studio.catalog.patches.find(({ category }) => category === kind).id }))`);
      await flip('The band');
      for (const view of ['arrange', 'mix']) {
        await showView(page, view);
        await page.until(`isThere(document.querySelector('.${view} .band-member:nth-child(4)'))`);
        await page.tap('.band-member:nth-child(3)');
        expect(await page.evaluate('trackNow().patch.category')).toBe('drums');
        expect(await page.evaluate('document.querySelector(".band-member[aria-pressed=true]").ariaLabel')).toMatch(/, (snare|pads)$/);
        await page.tap('.band-member:nth-child(1)');
        expect(await page.has('.band-member:nth-child(1)[aria-pressed=true]')).toBe(true);
        // Nothing of the view lies under the stage.
        expect(await page.evaluate(`overlap('.band', '${view === 'mix' ? '.desk' : '.arrange-main'}')`)).toBe(false);
      }
    });

    it('plays along, but only whoever is heard', async () => {
      await home({ size: LARGE });
      await flip('The band');
      await page.tap('.second-row [data-value=create]');
      await page.until('document.querySelector(".create-words")');
      await page.tap('.create-words');
      // Its drummer and bassist come in after the intro.
      await page.type('Slow blues in E with harmonica');
      await page.tap('.create-go');
      await page.until('studio.status.state === "playing" && studio.status.tick > 0');
      await page.press('Edit the tracks');
      const heard = `[...document.querySelectorAll('.band-member')].map((one) => Number(one.style.getPropertyValue('--loud')) > 0)`;
      await page.until(`${heard}.includes(true)`);
      expect(await page.evaluate(heard)).toContain(false);
      expect(await page.has('.band[data-playing]')).toBe(true);
      await page.press('Stop');
      await page.until('studio.status.state === "stopped"');
      await page.rest();
      expect(await page.has('.band[data-playing]')).toBe(false);
    }, 40_000);

    it('lets you change how you look, and keeps it', async () => {
      await home({ size: SMALL });
      await flip('The band');
      await showView(page, 'mix');
      await page.until('document.querySelector(".band-you")');
      await page.tap('.band-you');
      await page.press('Punk');
      expect(await page.evaluate('localStorage.getItem("roadie.band-hair")')).toBe('mohawk');
      for (const small of await page.evaluate<number[]>(`[...document.querySelectorAll('.band-maker :is(button, input)')].map((one) => {
        const { width, height } = one.getBoundingClientRect();
        return Math.min(width, height);
      })`)) expect(small).toBeGreaterThanOrEqual(48);
      await page.key('Escape');
      expect(await page.has('.band-maker')).toBe(false);
    });

    it('fits a phone, and scrolls to where you are', async () => {
      await home({ size: PHONE });
      await page.evaluate(`['bass', 'drums', 'guitar', 'organ', 'keys'].forEach((kind) =>
        studio.dispatch({ type: 'addTrack', preset: studio.catalog.patches.find(({ category }) => category === kind).id }))`);
      // Step along the strip as a phone player would when Arrange is off screen.
      for (const destination of ['Sliders', 'Pedalboard', 'Arrange']) {
        await page.press(`Next view: ${destination}`);
        await page.rest();
      }
      await page.tap('.mobile-more-button');
      await page.until('document.querySelector(".extra-switches")');
      await page.evaluate('document.querySelectorAll(".extra-switches [role=switch]")[1].click()');
      await page.key('Escape');
      await page.until('document.querySelector(".band-member[aria-pressed=true]")');
      await page.rest();
      const [left, , right] = await boxOf(page, '.band-member[aria-pressed=true]');
      expect(left).toBeGreaterThanOrEqual(0);
      expect(right).toBeLessThanOrEqual(390);
      expect(await page.evaluate('document.documentElement.scrollWidth')).toBe(390);
      // A mouse wheel goes along the stage as well.
      const at = await page.evaluate<number>('document.querySelector(".band-stage").scrollLeft');
      expect(at).toBeGreaterThan(0);
      await page.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: 150, y: (await middleOf(page, '.band-stage'))[1], deltaX: 0, deltaY: -900 });
      await page.until('document.querySelector(".band-stage").scrollLeft === 0');
    });
  });

  // Measure the actual label and progress line independently of instrument download speed.
  it('leaves room for the loading line below the sound description', async () => {
    await home({ size: LARGE });
    await page.until("document.querySelector('.sound-title p')");
    for (const [width, height, pinned] of [[...LARGE, false], [1180, 720, false], [800, 640, false], [1180, 720, true]] as const) {
      await page.size(width, height);
      await page.rest();
      if (pinned) {
        await showBoard(page);
        await page.evaluate(`import('/src/ui/play/songs.ts').then((m) => m.playPart(studio, m.playableSongs(studio.catalog)[0], 0))`);
        await dispatch(page, { type: 'setPreset', track: await page.evaluate('trackNow().id'), preset: 'chorus-coast' });
        await page.until("document.querySelector('.sound[data-pinned] [data-unit=instrument] b')");
      }
      // Hold the transient loading state still in the live title grid.
      const fits = await page.evaluate<boolean>(`(() => {
        const original = document.querySelector('.sound-title p');
        const message = document.createElement('p');
        message.className = 'sound-loading';
        message.innerHTML = '<span class="loading-detail">Loading Stage electric piano. You can play a stand-in now.</span>' +
          '<span class="loading-progress">Loading 100%</span><i></i>';
        original.replaceWith(message);
        const words = message.querySelector('.loading-detail').getBoundingClientRect();
        const line = message.querySelector('i').getBoundingClientRect();
        const board = document.querySelector('.sound[data-pinned] [data-unit=instrument] b');
        const clear = !board || line.bottom <= board.getBoundingClientRect().top;
        message.replaceWith(original);
        return clear && words.height > 0 && line.width > 0 && words.bottom + 3 <= line.top;
      })()`);
      expect(fits, width + 'px' + (pinned ? ' pinned' : '')).toBe(true);
    }
  });

  describe('a phone', { timeout: 120_000 }, () => {
    const PANES = ['create', 'sounds', 'play', 'sliders', 'board', 'arrange', 'mix', 'tuner'];
    const pane = () => page.evaluate<string>('document.querySelector(".mobile-nav [aria-checked=true]").dataset.value');
    const show = (name: string) => page.evaluate(`document.querySelector('.mobile-nav [data-value=${name}]').click()`).then(page.rest);
    const swipe = async ([x, y]: [number, number], dx: number) => {
      const mouse = (type: string, at: number, buttons: number) =>
        page.send('Input.dispatchMouseEvent', { type, x: at, y, button: 'left', buttons, clickCount: 1 });
      await mouse('mousePressed', x, 1);
      for (let i = 1; i <= 6; i++) await mouse('mouseMoved', x + (dx * i) / 6, 1);
      await mouse('mouseReleased', x + dx, 0);
      // The pedal takes 160 ms to its place.
      await page.evaluate('new Promise((done) => setTimeout(done, 220))').then(page.rest);
    };

    it.each<[string, [number, number]]>([['large', [430, 932]], ['usual', [393, 660]], ['small', [320, 568]], ['wide', [852, 340]]])(
      'has no words over other words on any pedal, on a %s one',
      async (_, size) => {
        await home({ size });
        for (const name of PANES) {
          await show(name);
          await page.until(`document.querySelector('.view-main > *')`);
          const found = await page.evaluate<string[]>(`(() => {
            const texts = [];
            const walk = document.createTreeWalker(document.querySelector('.app'), NodeFilter.SHOW_TEXT);
            for (let node; (node = walk.nextNode()); ) {
              const holder = node.parentElement;
              if (!node.data.trim() || !isThere(holder) || holder.closest('.pedal-next')) continue;
              const range = document.createRange();
              range.selectNodeContents(node);
              // Measure each line separately so the gaps around a wrapped phrase stay empty.
              for (let { left, right, top, bottom } of range.getClientRects()) {
                // Only what is not cut off by a list that scrolls, say.
                for (let around = holder; around; around = around.parentElement) {
                  if (getComputedStyle(around).overflow === 'visible') continue;
                  const box = around.getBoundingClientRect();
                  [left, right] = [Math.max(left, box.left), Math.min(right, box.right)];
                  [top, bottom] = [Math.max(top, box.top), Math.min(bottom, box.bottom)];
                }
                // The form of Create scrolls behind its button, which stands on a ground of its own.
                const ground = holder.closest('.create-main') && document.querySelector('.create-finish');
                if (ground && !ground.contains(holder)) bottom = Math.min(bottom, ground.getBoundingClientRect().top + 12);
                if (right - left > 2 && bottom - top > 4) texts.push({ node, words: node.data.trim(), left, right, top, bottom });
              }
            }
            // An ellipsis can produce two rectangles for the same node. Compare distinct text nodes.
            const over = (a, b) => a.node !== b.node && Math.min(a.right, b.right) - Math.max(a.left, b.left) > 2 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 3;
            return texts.flatMap((a, i) => texts.slice(i + 1).filter((b) => over(a, b)).map((b) => a.words + ' / ' + b.words));
          })()`);
          expect(found, name).toEqual([]);
          expect(await page.evaluate('document.documentElement.scrollWidth <= innerWidth'), name).toBe(true);
        }
      },
    );
    // Hold the transient progress state still even when no instrument packs are installed.
    it('keeps phone loading progress readable on one line clear of the track button', async () => {
      await home({ size: [320, 568] });
      await show('sounds');
      await page.until("document.querySelector('.sound-title p')");
      for (const [width, height] of [[320, 568], [393, 660], [430, 932], [852, 340]] as const) {
        await page.size(width, height);
        await page.rest();
        // Measure a temporary copy in the real grid without changing application state.
        const fits = await page.evaluate<boolean>(`(() => {
          const original = document.querySelector('.sound-title p');
          const message = document.createElement('p');
          message.className = 'sound-loading';
          message.innerHTML = '<span class="loading-detail">Loading Stage electric piano. You can play a stand-in now.</span>' +
            '<span class="loading-progress">Loading 100%</span>';
          const line = document.createElement('i');
          message.append(line);
          original.replaceWith(message);
          const text = message.getBoundingClientRect();
          const progress = line.getBoundingClientRect();
          const track = document.querySelector('.sound-title .track-menu').getBoundingClientRect();
          const words = message.querySelector('.loading-progress').getBoundingClientRect();
          const fits = message.innerText === 'Loading 100%' && words.height >= 16 && words.bottom + 3 <= progress.top &&
            message.scrollWidth <= message.clientWidth && message.scrollHeight <= message.clientHeight &&
            progress.width > 0 && progress.right <= text.right + 1 && progress.bottom <= text.bottom + 1 &&
            (text.right <= track.left + 1 || text.top >= track.bottom - 1);
          message.replaceWith(original);
          return fits;
        })()`);
        expect(fits, `loading at ${width} px`).toBe(true);
      }
    });

    // Resizing must release the space taken by the step buttons once all the names fit.
    it('reaches the end of the phone strip and hides both arrows when the names fit', async () => {
      await home({ size: [320, 800] });
      await show('create');
      for (const name of PANES.slice(1)) {
        await page.tap('.mobile-nav-step:last-child');
        await page.rest();
        expect(await pane()).toBe(name);
      }
      expect(await page.evaluate("document.querySelector('.mobile-nav-step:last-child').disabled")).toBe(true);
      // Leave less than one button spare so a self-sustaining overflow shows up.
      const names = await page.evaluate<number>("document.querySelector('.mobile-nav > .chooser').scrollWidth");
      await page.size(names + 24, 900);
      await page.rest();
      await page.until("!document.querySelector('.mobile-nav-step')", 3000);
      expect(await pane()).toBe('tuner');
    });

    it('brings the next pedal with a swipe, unless the finger plays or turns something', async () => {
      await home({ size: [393, 660] });
      const seen = [await pane()];
      // On their names it works from every one of them.
      for (let i = 0; i < 6; i++) {
        await swipe([200, 556], -180);
        seen.push(await pane());
      }
      expect(seen).toEqual(['play', 'sliders', 'board', 'arrange', 'mix', 'tuner', 'tuner']);
      await show('play');
      await swipe([200, 75], -180);
      expect(await pane()).toBe('sliders');
      // The neck, and the timeline with its ruler, which is there as soon as the pedal is.
      await show('play');
      await swipe([300, 380], -180);
      expect(await pane()).toBe('play');
      await swipe([200, 556], -180);
      await swipe([200, 556], -180);
      await swipe([200, 556], -180);
      await swipe([300, 75], -180);
      expect(await pane()).toBe('arrange');
      await show('sliders');
      const tone = () => page.evaluate<number>('trackNow().patch.macros[0]');
      const before = await tone();
      await swipe(await middleOf(page, '.slider-column .fader'), 180);
      expect([await pane(), await tone()]).toEqual(['play', before]);
      await show('sliders');
      await drag(page, await middleOf(page, '.slider-column .fader'), -60);
      expect(await pane()).toBe('sliders');
      expect(await tone()).toBeGreaterThan(before);
    });
  });

  describe('the foot of Arrange', { timeout: 120_000 }, () => {
    const BAR = 3840;
    /** A song with nine blocks: the bass in four, pads and drums in two, all keys silent. */
    const start = async (size: [number, number]) => {
      await home({ size });
      await page.openSlowSoul();
      for (const [track, bar] of [[1, 4], [1, 2], [1, 6], [2, 4], [3, 4]] as const) {
        const region = await page.evaluate<number>(`studio.view.project.tracks[${track}].regions.find((r) => r.start < ${bar * BAR} && r.start + r.len > ${bar * BAR}).id`);
        await dispatch(page, { type: 'splitRegion', region, at: bar * BAR });
      }
      await page.evaluate(`import('/src/ui/selection.ts').then((m) => { window.selection = m; m.setSelection({ view: 'arrange' }); })`);
      await page.until('document.querySelector(".track") && document.querySelector(".arrange-bar")');
      await page.rest();
    };
    const ids = (...places: [track: number, index: number][]) =>
      page.evaluate<number[]>(`${JSON.stringify(places)}.map(([track, index]) => studio.view.project.tracks[track].regions[index].id)`);
    const choose = (change: object) => page.evaluate(`selection.setSelection(${JSON.stringify(change)})`).then(page.rest);
    const chosen = () => page.evaluate<number[]>('selection.getSelection().regions');
    /** What can be pressed there, and what is wrong with it. */
    const foot = () => page.evaluate<{ names: string[]; faults: string[] }>(`(() => {
      const bar = document.querySelector('.arrange-bar');
      const area = bar.getBoundingClientRect();
      const all = [...bar.querySelectorAll('button')].filter(isThere);
      const name = (e) => e.ariaLabel ?? e.innerText.trim();
      const faults = bar.scrollWidth > bar.clientWidth ? ['it scrolls sideways'] : [];
      for (const e of all) {
        const { left, right, top, bottom, width, height } = e.getBoundingClientRect();
        if (width < 47.5 || height < 47.5) faults.push(name(e) + ' is ' + width + ' x ' + height);
        if (left < Math.max(0, area.left) || right > Math.min(innerWidth, area.right) || top < area.top || bottom > Math.min(innerHeight, area.bottom)) faults.push(name(e) + ' is cut off');
        if (!e.contains(document.elementFromPoint((left + right) / 2, (top + bottom) / 2))) faults.push(name(e) + ' is covered');
        const word = e.querySelector('span')?.getBoundingClientRect();
        // Nor does what is written beside them.
        for (const text of bar.querySelectorAll('.arrange-hint, .action-what :is(b, small), .panel-note, .paste-line, .action-line')) {
          // On a large screen it is the second line of that button.
          if (text.className === 'paste-line' && e.innerText.startsWith('Paste at')) continue;
          if (text.className === 'action-line' && e.nextElementSibling === text) continue;
          const range = document.createRange();
          range.selectNodeContents(text);
          const words = range.getBoundingClientRect();
          // Some of it is only read aloud.
          if (getComputedStyle(text).clipPath !== 'none') continue;
          if (words.width > 0 && Math.min(words.right, right) - Math.max(words.left, left) > 1 && Math.min(words.bottom, bottom) - Math.max(words.top, top) > 3) faults.push('"' + text.innerText + '" runs into ' + name(e));
        }
        for (const other of all) {
          const next = other === e ? null : other.querySelector('span')?.getBoundingClientRect();
          if (word && next && word.left < next.left && word.right > next.left - 2 && word.bottom > next.top && word.top < next.bottom) faults.push(name(e) + ' runs into ' + name(other));
        }
      }
      const line = bar.querySelector('.paste-line');
      if (line) {
        const { left, right } = line.getBoundingClientRect();
        if (left < area.left || right > area.right || [line, ...line.querySelectorAll('span')].some((e) => e.scrollWidth > e.clientWidth + 1)) faults.push('"' + line.innerText + '" is cut off');
      }
      if (document.documentElement.scrollWidth > innerWidth) faults.push('the page scrolls sideways');
      return { names: all.map(name), faults };
    })()`);
    /** Song and names as Create writes them: 52 bars, with the chorus at 13, 29 and 41 and the ending at 49. */
    const startFull = async (size: [number, number]) => {
      await start(size);
      await page.evaluate(`studio.create({ ...studio.understand('Slow soul in D minor').brief, length: 'full' })`);
      await page.until('document.querySelector(".section-row")');
      await page.rest();
    };
    const DUPLICATE = 'Duplicate. Moves the rest of the song later';
    const DELETE = 'Delete. Moves the rest of the song earlier';
    /** What can be read about them without a screen reader, as far as it is in sight and nothing lies over it. */
    const warning = () => page.evaluate<string>(`(() => {
      const bar = document.querySelector('.arrange-bar');
      const area = bar.getBoundingClientRect();
      const boxOf = (e) => {
        const range = document.createRange();
        range.selectNodeContents(e);
        const { left, right, top, bottom } = range.getBoundingClientRect();
        // The letters that dots stand for are not in the way.
        const isShort = getComputedStyle(e).textOverflow === 'ellipsis' || e.matches('.paste-line');
        return { left, right: isShort ? Math.min(right, e.getBoundingClientRect().right) : right, top, bottom };
      };
      const others = [...bar.querySelectorAll('.action-what b, .paste-line')].map(boxOf);
      return [...bar.querySelectorAll('.action-line, .action-warning small:last-child')].filter((e) => {
        const { left, right, top, bottom } = boxOf(e);
        const isCut = e.parentElement.matches('.action-warning') && getComputedStyle(e.parentElement).overflow === 'hidden';
        const [box, inner] = [isCut ? e.parentElement.getBoundingClientRect() : area, e.getBoundingClientRect()];
        const isIn = left >= box.left - 1 && right <= Math.min(innerWidth, box.right) + 1 && top >= box.top - 1 && bottom <= box.bottom + 1 && right <= inner.right + 1;
        return isIn && others.every((o) => o.right <= left || o.left >= right || o.bottom <= top + 3 || o.top >= bottom - 3);
      }).map((e) => e.innerText).join(', ');
    })()`);
    const pasteLine = () => page.evaluate<string>(`document.querySelector('.paste-line').textContent`);
    const sectionNow = () => page.evaluate<string | null>(`document.querySelector('.section-row [aria-pressed=true]')?.ariaLabel ?? null`);
    const layoutNow = () => page.evaluate<string>(`studio.view.sections.map(({ name, start }) => (name || '-') + ' ' + (start / ${BAR} + 1)).join(', ')`);

    it.each<[number, number]>([[320, 568], [360, 780], [390, 844], [667, 375], [844, 390], [820, 1180], [1024, 768], [1180, 720], [1536, 864]])(
      'shows every action, large enough and without scrolling, at %i x %i',
      async (width, height) => {
        await start([width, height]);
        const isPhone = width < 800 || height < 560;
        const adding = width < 600 ? ['Add'] : ['Track', 'Drummer', 'Section'];
        const always = width >= 1180 && !isPhone ? ['Track', 'Drummer'] : [];
        // Below 375 px it stands in More.
        const duplicate = width < 375 ? [] : ['Duplicate'];
        const zoom = isPhone ? ['Zoom out', 'Zoom in'] : [];
        expect(await foot()).toEqual({ names: [...adding, 'Select', ...zoom], faults: [] });
        await page.press('Select');
        expect(await foot(), 'with Select on').toEqual({ names: [...adding, 'Select', ...zoom], faults: [] });
        await page.press('Select');
        const [one, two] = await ids([1, 1], [2, 0]);
        await choose({ region: one });
        expect(await foot()).toEqual({ names: [...always, 'Edit', 'Copy', ...duplicate, 'Select', 'More', 'Delete'], faults: [] });
        expect(await page.text('.action-what')).toBe('Bass Bars 3 to 4');
        const [selectAt] = await boxOf(page, '.arrange-bar .action[aria-pressed]');
        await choose({ regions: [one, two] });
        expect(await foot()).toEqual({ names: [...always, 'Copy', ...duplicate, 'Select', 'More', 'Delete'], faults: [] });
        expect(await page.text('.action-what')).toBe('2 blocks Bars 1 to 4');
        expect((await boxOf(page, '.arrange-bar .action[aria-pressed]'))[0]).toBe(selectAt);

        // With something to paste, as far on as the longest words go.
        await page.press('Copy');
        await dispatch(page, { type: 'seek', tick: 128 * BAR });
        await page.until(`document.querySelector('[aria-label="Paste at bar 129"]')`);
        const paste = 'Paste at bar 129';
        expect(await foot()).toEqual({ names: [...always, 'Copy', paste, ...duplicate, 'Select', 'More', 'Delete'], faults: [] });
        expect(await pasteLine()).toBe(`${width >= 1180 && !isPhone ? '' : `${paste}: `}2 blocks, replace what is there`);
        await choose({ regions: [] });
        expect(await foot()).toEqual({ names: [...adding, paste, 'Select', ...zoom], faults: [] });
        await dispatch(page, { type: 'addSection', at: 0, name: 'Chorus' });
        await choose({ section: await page.evaluate('studio.view.sections[0].id') });
        expect(await foot(), 'a section').toEqual({
          names: [...always, 'Rename', 'Copy', paste, ...duplicate.map(() => DUPLICATE), 'Select', 'More', DELETE], faults: [],
        });
        const said = width >= 1180 && !isPhone ? 'makes room, closes the gap' : width < 375 ? 'Delete moves the rest' : 'Duplicate and Delete move the rest';
        expect(await warning()).toBe(said);
        await page.press('Copy');
        expect(await pasteLine()).toContain('Chorus, moves the rest later');
        expect((await foot()).faults).toEqual([]);
        const [left, top, right, bottom] = await boxOf(page, '.section-row button');
        expect([right - left >= 48, bottom - top >= 48]).toEqual([true, true]);

        await choose({ region: one });
        await page.press('More');
        const items = await page.evaluate<string[]>(`[...document.querySelectorAll('.menu b')].map((e) => e.innerText)`);
        expect(items).toEqual([...(width < 375 ? ['Duplicate'] : []), 'Cut', 'Split at playhead', 'Tidy timing', 'Transpose', 'Mute']);
        await page.press('Tidy timing');
        expect((await foot()).faults, 'Tidy timing').toEqual([]);
        await page.press('Cancel');
        await page.press('More');
        await page.press('Transpose');
        expect((await foot()).faults, 'Transpose').toEqual([]);
        await page.press('Done');
        await page.press('Edit');
        await page.until('document.querySelector(".editor .arrange-bar")');
        expect((await foot()).faults, 'the note editor').toEqual([]);
        // The names of the sections make room for the notes.
        expect(await page.has('.section-row')).toBe(false);
      },
    );

    it.each<[number, number]>([[820, 1180], [1180, 720], [1536, 864]])('has room for all of it beside Roadie at %i x %i', async (width, height) => {
      await startFull([width, height]);
      await page.key('s');
      await page.until('document.querySelector(".roadie-talk")');
      await page.tap('.section-row button:nth-child(3)');
      await page.press('Copy');
      expect((await foot()).faults).toEqual([]);
      expect((await foot()).names).toEqual(expect.arrayContaining(['Rename', 'Copy', 'Paste at bar 13', DUPLICATE, 'Select', 'More', DELETE]));
      expect(await warning()).toBe('Duplicate and Delete move the rest');
    });

    it.each<[number, number]>([[375, 667], [667, 375], [844, 390], [820, 1180], [1180, 720]])('says before the tap that a section moves the rest of the song, at %i x %i', async (width, height) => {
      await startFull([width, height]);
      const said = width >= 1180 ? 'makes room, closes the gap' : 'Duplicate and Delete move the rest';
      await page.tap('.section-row button:nth-child(3)');
      expect(await warning(), 'before anything was copied').toBe(said);
      expect((await foot()).faults).toEqual([]);
      const section = await page.evaluate<number>('studio.view.sections[2].id');
      await dispatch(page, { type: 'renameSection', section, name: 'The part where everybody sings along as loudly as they can' });
      await page.press('Copy');
      expect(await warning(), 'with a long name').toBe(said);
      const [block] = await ids([0, 0]);
      await choose({ region: block });
      expect(await warning(), 'a block').toBe('');
    });

    it.each<[string, [number, number]]>([['a finger', [390, 844]], ['a mouse', SMALL]])('goes to a section that is selected already with %s, and lets go of it only there', async (how, size) => {
      await startFull(size);
      const tap = async (nth: number) => {
        const selector = `.section-row button:nth-child(${nth})`;
        if (how === 'a mouse') return page.tap(selector);
        await page.fingers('touchStart', [await middleOf(page, selector)]);
        await page.fingers('touchEnd', []);
        await page.rest();
      };
      // Two taps in quick succession are a double click.
      const pause = () => page.evaluate('new Promise((done) => setTimeout(done, 600))');
      await tap(3);
      await page.until(`studio.status.tick === ${12 * BAR}`);
      // What Duplicate has made is selected, and the playhead is still at the first one.
      await page.press('Duplicate');
      expect(await sectionNow()).toBe('Chorus, bars 21 to 28');
      expect(await page.evaluate('studio.status.tick')).toBe(12 * BAR);
      await tap(4);
      expect(await sectionNow()).toBe('Chorus, bars 21 to 28');
      await page.until(`studio.status.tick === ${20 * BAR}`);
      await pause();
      await tap(4);
      expect(await sectionNow()).toBeNull();
      expect(await page.evaluate('studio.status.tick')).toBe(20 * BAR);
    });

    it('selects a section with a double click as with one', async () => {
      await startFull(SMALL);
      const [x, y] = await middleOf(page, '.section-row button:nth-child(3)');
      for (const clickCount of [1, 2]) {
        for (const type of ['mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount });
        await page.until(`studio.status.tick === ${12 * BAR}`);
      }
      await page.rest();
      expect(await sectionNow()).toBe('Chorus, bars 13 to 20');
    });

    it('has its keys right after a click on the word Arrange', async () => {
      await start(SMALL);
      const [one] = await ids([1, 1]);
      await choose({ region: one });
      await showView(page, 'mix');
      await showView(page, 'arrange');
      const word = '.second-row [data-value=arrange]';
      expect(await page.evaluate(`document.activeElement.matches('${word}')`)).toBe(true);
      await page.key('c', 'ctrl');
      expect(await page.evaluate('studio.view.clip?.regions')).toBe(1);
      await page.key('a', 'ctrl');
      expect((await chosen()).length).toBe(8);
      await page.key('Escape');
      await page.key('ArrowDown');
      await page.key('ArrowRight');
      expect((await chosen()).length).toBe(1);
      await page.key('Delete');
      expect(await page.evaluate('studio.view.project.tracks.flatMap(({ regions }) => regions).length')).toBe(7);
      await page.key('m');
      expect(await page.has('.section-panel')).toBe(true);
      await page.key('Escape');
      // Reached with the Tab key, the arrows and Enter belong to the words.
      const block = await ids([1, 0]);
      await choose({ regions: block });
      const before = await page.evaluate<string>('JSON.stringify(studio.view.project)');
      await page.key('Tab');
      await page.evaluate(`document.querySelector('${word}').focus()`);
      await page.key('ArrowRight');
      await page.key('Enter');
      expect(await page.evaluate('selection.getSelection().view')).toBe('mix');
      expect(await page.evaluate<string>('JSON.stringify(studio.view.project)')).toBe(before);
    });

    it('leaves Ctrl + C to words that are marked, until the timeline is touched again', async () => {
      await start(SMALL);
      const [one, two] = await ids([1, 1], [1, 2]);
      await choose({ region: one });
      // As in an answer of Roadie, which stands beside the view.
      await page.evaluate(`(() => {
        const words = document.body.appendChild(document.createElement('p'));
        words.id = 'answer';
        words.style.cssText = 'position: fixed; top: 0; user-select: text';
        words.textContent = 'An answer';
        window.addEventListener('keydown', (event) => (window.wasTaken = event.defaultPrevented));
      })()`);
      const mark = () => page.evaluate<string>(`getSelection().selectAllChildren(document.querySelector('#answer')), String(getSelection())`);
      const press = async (key: string) => {
        await page.key(key, 'ctrl');
        return page.evaluate<[boolean, number | null]>('[wasTaken, studio.view.clip?.regions ?? null]');
      };
      const before = await page.evaluate<string>('JSON.stringify(studio.view.project)');
      expect(await mark()).toBe('An answer');
      expect(await press('c')).toEqual([false, null]);
      expect(await press('x')).toEqual([false, null]);
      expect(await page.evaluate<string>('JSON.stringify(studio.view.project)')).toBe(before);
      // A click on a block unmarks them, and so does a key that means something here.
      const [left, top] = await boxOf(page, '.lanes');
      await page.click(left + 40, top + 76 + 40);
      expect(await page.evaluate('String(getSelection())')).toBe('');
      await choose({ regions: [one, two] });
      await mark();
      await page.key('ArrowRight');
      expect(await press('c')).toEqual([true, 2]);
    });

    it.each<[string, [number, number]]>([['wide', SMALL], ['narrow', [390, 844]]])('keeps the place of the keyboard when the line changes, in a %s view', async (_, size) => {
      await startFull(size);
      const isWide = size === SMALL;
      const focus = () => page.evaluate<string>(`(() => { const e = document.activeElement; return e === document.body ? 'lost' : e.ariaLabel ?? e.innerText.trim(); })()`);
      const press = async (words: string, where = '.arrange-bar') => {
        await page.evaluate(`[...document.querySelectorAll('${where} button')].find((e) => isThere(e) && [e.ariaLabel, e.querySelector('b')?.innerText, e.innerText.trim()].includes(${JSON.stringify(words)})).focus()`);
        await page.key('Enter');
      };
      await page.key('Tab');
      await press('Chorus, bars 13 to 20', '.section-row');
      await press('Copy');
      expect(await focus()).toBe('Copy');
      await press(DELETE);
      expect(await page.text('.arrange-said')).toBe('Nothing selected');
      // On a phone something else can be done at that place.
      expect(await focus()).toBe(isWide ? 'Select' : 'Zoom in');
      await press('Paste at bar 13');
      expect(await page.text('.arrange-said')).toBe('Section Chorus, bars 13 to 20');
      expect(await focus()).toBe('Paste at bar 13');
      await press(DUPLICATE);
      expect(await focus()).toBe(DUPLICATE);
      await press('More');
      await press('Cut', '.menu');
      expect(await focus()).toBe(isWide ? 'Select' : 'Zoom out');

      await dispatch(page, { type: 'seek', tick: 14 * BAR });
      if (!isWide) {
        await press('Add');
        await press('Section', '.menu');
      } else await press('Section');
      expect(await page.text('.section-panel h3')).toBe('New section at bar 15');
      await press('Bridge', '.section-panel');
      expect(await page.text('.arrange-said')).toBe('Section Bridge, bars 15 to 20');
      expect(await focus()).toBe('Rename');
      // What a finger or the mouse has left stays left.
      const [left, top, right] = await boxOf(page, '.lanes');
      await page.click(right - 8, top + 76 + 40);
      expect(left).toBeLessThan(right);
      expect(await focus()).toBe('lost');
    });

    const WAYS: [how: string, size: [number, number], drums: string][] = [
      ['a finger', [390, 844], 'as they are'], ['a mouse', SMALL, 'as they are'],
      ['a finger', [390, 844], 'in one block through the whole song'], ['a mouse', SMALL, 'in one block through the whole song'],
    ];
    it.each(WAYS)('repeats a chorus before the ending with %s at %j, with the drums %s', async (how, size, drums) => {
      await startFull(size);
      if (drums !== 'as they are') {
        await page.evaluate(`(() => {
          const track = studio.view.project.tracks.find(({ patch }) => patch.category === 'drums');
          const [first, ...others] = track.regions;
          for (const { id } of others) studio.dispatch({ type: 'deleteRegion', region: id });
          studio.dispatch({ type: 'moveRegion', region: first.id, toTrack: track.id, start: 0 });
          studio.dispatch({ type: 'resizeRegion', region: first.id, len: ${52 * BAR} });
          studio.dispatch({ type: 'endGesture' });
        })()`);
      }
      const press = async (selector: string) => {
        if (how === 'a mouse') return page.tap(selector);
        await page.fingers('touchStart', [await middleOf(page, selector)]);
        await page.fingers('touchEnd', []);
        await page.rest();
      };
      const button = (label: string) => `.arrange-bar .action[aria-label="${label}"]`;
      /** All notes that are heard in some bars, track by track. A first beat can come a hair early. */
      const heard = (from: number, to: number) => page.evaluate<string[][]>(`studio.view.project.tracks.map(({ regions }) => regions.flatMap((r) => {
        const notes = [];
        for (let at = 0; at < r.len; at += r.contentLen) {
          for (const n of r.notes) if (n.start < r.contentLen && at + n.start < r.len) notes.push([r.start + at + n.start - ${(from - 1) * BAR}, n.key + r.transpose, n.vel]);
        }
        return notes;
      }).filter(([at]) => at >= -120 && at < ${(to - from + 1) * BAR - 120}).map((n) => n.join(' ')).sort())`);
      const song = () => page.evaluate<string>('JSON.stringify(studio.view.project)');
      const [before, chorus, rest, ending] = [await song(), await heard(13, 20), await heard(1, 48), await heard(49, 52)];
      expect(chorus.every((notes) => notes.length > 0)).toBe(true);

      await press('.section-row button:nth-child(3)');
      expect(await sectionNow()).toBe('Chorus, bars 13 to 20');
      await page.until(`studio.status.tick === ${12 * BAR}`);
      await press('.arrange-bar .action:nth-of-type(2)');
      expect(await page.text('.arrange-said:nth-of-type(2)')).toBe('Copied: Chorus');
      expect(await song()).toBe(before);
      // It is the last one of the row, beyond the edge of a phone.
      await page.evaluate(`document.querySelector('.section-row').scrollLeft = 9999`);
      await press('.section-row button:last-child');
      await page.until(`document.querySelector('${button('Paste at bar 49')}')`);
      expect(await pasteLine()).toContain('Chorus, moves the rest later');
      await press(button('Paste at bar 49'));

      expect(await layoutNow()).toBe('Intro 1, Verse 5, Chorus 13, Verse 21, Chorus 29, Break 37, Chorus 41, Chorus 49, Ending 57');
      expect(await sectionNow()).toBe('Chorus, bars 49 to 56');
      expect(await heard(49, 56)).toEqual(chorus);
      expect(await heard(1, 48)).toEqual(rest);
      expect(await heard(57, 60)).toEqual(ending);
      await press('[aria-label^="Undo"]');
      expect(await song()).toBe(before);
      expect(await sectionNow()).toBeNull();
    });

    it('copies, cuts, pastes and names sections with the keyboard alone', async () => {
      await startFull(SMALL);
      const count = () => page.evaluate<number>('studio.view.project.tracks.flatMap(({ regions }) => regions).length');
      const blocks = await count();
      const said = () => page.text('.arrange-said');
      const focus = (nth: number) => page.evaluate(`document.querySelector('.section-row button:nth-child(${nth})').focus()`);
      await page.key('Tab');
      await focus(3);
      await page.key('Enter');
      expect(await said()).toBe('Section Chorus, bars 13 to 20');
      // These two are for blocks. A section goes only with its button.
      await page.key('Delete');
      await page.key('Backspace');
      expect(await count()).toBe(blocks);
      await page.key('c', 'ctrl');
      await focus(8);
      await page.key('Enter');
      await page.until(`studio.status.tick === ${48 * BAR}`);
      await page.key('v', 'ctrl');
      expect(await said()).toBe('Section Chorus, bars 49 to 56');
      await page.key('d', 'ctrl');
      expect(await said()).toBe('Section Chorus, bars 57 to 64');
      await page.key('x', 'ctrl');
      expect(await said()).toBe('Nothing selected');
      expect(await layoutNow()).toMatch(/Chorus 49, Ending 57$/);

      // Blocks: the bass of the verse once more behind the song.
      await page.key('ArrowDown');
      await page.key('ArrowRight');
      expect(await said()).toMatch(/, bars \d+ to \d+, on /);
      const before = await count();
      await page.key('c', 'ctrl');
      await dispatch(page, { type: 'seek', tick: 70 * BAR });
      await page.key('v', 'ctrl');
      expect(await count()).toBe(before + 1);
      expect(await said()).toContain('bars 71 to ');
      await page.key('Delete');
      expect(await count()).toBe(before);
      await page.key('z', 'ctrl');
      await page.key('z', 'ctrl');
      expect(await count()).toBe(before);

      // A name of one's own for a new section, and then that is what M is about.
      await dispatch(page, { type: 'seek', tick: 9 * BAR });
      await page.key('m');
      expect(await page.text('.section-panel h3')).toBe('New section at bar 10');
      await page.evaluate(`document.querySelector('.section-panel input').focus()`);
      await page.type('My bridge');
      await page.key('Enter');
      expect(await page.has('.section-panel')).toBe(false);
      expect(await said()).toBe('Section My bridge, bars 10 to 12');
      await page.key('m');
      expect(await page.text('.section-panel h3')).toBe('Rename section');
      expect(await page.evaluate(`document.querySelector('.section-panel input').value`)).toBe('My bridge');
      await page.key('Escape');
      expect(await page.has('.section-panel')).toBe(false);
      await page.key('Escape');
      expect(await said()).toBe('Nothing selected');
    });

    it('keeps the keys of the note editor to itself', async () => {
      await start(SMALL);
      const [one] = await ids([1, 1]);
      await choose({ region: one, editor: one });
      await page.until('document.querySelector(".editor .arrange-bar")');
      const song = () => page.evaluate<string>('JSON.stringify([studio.view.project, studio.view.clip])');
      const before = await song();
      for (const key of ['c', 'x', 'v']) await page.key(key, 'ctrl');
      await page.key('m');
      expect(await song()).toBe(before);
      expect(await page.has('.section-panel')).toBe(false);
    });

    it.each<[number, number]>([[320, 568], [390, 844], [844, 390], [820, 1180], [1180, 720]])('has panels for sections that fit at %i x %i', async (width, height) => {
      await startFull([width, height]);
      const faults = () => page.evaluate<string[]>(`(() => {
        const panel = document.querySelector('.section-panel');
        const box = panel.getBoundingClientRect();
        const found = [];
        if (box.left < 0 || box.top < 0 || box.right > innerWidth || box.bottom > innerHeight) found.push('it is cut off');
        if (panel.scrollWidth > panel.clientWidth + 1 || panel.scrollHeight > panel.clientHeight + 1) found.push('it scrolls');
        for (const e of panel.querySelectorAll('button, input')) {
          const { width, height } = e.getBoundingClientRect();
          if (width < 47.5 || height < 47.5) found.push((e.ariaLabel ?? e.innerText) + ' is ' + width + ' x ' + height);
        }
        return found;
      })()`);
      const open = async () => {
        if (width >= 600) return page.press('Section');
        await page.press('Add');
        await page.press('Section');
      };
      await dispatch(page, { type: 'seek', tick: 14 * BAR });
      await open();
      expect(await page.text('.section-panel h3')).toBe('New section at bar 15');
      expect(await faults()).toEqual([]);
      await page.press('Bridge');
      expect(await sectionNow()).toBe('Bridge, bars 15 to 20');
      await page.press('Rename');
      expect(await faults()).toEqual([]);
      await page.press('Starts at bar: more');
      await page.tap('.section-names button:nth-child(5)');
      expect(await sectionNow()).toBe('Break, bars 16 to 20');
      await page.press('Done');
      expect(await page.has('.section-panel')).toBe(false);
      await page.press('Rename');
      await page.tap('.section-end .row');
      expect(await sectionNow()).toBeNull();
      expect(await layoutNow()).toMatch(/^Intro 1, Verse 5, Chorus 13, Verse 21/);
      await open();
      expect(await page.text('.section-deed')).toBe('Section ends here Chorus stops before bar 15');
      await page.tap('.section-deed');
      expect(await layoutNow()).toMatch(/^Intro 1, Verse 5, Chorus 13, - 15, Verse 21/);
    });

    it.each<[number, number]>([[412, 480], [390, 420], [568, 320], [844, 390]])('has panels for sections in which nothing is cut off sideways in a low window, at %i x %i', async (width, height) => {
      await startFull([width, height]);
      const cut = () => page.evaluate<string[]>(`(() => {
        const panel = document.querySelector('.section-panel');
        const edge = Math.min(innerWidth, panel.getBoundingClientRect().right);
        const outside = [...panel.querySelectorAll('button, input')].filter((e) => e.getBoundingClientRect().right > edge);
        return [...(panel.scrollWidth > panel.clientWidth ? ['it scrolls sideways'] : []), ...outside.map((e) => e.ariaLabel ?? e.innerText)];
      })()`);
      await dispatch(page, { type: 'seek', tick: 14 * BAR });
      await page.key('m');
      expect(await page.text('.section-panel h3')).toBe('New section at bar 15');
      expect(await cut()).toEqual([]);
      await page.press('Bridge');
      await page.press('Rename');
      expect(await cut()).toEqual([]);
    });

    it.each<[number, number]>([[320, 568], [390, 844], [820, 1180], [1180, 720]])('shortens a long name, and never what Paste will do, at %i x %i', async (width, height) => {
      await startFull([width, height]);
      const section = await page.evaluate<number>('studio.view.sections[2].id');
      await dispatch(page, { type: 'renameSection', section, name: 'The part where everybody sings along as loudly as they can' });
      await page.tap('.section-row button:nth-child(3)');
      await page.press('Copy');
      await page.until(`studio.status.tick === ${12 * BAR}`);
      const ends = await page.evaluate<[string, number, number][]>(`(() => {
        const last = (e) => {
          const range = document.createRange();
          range.selectNodeContents(e);
          return range.getBoundingClientRect().right;
        };
        const line = document.querySelector('.paste-line');
        const bars = document.querySelector('.action-what small');
        const next = document.querySelector('.arrange-bar .action').getBoundingClientRect();
        const isBelow = next.top >= bars.getBoundingClientRect().bottom;
        return [
          ['what Paste does', last(line.querySelector('span').lastChild), line.getBoundingClientRect().right],
          ['the bars', last(bars), isBelow ? innerWidth : next.left],
        ];
      })()`);
      for (const [what, right, room] of ends) expect(right, what).toBeLessThanOrEqual(room + 1);
      expect(await page.evaluate(`document.querySelector('.section-row [aria-pressed=true]').clientWidth`)).toBeLessThan(260);
      // Those about words count the letters that are left out as well.
      expect((await foot()).faults.filter((fault) => !fault.startsWith('"'))).toEqual([]);
    });

    it('gives the names of the sections the width of a phone, where they scroll and no pedal is changed', async () => {
      await startFull([390, 844]);
      const [left, top, right, bottom] = await boxOf(page, '.section-row');
      expect([right - left > 360, bottom - top]).toEqual([true, 48]);
      expect(await page.evaluate(`[...document.querySelectorAll('.section-row span')].every(isWhole)`)).toBe(true);
      const scrolled = () => page.evaluate<number>(`document.querySelector('.section-row').scrollLeft`);
      expect(await scrolled()).toBe(0);
      const y = (top + bottom) / 2;
      await page.fingers('touchStart', [[340, y]]);
      for (let x = 320; x >= 80; x -= 20) {
        await page.fingers('touchMove', [[x, y]]);
        await page.evaluate('new Promise((done) => requestAnimationFrame(done))');
      }
      await page.fingers('touchEnd', []);
      await page.rest();
      expect(await scrolled()).toBeGreaterThan(50);
      expect(await page.evaluate('document.querySelector(".mobile-nav [aria-checked=true]").dataset.value')).toBe('arrange');
      // The strip with the neck pays for them. Without them, and on a longer phone, it is there.
      expect(await page.has('.neck-strip')).toBe(false);
      await page.size(430, 932);
      expect(await page.has('.neck-strip')).toBe(true);
      await page.size(390, 844);
      await page.openSlowSoul();
      expect([await page.has('.section-row'), await page.has('.neck-strip')]).toEqual([false, true]);
    });

    it('selects a section while recording, but leaves the playhead and the song where they are', async () => {
      await startFull(SMALL);
      await dispatch(page, { type: 'setMetronome', metronome: { ...(await page.evaluate<object>('studio.view.project.metronome')), countInBars: 0 } });
      await dispatch(page, { type: 'toggleRecord' });
      await page.until('studio.status.state === "recording"');
      const sections = await layoutNow();
      await page.tap('.section-row button:last-child');
      expect(await sectionNow()).toBe('Ending, bars 49 to 52');
      expect(await page.evaluate('[studio.status.state, studio.view.notice]')).toEqual(['recording', null]);
      expect(await page.evaluate<number>('studio.status.tick')).toBeLessThan(8 * BAR);
      await page.press('Duplicate');
      expect(await page.evaluate('studio.view.notice')).toBe('Finish recording first. This moves the rest of the song.');
      expect(await layoutNow()).toBe(sections);
      await dispatch(page, { type: 'toggleRecord' });
      await page.until('studio.status.state !== "recording"');
    });

    it.each<[number, number]>([[390, 844], [844, 390], [820, 1180], [1180, 720]])('has every track header beside its lane at %i x %i', async (width, height) => {
      await start([width, height]);
      const [, lanes] = await boxOf(page, '.lanes');
      const [, header] = await boxOf(page, '.track');
      // The cycle and the bar numbers, see TOP_H.
      expect(header - lanes).toBeCloseTo(76, 0);
    });

    it('selects by finger: Select, taps, a box and two fingers', async () => {
      await start([390, 844]);
      const [left, top, right] = await boxOf(page, '.lanes');
      const row = await page.evaluate<number>('document.querySelector(".track").getBoundingClientRect().height');
      // "Fit" puts the eight bars and some air into the width.
      const px = (await page.evaluate<number>('document.querySelector(".lanes").clientWidth') - 28) / 10.7;
      expect(left + 28 + 8 * px).toBeLessThan(right);
      const at = (bar: number, track: number): [number, number] => [left + 28 + bar * px, top + 76 + (track + 0.6) * row];
      const tap = async (spot: [number, number]) => {
        await page.fingers('touchStart', [spot]);
        await page.fingers('touchEnd', []);
        await page.rest();
      };
      const [first, second, pad, otherPad] = await ids([1, 0], [1, 1], [2, 0], [2, 1]);
      await tap(at(1, 1));
      expect(await chosen()).toEqual([first]);
      await page.press('Select');
      expect(await page.evaluate('document.querySelector(".action[aria-pressed=true]").innerText.trim()')).toBe('Select');
      await tap(at(1, 2));
      await tap(at(1, 1));
      expect(await chosen()).toEqual([pad]);
      const [a, b] = [at(3, 0), at(5, 2)];
      await page.fingers('touchStart', [a]);
      for (let i = 1; i <= 6; i++) await page.fingers('touchMove', [[a[0] + ((b[0] - a[0]) * i) / 6, a[1] + ((b[1] - a[1]) * i) / 6]]);
      await page.fingers('touchEnd', []);
      await page.rest();
      expect(new Set(await chosen())).toEqual(new Set([pad, second, otherPad, ...(await ids([1, 2]))]));
      const before = await chosen();
      const line = () => page.evaluate<string>('document.querySelector(".playhead").style.translate');
      const stood = await line();
      await page.fingers('touchStart', [a]);
      await page.fingers('touchStart', [a, b]);
      for (let i = 1; i <= 6; i++) await page.fingers('touchMove', [[a[0] - 5 * i, a[1]], [b[0] + 5 * i, b[1]]]);
      await page.fingers('touchEnd', []);
      await page.rest();
      expect(await line()).not.toBe(stood);
      expect(await chosen()).toEqual(before);
      await page.press('Select');
      expect(await page.has('.action[aria-pressed=true]')).toBe(false);
    });

    it('works with the keyboard alone, and says what is selected', async () => {
      await start(SMALL);
      const said = () => page.text('.arrange-said');
      expect(await said()).toBe('Nothing selected');
      // The keys have no blocks; the bass below them has.
      await page.key('ArrowRight');
      expect(await chosen()).toEqual([]);
      await page.key('ArrowDown');
      const bass = await ids([1, 0], [1, 1], [1, 2]);
      await page.key('ArrowRight');
      expect(await chosen()).toEqual([bass[0]]);
      expect(await said()).toBe('Bass, bars 1 to 2, on Molasses Bass');
      // Let go and on to the next one.
      await page.key('Escape');
      await page.key('ArrowRight');
      expect(await chosen()).toEqual([bass[1]]);
      await page.key('ArrowRight', 'shift');
      expect(await chosen()).toEqual([bass[1], bass[2]]);
      expect(await said()).toBe('2 blocks, bars 3 to 6');
      await page.key('ArrowDown', 'shift');
      expect((await chosen()).length).toBe(3);
      await page.key('a', 'ctrl');
      expect((await chosen()).length).toBe(8);
      await page.key('Escape');
      expect(await said()).toBe('Nothing selected');

      await choose({ region: bass[1] });
      await page.key('Enter');
      expect(await page.has('.editor')).toBe(true);
      await page.key('Escape');
      expect(await page.has('.editor')).toBe(false);
      expect(await chosen()).toEqual([bass[1]]);
      // Enter presses a button that was reached with the Tab key, and then it is not for the block.
      await page.key('Tab');
      await page.evaluate(`[...document.querySelectorAll('.arrange-bar button')].find((e) => e.innerText.trim() === 'More').focus()`);
      await page.key('Enter');
      expect(await page.has('.menu')).toBe(true);
      expect(await page.has('.editor')).toBe(false);
    });

    // On a phone guests have a page of their own, without Arrange.
    it.each<[string, [number, number]]>([['tablet', [820, 1180]], ['small', SMALL]])('shows a guest what they had, and no Select, on a %s screen', async (_, size) => {
      const host = new PretendHost();
      host.do({ type: 'addRegion', track: host.me.track!, start: 0, len: BAR });
      await guest({ size, host });
      await page.evaluate(`import('/src/ui/selection.ts').then((m) => { window.selection = m; m.setSelection({ view: 'arrange' }); })`);
      await page.until('document.querySelector(".arrange-bar")');
      await page.rest();
      expect((await foot()).names).not.toContain('Select');
      const own = await page.evaluate<number>('studio.view.project.tracks.find(({ id }) => id === studio.jam.me.track).regions[0].id');
      await choose({ region: own });
      expect(await foot()).toEqual({ names: ['Edit', 'Duplicate', 'More', 'Delete'], faults: [] });
      await page.key('a', 'ctrl');
      expect(await chosen()).toEqual([own]);
    });
  });

  describe('a guest on the "Same Wi-Fi" link', { timeout: 120_000 }, () => {
    it('is not told to wait for recordings that nobody fetches', async () => {
      const host = new PretendHost();
      const recorded = host.session.catalog().patches.find(({ layers }) => layers[0]!.voice.type === 'sampled')!;
      host.do({ type: 'setPreset', track: host.me.track!, preset: recorded.id });
      await guest({ plain: true, host });
      expect(await page.text('.sound-title h1')).toBe(recorded.name);
      expect(await page.evaluate('[studio.jam.sound, studio.audio.state]')).toEqual(['atTheHost', 'running']);
      expect(await page.has('.sound-loading')).toBe(false);
    });
    it('is offered nothing that cannot work there', async () => {
      await guest({ plain: true });
      expect(await page.evaluate('isSecureContext')).toBe(false);
      for (const nothing of ['.tuner-button', '.guitar-button', '.master', '.toggles .button']) expect(await page.has(nothing), nothing).toBe(false);
      await page.key('t');
      expect(await page.evaluate('studio.view.tuner')).toBe(false);
      expect(await page.text('.guitar-state')).toBe('No MIDI on this page. Tap below to play.');
      await showBoard(page);
      expect(await page.text('[data-unit=instrument]')).not.toMatch(/Hear it/);
      await showView(page, 'mix');
      await page.until('isThere(document.querySelector(".strip:not(.main)"))');
      expect(await page.has('.strip.main')).toBe(false);
    });
    it('has all of it on a secure page', async () => {
      await guest();
      for (const something of ['.tuner-button', '.master', '.toggles .button']) expect(await page.has(something), something).toBe(true);
    });
    it.each(SIZES)('can leave while a notice is there, in a %s window', async (_, size) => {
      await guest({ plain: true, size });
      expect(await page.text('.notice')).toBe("You will hear yourself through Mira's speakers.");
      expect(await page.evaluate('overlap(".notice", ".leave-button")')).toBe(false);
      await page.tap('.leave-button');
      expect(await page.has('.leave-question')).toBe(true);
    });
  });
});
