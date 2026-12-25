#!/usr/bin/env node
/**
 * Pictures of the built website, to look over before publishing:
 *
 *   node site/tools/look.mjs <folder> [page ...]          every page if none is named, e.g. "" or guide/tune/
 *     --sizes 390,1280,1920   --themes light,dark   --top   only what fits on the screen
 *
 * It also reports what the browser complains about: missing files, blocked content, script errors, and pages
 * that are wider than the screen.
 */
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { openBrowser } from './browser.mjs';
import { serve } from './preview.mjs';

const args = process.argv.slice(2);
const value = (name, usual) => (args.includes(name) ? args.splice(args.indexOf(name), 2)[1] : usual).split(',');
const sizes = value('--sizes', '390,1280,1920').map(Number);
const themes = value('--themes', 'light,dark');
const top = args.includes('--top') && args.splice(args.indexOf('--top'), 1);
const [folder, ...wanted] = args;
if (!folder) throw new Error('Say in which folder to put the pictures.');
mkdirSync(folder, { recursive: true });

const server = await serve(0);
const home = `http://127.0.0.1:${server.address().port}/Roadie/`;
const map = readFileSync(new URL('../dist/sitemap.xml', import.meta.url), 'utf8');
const all = [...map.matchAll(/<loc>https:\/\/[^/]+\/Roadie\/(.*?)<\/loc>/g)].map((m) => m[1]);
const pages = wanted.length ? wanted.map((p) => (p === 'front' ? '' : p)) : all;

const browser = await openBrowser();
const page = await browser.page();
let now = '';
let complaints = 0;
const complain = (text) => console.log(`${now}: ${text}`, ++complaints ? '' : '');
await page.send('Log.enable');
await page.send('Network.enable');
page.on('Log.entryAdded', ({ entry }) => complain(entry.text));
page.on('Runtime.exceptionThrown', ({ exceptionDetails }) => complain(exceptionDetails.exception?.description ?? exceptionDetails.text));
page.on('Network.requestWillBeSent', ({ request }) => !request.url.startsWith(home) && !request.url.startsWith('data:') && complain(`asks for ${request.url}`));

for (const width of sizes) {
  const height = width < 600 ? 844 : width > 1500 ? 1080 : 800;
  for (const theme of themes) {
    await page.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: width < 600 });
    await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: theme }] });
    for (const path of pages) {
      now = `${path || 'front'} at ${width}, ${theme}`;
      await page.open(home + path);
      const size = await page.run(async () => {
        await document.fonts.ready;
        for (const img of document.images) img.loading = 'eager';
        await Promise.all([...document.images].map((img) => img.decode().catch(() => {})));
        return { width: document.documentElement.scrollWidth, height: document.documentElement.scrollHeight };
      });
      if (size.width > width) complain(`is ${size.width} wide`);
      const clip = { x: 0, y: 0, width, height: top ? height : Math.min(size.height, 16000), scale: 1 };
      const { data } = await page.send('Page.captureScreenshot', { format: 'webp', quality: 80, captureBeyondViewport: !top, clip });
      writeFileSync(join(folder, `${(path || 'front').replace(/\/$/, '').replaceAll('/', '-')}-${width}-${theme}.webp`), Buffer.from(data, 'base64'));
    }
  }
}
await browser.close();
server.close();
console.log(`${pages.length * sizes.length * themes.length} pictures in ${folder}, ${complaints} complaints`);
