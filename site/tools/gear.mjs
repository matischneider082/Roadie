#!/usr/bin/env node
/**
 * Takes the pictures of the instruments, from the models that turn in the app's Showroom, and of the guitars in every
 * finish:
 *
 *   node site/tools/gear.mjs                        all of them
 *   node site/tools/gear.mjs archtop hearthCello    only these, by their id in encyclopedia.json
 *
 * Do it again after a change to the models in apps/web/src/ui/showroom or to the colours in encyclopedia.json. It needs
 * `npm ci` in apps/web once, and Chrome, Edge or Chromium. Nothing is behind them, so they lie on paper and on slate.
 * Guitars are to one scale and begin at the left edge, so a bass is longer. All are drawn three times as large as they
 * are kept, which is what makes strings and frets fine.
 */
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { openBrowser } from './browser.mjs';

const web = fileURLToPath(new URL('../../apps/web', import.meta.url));
const out = fileURLToPath(new URL('../pictures', import.meta.url));
/** Of the picture to a decimetre of guitar. */
const UNIT = 124;
const LARGER = 3;

const { createServer } = await import(pathToFileURL(join(web, 'node_modules/vite/dist/node/index.js')));
const blank = {
  name: 'blank',
  configureServer: (server) => void server.middlewares.use('/blank', (_, response) => response.setHeader('Content-Type', 'text/html').end('<!doctype html><title>Gear</title>')),
};
const server = await createServer({ root: web, configFile: false, appType: 'custom', logLevel: 'error', plugins: [blank], server: { host: '127.0.0.1', port: 5207, hmr: false, fs: { strict: false } } });
await server.listen();
const browser = await openBrowser();
try {
  const page = await browser.page();
  await page.open(`${server.resolvedUrls.local[0]}blank`);
  /** One for each picture: its file, the entry, which finish of a guitar, its size, and whether it lies. */
  const pictures = await page.run(async () => {
    const [{ GUITARS }, { INSTRUMENTS }, { frameOf }] = await Promise.all([import('/src/ui/showroom/guitars.ts'), import('/src/ui/showroom/catalog.ts'), import('/src/design/gear/frames.ts')]);
    const others = INSTRUMENTS.filter(({ id }) => !GUITARS.some((guitar) => guitar.id === id));
    return [
      ...GUITARS.flatMap(({ id, finishes }) => finishes.map((_, finish) => ({ file: `guitars/${id}-${finish}`, id, finish, ...frameOf({ model: 'studioBass' }) }))),
      ...others.map((entry) => ({ file: `gear/${entry.id}`, id: entry.id, ...frameOf(entry) })),
    ];
  });
  const wanted = process.argv.slice(2);
  for (const id of wanted) if (!pictures.some((one) => one.id === id)) throw new Error(`There is no ${id}. There are: ${[...new Set(pictures.map((one) => one.id))].join(', ')}`);
  for (const folder of ['guitars', 'gear']) mkdirSync(join(out, folder), { recursive: true });
  let total = 0;
  for (const picture of pictures.filter(({ id }) => !wanted.length || wanted.includes(id))) {
    const data = await page.run(
      async ({ id, finish, width, height, lying }, unit, larger) => {
        const [{ drawStill, drawPortrait }, { GUITARS }, { INSTRUMENTS }, { finishOf }] = await Promise.all([
          import('/src/ui/showroom/renderer.ts'), import('/src/ui/showroom/guitars.ts'), import('/src/ui/showroom/catalog.ts'), import('/src/ui/showroom/finishes.ts'),
        ]);
        const entry = INSTRUMENTS.find((one) => one.id === id);
        const colours = finish === undefined ? finishOf(entry) : GUITARS.find((one) => one.id === id).finishes[finish];
        const large = lying
          ? drawStill(finish === undefined ? entry.model : id, colours, { width: width * larger, height: height * larger, unit: unit * larger, focus: width / unit / 2 - 2.38 })
          : drawPortrait(entry.model, colours, width * larger, height * larger);
        const canvas = Object.assign(document.createElement('canvas'), { width, height });
        const context = canvas.getContext('2d', { willReadFrequently: true });
        context.imageSmoothingQuality = 'high';
        context.drawImage(large, 0, 0, width, height);
        // The lens and the depth of a body move its ends a little, so they are looked for.
        const { data: pixels } = context.getImageData(0, 0, width, height);
        let [left, right, top, bottom] = [width, 0, height, 0];
        for (let y = 0; y < height; y++)
          for (let x = 0; x < width; x++)
            if (pixels[4 * (y * width + x) + 3] > 40) [left, right, top, bottom] = [Math.min(left, x), Math.max(right, x), Math.min(top, y), Math.max(bottom, y)];
        if (left < 1 || top < 1 || right > width - 2 || bottom > height - 2) throw new Error(`${id} is larger than its picture`);
        context.clearRect(0, 0, width, height);
        if (lying) context.drawImage(large, -left, 0, width, height);
        else {
          // As large as it can be, and standing on the lower edge, so that a row of them shares a floor.
          const scale = Math.min((width - 8) / (right - left), (height - 8) / (bottom - top));
          context.drawImage(large, (width - (left + right) * scale) / 2, height - 4 - bottom * scale, width * scale, height * scale);
        }
        large.getContext('webgl2').getExtension('WEBGL_lose_context')?.loseContext();
        return canvas.toDataURL('image/webp', 0.86).split(',')[1];
      },
      picture, UNIT, LARGER,
    );
    const bytes = Buffer.from(data, 'base64');
    total += bytes.length;
    writeFileSync(join(out, `${picture.file}.webp`), bytes);
    console.log(`${picture.file}: ${Math.round(bytes.length / 1024)} KB`);
  }
  console.log(`${Math.round(total / 1024)} KB together`);
} finally {
  await browser.close();
  await server.close();
}
