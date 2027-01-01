#!/usr/bin/env node
/**
 * Takes the pictures of the guide again, without a guitar and without a sound:
 *
 *   node site/tools/pictures.mjs               all of them
 *   node site/tools/pictures.mjs tuner mix     only these
 *   node site/tools/pictures.mjs --list        what there is
 *     --app <program>                          the desktop app, if it is not in target/release
 *
 * Most come from the browser version. They need `npm ci` and `npm run wasm` in apps/web once, and Chrome, Edge or
 * Chromium. The page runs in development mode, with the pretend guitar (?guitar=) and the pretend language model
 * (?ai=), so nothing leaves this computer.
 *
 * What only the desktop app has comes from there: `cargo build --release -p roadie` first. It draws made-up people
 * and inputs into a window that is not shown, and opens no session, no sound device and no microphone.
 *
 * The pictures are 1536 x 864 points at 1.25, as on a laptop. Those that end in "-phone" are for the front page on a
 * phone: 390 x 844 at 2, with a finger. Write the alt text for what is on them.
 */
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { openBrowser } from './browser.mjs';

const web = fileURLToPath(new URL('../../apps/web', import.meta.url));
const out = fileURLToPath(new URL('../pictures', import.meta.url));
const root = fileURLToPath(new URL('../..', import.meta.url));
/** Points across and down, and pixels to a point. */
const [WIDE, HIGH, SCALE] = [1536, 864, 1.25];
const PHONE = [390, 844, 2];
const QUALITY = 84;

const wait = (ms) => new Promise((done) => setTimeout(done, ms));

/** What the pictures need to do in the app. Buttons are found by what they say. */
function hands(page) {
  /** Parts of the app are fetched when somebody first opens them, so what a picture needs may take a while to be there. */
  const once = async (look, ...args) => {
    for (let i = 0; ; i++) {
      try {
        return await page.run(look, ...args);
      } catch (error) {
        if (i === 100) throw error;
      }
      await wait(100);
    }
  };
  const find = (name, choice = '') =>
    once(
      (name, choice) => {
        const said = (e) => (e.getAttribute('aria-label') ?? e.title ?? '').trim() || e.textContent.trim();
        const all = choice
          ? [...document.querySelectorAll(`[role="radiogroup"][aria-label="${choice}"] [role="radio"]`)]
          : [...document.querySelectorAll('button, [role="tab"], [role="radio"], [role="menuitem"], [role="menuitemradio"], label, summary')];
        const seen = all.filter((e) => e.getClientRects().length);
        const text = (e) => [said(e), e.textContent.trim(), e.innerText?.split('\n')[0].trim()];
        const hit = seen.find((e) => text(e).includes(name)) ?? seen.find((e) => text(e).some((t) => t?.startsWith(name)));
        if (!hit) throw new Error(`There is no button "${name}". There are: ${seen.map(said).join(', ')}`);
        hit.scrollIntoView({ block: 'nearest' });
        const box = hit.getBoundingClientRect();
        return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
      },
      name,
      choice,
    );
  const mouse = (type, at) => page.send('Input.dispatchMouseEvent', { type, ...at, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1 });
  const press = async (at, ms = 40) => {
    await mouse('mousePressed', at);
    await wait(ms);
    await mouse('mouseReleased', at);
    await wait(350);
  };
  return {
    page,
    wait,
    tap: async (name) => press(await find(name)),
    /** A word of a choice, where several choices have the same words. */
    choose: async (choice, word) => press(await find(word, choice)),
    hold: async (name) => press(await find(name), 900),
    at: (x, y) => press({ x, y }),
    write: async (field, text) => {
      await once((field) => document.querySelector(field).focus(), field);
      await page.send('Input.insertText', { text });
      await wait(200);
    },
    /** Frets from the low E up, null for a quiet string. */
    strum: (frets, ms = 20000, velocity = 92) => page.run((f, v, ms) => window.guitar.strum(f, v, ms), frets, velocity, ms),
    pluck: (string, fret, ms = 600, velocity = 90) => page.run((s, f, v, ms) => window.guitar.pluck(s, f, v, ms), string, fret, velocity, ms),
    /** Until all recordings that were asked for are here, because until then lines say that they are loading. */
    sounds: async () => {
      const loading = () => page.run(() => [...window.studio.instruments.values()].some(({ state }) => state === 'loading'));
      for (let i = 0; i < 200 && (await loading()); i++) await wait(100);
      await wait(400);
    },
    bend: (string, semitones) => page.run((s, b) => window.guitar.bend(s, b), string, semitones),
  };
}

/** A song as if somebody had played it: chords and a lead by the guitar over the Slow soul template. */
const song = (app) =>
  app.page.run(async () => {
    // Wait for the template before adding notes to its tracks.
    if (!(await window.studio.replaceSong({ type: 'newProject', template: 'slowSoul' }))) throw new Error('Could not open the Slow soul template');
    // Place each note on the string used in the guide.
    const act = (action) => window.studio.dispatch(action);
    const tracks = () => window.studio.view.project.tracks;
    const BEAT = 960;
    const OPEN = [64, 59, 55, 50, 45, 40];
    act({ type: 'renameProject', name: 'Late evening' });
    const take = (track, start, bars, notes) => {
      act({ type: 'addRegion', track, start: start * 4 * BEAT, len: bars * 4 * BEAT });
      const region = tracks().find((t) => t.id === track).regions.find((r) => r.start === start * 4 * BEAT).id;
      for (const [beat, len, string, fret, vel] of notes) {
        const note = { start: Math.round(beat * BEAT), len: Math.round(len * BEAT), key: OPEN[string - 1] + fret, vel, string };
        act({ type: 'addNote', region, note });
      }
    };
    // Low E first, a chord a bar.
    const shapes = [[0, 2, 0, 0, 0, 2], [null, 0, 2, 0, 1, 0], [null, 3, 2, 0, 0, 0], [null, 2, 1, 2, 0, 2]];
    const chords = Array.from({ length: 8 }, (_, bar) =>
      shapes[bar % 4].flatMap((fret, i) =>
        fret === null ? [] : [[bar * 4 + i * 0.03, 2.4, 6 - i, fret, 78 + i], ...(i > 1 ? [[bar * 4 + 2.5 + (i - 2) * 0.5, 0.9, 6 - i, fret, 60 + i * 3]] : [])],
      ),
    ).flat();
    take(tracks()[0].id, 0, 8, chords);
    act({ type: 'addTrack', preset: 'mellow-lead' });
    const lead = [[0, 1.5, 2, 5], [1.5, 0.5, 1, 3], [2, 2, 1, 5], [4.5, 0.5, 2, 5], [5, 1, 2, 3], [6, 1.8, 3, 4], [8, 1, 3, 2], [9, 1, 3, 4], [10, 2, 2, 3], [12.5, 0.5, 2, 5], [13, 0.5, 1, 2], [13.5, 2.4, 1, 3]];
    take(tracks().at(-1).id, 4, 4, lead.map(([beat, len, string, fret]) => [beat, len, string, fret, 88]));
    act({ type: 'armTrack', track: tracks()[0].id });
    act({ type: 'rewind' });
  });

/** Name of the picture -> how to get there. `query` and `hash` are added to the address, `door` is a page without Start. */
export const PICTURES = {
  play: {
    async show(app) {
      await app.strum([0, 2, 0, 0, 0, 2]);
      await app.wait(300);
      await app.bend(1, 0.45);
    },
  },
  guitar: {
    async show(app) {
      await app.strum([0, 2, 0, 0, 0, 2]);
      await app.tap('Jamstik');
    },
  },
  'hands-free': {
    async show(app) {
      await app.tap('Jamstik');
      await app.tap('Hands-free');
      await app.tap('Use the two lowest guitar strings as a remote');
      // The frets and what they do stand below the commands.
      await app.page.run(() => document.querySelector('.fret-remote').scrollIntoView({ block: 'end' }));
    },
  },
  tuner: {
    async show(app) {
      // A few notes first, so that the switch of the guitar is known.
      await app.strum([0, 2, 0, 0, 0, 2], 300);
      await app.wait(700);
      await app.tap('Tuner');
      // Exactly 0 is what a string sends as it fades, so the tuner does not count it.
      for (const [string, off] of [[6, -0.005], [4, 0.01], [3, -0.09], [5, -0.14]]) {
        await app.pluck(string, 0, 20000);
        await app.bend(string, off);
        await app.wait(string === 5 ? 1500 : 900);
      }
    },
  },
  'record-menu': {
    async show(app) {
      await app.tap('How recording starts');
    },
  },
  arrange: {
    async show(app) {
      await song(app);
      await app.tap('Arrange');
      await app.at(700, 220);
    },
  },
  editor: {
    async show(app) {
      await song(app);
      await app.tap('Arrange');
      await app.at(700, 220);
      await app.tap('Edit');
    },
  },
  sections: {
    async show(app) {
      await app.page.run(async () => {
        // Renaming the previous project would cancel the pending song change.
        const wish = 'A full slow soul song in D minor with drums, bass, keys, strings and a lead';
        if (!(await window.studio.create(window.studio.understand(wish).brief))) throw new Error('Could not create the song for the sections picture');
        window.studio.dispatch({ type: 'renameProject', name: 'Late evening' });
      });
      await app.wait(1500);
      await app.tap('Arrange');
      await app.tap('Chorus');
      await app.tap('Copy');
      await app.tap('Ending');
    },
  },
  mix: {
    async show(app) {
      await song(app);
      await app.tap('Mix');
      await app.tap('Play');
      await app.wait(3000);
    },
  },
  'play-along': {
    async show(app) {
      await app.tap('Roadie Radio');
      await app.tap('Flash FM');
      await app.tap('Neon Lift');
      await app.sounds();
      await app.strum([3, 2, 0, 0, 0, 3]);
    },
  },
  'which-song': {
    async show(app) {
      await app.tap('Roadie Radio');
      await app.tap('Which song?');
      await app.write('.song-field input', 'night');
    },
  },
  'pinned-song': {
    async show(app) {
      await app.tap('Roadie Radio');
      await app.tap('Which song?');
      await app.write('.song-field input', 'electric feel');
      await app.tap('Electric Feel');
      await app.sounds();
      // A few notes first, one by one, so that the switch of the guitar is known and with it the string.
      for (const string of [6, 5, 4]) {
        await app.pluck(string, 2, 200);
        await app.wait(450);
      }
      await app.pluck(5, 2, 20000);
    },
  },
  pedalboard: {
    async show(app) {
      await app.page.run(() => {
        const { armed } = window.studio.view;
        window.studio.dispatch({ type: 'setPreset', track: armed, preset: 'arena-crunch' });
      });
      await app.tap('Pedalboard');
      await app.sounds();
      await app.strum([0, 2, 2, null, null, null]);
    },
  },
  /** What a guest sees first. The secret is made up and nobody is asked, because Join is not tapped. */
  join: {
    query: '',
    hash: '#join=0123456789abcdef0123456789abcdef',
    door: true,
    async show(app) {
      await app.write('.door input', 'Ana');
    },
  },
  layout: {
    async show(app) {
      await app.tap('Layout');
      await app.choose('Sliders', 'Left');
      await app.choose('Neck or keys', 'Top');
    },
  },
  roadie: {
    async show(app) {
      await app.tap('Roadie');
      await app.wait(600);
      await app.write('.roadie-controls input', 'Play blues backing at 96 bpm');
      await app.tap('Send');
      await app.wait(500);
      await app.strum([0, 2, 0, 0, 0, 2]);
    },
  },
  ask: {
    query: 'guitar=jamstik&ai=pretend',
    async show(app) {
      await app.tap('Roadie');
      await app.tap('Sound design');
      await app.wait(600);
      await app.write('textarea', 'Darker, like a cellar bar');
      await app.tap('Ask');
      for (let i = 0; i < 100; i++) {
        if (await app.page.run(() => !!document.querySelector('.ask-answer .idea'))) return;
        await app.wait(250);
      }
      throw new Error('The example sound did not arrive.');
    },
  },
};

// The front page shows these three on a phone.
for (const name of ['play', 'pedalboard']) PICTURES[`${name}-phone`] = { ...PICTURES[name], phone: true };
PICTURES['arrange-phone'] = {
  phone: true,
  async show(app) {
    await song(app);
    await app.tap('Arrange');
    await app.at(240, 180);
  },
};

/** Pictures of the desktop app, in the words that apps/native/src/checks.rs explains. `from`: how many points to leave out at the top. */
const APP_PICTURES = {
  session: { words: ['view=session-live', 'state=people', 'show=guitar'] },
  // The page is about the panel, so the picture begins at the pedalboard.
  'real-guitar': { words: ['view=board', 'state=live-panel'], from: 276 },
};

// ---------------------------------------------------------------- taking them

/** One picture of the desktop app. It writes a PNG, which a browser turns into what the others are. */
async function fromTheApp(program, name, browser, folder) {
  const png = join(folder, `${name}.png`);
  const { words: scene, from = 0 } = APP_PICTURES[name];
  const words = [...scene, `size=${WIDE}x${HIGH}`, `scale=${SCALE}`];
  const { stdout, error } = spawnSync(program, ['--smoke', '1', '--shot', png, ...words], { encoding: 'utf8', timeout: 60_000 });
  if (error) throw error;
  if (!existsSync(png)) throw new Error(stdout.trim() || 'The app took no picture.');
  const page = await browser.page();
  const webp = await page.run(
    async (data, quality, top) => {
      const image = new Image();
      image.src = `data:image/png;base64,${data}`;
      await image.decode();
      const canvas = Object.assign(document.createElement('canvas'), { width: image.width, height: image.height - top });
      canvas.getContext('2d').drawImage(image, 0, -top);
      return canvas.toDataURL('image/webp', quality).split(',')[1];
    },
    readFileSync(png).toString('base64'),
    QUALITY / 100,
    from * SCALE,
  );
  await page.close();
  return Buffer.from(webp, 'base64');
}

function theApp() {
  const at = process.argv.indexOf('--app');
  if (at > 0) return process.argv.splice(at, 2)[1];
  const file = process.platform === 'win32' ? 'roadie.exe' : 'roadie';
  return join(process.env.CARGO_TARGET_DIR ?? join(root, 'target'), 'release', file);
}

/** What other websites show beside a link to this one: the top of the front page, as it was last built. */
async function social() {
  const { serve } = await import('./preview.mjs');
  const server = await serve(0);
  const browser = await openBrowser();
  const page = await browser.page();
  await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 640, deviceScaleFactor: 1, mobile: false });
  await page.open(`http://127.0.0.1:${server.address().port}/`);
  await page.run(async () => {
    // Nothing on a picture can be pressed, and names of others stay out of it (docs/develop/licences.md).
    for (const part of document.querySelectorAll('.bar nav, .go, .next, .strum')) part.remove();
    document.querySelector('.say p').textContent = 'A music workstation for MIDI guitars: recorded instruments, a pedalboard, a tuner, a drummer, a recorder and a mixer. Free, and open source.';
    await document.fonts.ready;
  });
  const { data } = await page.send('Page.captureScreenshot', { format: 'png' });
  writeFileSync(join(out, 'social.png'), Buffer.from(data, 'base64'));
  console.log(`social: ${Math.round((data.length * 0.75) / 1024)} KB`);
  await browser.close();
  server.close();
}

if (process.argv.includes('--list')) {
  console.log([...Object.keys(PICTURES), ...Object.keys(APP_PICTURES), 'social'].join('\n'));
  process.exit();
}
const program = theApp();
const wanted = process.argv.slice(2);
if (wanted.length === 0 || wanted.includes('social')) {
  await social().catch((error) => console.error(`social: ${error.message}. Run node site/build.mjs --lenient first.`));
  if (wanted.join() === 'social') process.exit();
}
wanted.splice(0, wanted.length, ...wanted.filter((name) => name !== 'social'));
for (const name of wanted) if (!PICTURES[name] && !APP_PICTURES[name]) throw new Error(`There is no picture "${name}". Try --list.`);
const chosen = (all) => Object.keys(all).filter((name) => wanted.length === 0 || wanted.includes(name));
mkdirSync(out, { recursive: true });
let failed = 0;

const fromApp = chosen(APP_PICTURES);
if (fromApp.length > 0 && !existsSync(program)) {
  failed += fromApp.length;
  console.error(`${fromApp.join(', ')}: there is no ${program}. Build the desktop app first, or say where it is with --app.`);
} else if (fromApp.length > 0) {
  const folder = mkdtempSync(join(tmpdir(), 'roadie-app-pictures-'));
  const browser = await openBrowser();
  for (const name of fromApp) {
    try {
      const picture = await fromTheApp(program, name, browser, folder);
      writeFileSync(join(out, `${name}.webp`), picture);
      console.log(`${name}: ${Math.round(picture.length / 1024)} KB`);
    } catch (error) {
      failed++;
      console.error(`${name}: ${error.message}`);
    }
  }
  await browser.close();
  rmSync(folder, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
}
process.exitCode = failed ? 1 : 0;
const fromPage = chosen(PICTURES);
if (fromPage.length === 0) process.exit();

const cacheDir = mkdtempSync(join(tmpdir(), 'roadie-pictures-'));
const { createServer } = await import(pathToFileURL(join(web, 'node_modules/vite/dist/node/index.js')).href);
const server = await createServer({
  root: web,
  configFile: join(web, 'vite.config.ts'),
  cacheDir,
  logLevel: 'error',
  server: { host: '127.0.0.1', port: 5207, strictPort: false, hmr: false, watch: null },
});
await server.listen();
const home = `http://127.0.0.1:${server.httpServer.address().port}/`;
try {
  for (const name of fromPage) {
    const { query = 'guitar=jamstik', hash = '', door, phone, show, clip } = PICTURES[name];
    // A new browser for each, so that no song or setting is left from the one before.
    const browser = await openBrowser();
    const page = await browser.page();
    try {
      const [width, height, deviceScaleFactor] = phone ? PHONE : [WIDE, HIGH, SCALE];
      await page.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor, mobile: !!phone });
      if (phone) await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
      // The longest buffer from the start (core/audio.ts). On a busy computer the sound engine would otherwise begin anew
      // in the middle of a picture, and with it what it knows about the guitar.
      await page.send('Page.addScriptToEvaluateOnNewDocument', { source: `sessionStorage.setItem('roadie.latency-step', '2')` });
      await page.open(`${home}?${query}${hash}`);
      // In development mode the first page takes long, above all on a busy computer.
      const isThere = () => page.run(() => !!document.querySelector('.start-button, .door input'));
      for (let i = 0; i < 600 && !(await isThere()); i++) await wait(100);
      await page.run(() => document.fonts.ready.then(() => true));
      await wait(1200);
      const app = hands(page);
      if (!door) {
        await app.tap('Tap to start');
        await wait(900);
        await app.sounds();
        await page.run(() => window.studio.dispatch({ type: 'renameProject', name: 'Late evening' }));
      }
      await show(app);
      // Nothing lights up under a mouse that nobody sees.
      await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1, y: 1 });
      await wait(350);
      const { data } = await page.send('Page.captureScreenshot', { format: 'webp', quality: QUALITY, ...(clip && { clip: { ...clip, scale: 1 } }) });
      writeFileSync(join(out, `${name}.webp`), Buffer.from(data, 'base64'));
      console.log(`${name}: ${Math.round((data.length * 0.75) / 1024)} KB`);
    } catch (error) {
      failed++;
      console.error(`${name}: ${error.message}`);
      const last = await page.send('Page.captureScreenshot', { format: 'webp', quality: 60 }).catch(() => null);
      if (last) writeFileSync(join(cacheDir, '..', `roadie-failed-${name}.webp`), Buffer.from(last.data, 'base64'));
    }
    await browser.close();
  }
} finally {
  await server.close();
  rmSync(cacheDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
}
process.exitCode = failed ? 1 : 0;
