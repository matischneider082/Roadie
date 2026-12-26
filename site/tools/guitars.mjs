#!/usr/bin/env node
/**
 * Takes the pictures of the ten guitars in every finish, from the models that turn in the app's Showroom:
 *
 *   node site/tools/guitars.mjs                 all of them
 *   node site/tools/guitars.mjs archtop         only these
 *
 * Do it again after a change to apps/web/src/ui/showroom (geometry.ts, guitars.ts, renderer.ts or shaders.ts). It needs
 * `npm ci` in apps/web once, and Chrome, Edge or Chromium. Nothing is behind the guitars, so they lie on paper and on
 * slate. All are to one scale and begin at the left edge, so a bass is longer. They are drawn three times as large as
 * they are kept, which is what makes strings and frets fine.
 */
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { openBrowser } from './browser.mjs';

const web = fileURLToPath(new URL('../../apps/web', import.meta.url));
const out = fileURLToPath(new URL('../pictures/guitars', import.meta.url));
const WIDE = 1600;
const HIGH = 468;
/** Of the picture to a decimetre of guitar. */
const UNIT = 128;
const LARGER = 3;

const { createServer } = await import(pathToFileURL(join(web, 'node_modules/vite/dist/node/index.js')));
const blank = {
  name: 'blank',
  configureServer: (server) => void server.middlewares.use('/blank', (_, response) => response.setHeader('Content-Type', 'text/html').end('<!doctype html><title>Guitars</title>')),
};
const server = await createServer({ root: web, configFile: false, appType: 'custom', logLevel: 'error', plugins: [blank], server: { host: '127.0.0.1', port: 5207, hmr: false, fs: { strict: false } } });
await server.listen();
const browser = await openBrowser();
try {
  const page = await browser.page();
  await page.open(`${server.resolvedUrls.local[0]}blank`);
  const guitars = await page.run(async () => (await import('/src/ui/showroom/guitars.ts')).GUITARS.map(({ id, finishes }) => [id, finishes.length]));
  const wanted = process.argv.slice(2);
  for (const id of wanted) if (!guitars.some(([one]) => one === id)) throw new Error(`There is no ${id}. There are: ${guitars.map(([one]) => one).join(', ')}`);
  mkdirSync(out, { recursive: true });
  let total = 0;
  for (const [id, finishes] of guitars.filter(([one]) => !wanted.length || wanted.includes(one))) {
    for (let finish = 0; finish < finishes; finish++) {
      const data = await page.run(
        async (id, finish, wide, high, unit, larger) => {
          const [{ drawStill }, { GUITARS }] = await Promise.all([import('/src/ui/showroom/renderer.ts'), import('/src/ui/showroom/guitars.ts')]);
          const large = drawStill(id, GUITARS.find((one) => one.id === id).finishes[finish], { width: wide * larger, height: high * larger, unit: unit * larger, focus: wide / unit / 2 - 2.38 });
          const canvas = Object.assign(document.createElement('canvas'), { width: wide, height: high });
          const context = canvas.getContext('2d', { willReadFrequently: true });
          context.imageSmoothingQuality = 'high';
          context.drawImage(large, 0, 0, wide, high);
          // The lens and the depth of the body move its end a little, so it is looked for.
          const { data: pixels } = context.getImageData(0, 0, wide, high);
          let left = 0;
          while (left < wide && !Array.from({ length: high }, (_, y) => pixels[4 * (y * wide + left) + 3]).some((alpha) => alpha > 40)) left++;
          context.clearRect(0, 0, wide, high);
          context.drawImage(large, -left, 0, wide, high);
          large.getContext('webgl2').getExtension('WEBGL_lose_context')?.loseContext();
          return canvas.toDataURL('image/webp', 0.86).split(',')[1];
        },
        id, finish, WIDE, HIGH, UNIT, LARGER,
      );
      const bytes = Buffer.from(data, 'base64');
      total += bytes.length;
      writeFileSync(join(out, `${id}-${finish}.webp`), bytes);
      console.log(`${id}-${finish}: ${Math.round(bytes.length / 1024)} KB`);
    }
  }
  console.log(`${Math.round(total / 1024)} KB together`);
} finally {
  await browser.close();
  await server.close();
}
