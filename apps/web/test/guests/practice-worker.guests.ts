import { readFileSync, readdirSync } from 'node:fs';
import { createServer } from 'node:http';
import { once } from 'node:events';
import { chromium, firefox, webkit } from 'playwright-core';
import { expect, it } from 'vitest';
import { browsers } from './guest';

// A real Worker supplies its own origin, source and trust metadata. Check the built
// script in each supported browser so a stricter handler cannot silently break imports.
if (!browsers.length) it.skip('requires a Playwright browser to test score import', () => {});
for (const kind of browsers) {
  it(`imports a local MIDI file in a dedicated worker in ${kind}`, async () => {
    const assets = new URL('../../dist/assets/', import.meta.url);
    const filename = readdirSync(assets).find(name => /^practice\.worker-.*\.js$/.test(name));
    if (!filename) throw new Error('Build the browser app before testing the score worker.');
    const script = readFileSync(new URL(filename, assets));
    const browser = await ({ chromium, firefox, webkit })[kind].launch();
    const server = createServer((req, res) => {
      if (req.url === '/worker.js') res.writeHead(200, { 'Content-Type': 'text/javascript' }).end(script);
      else res.writeHead(200, { 'Content-Type': 'text/html' }).end('<!doctype html><title>Import test</title>');
    });
    try {
      server.listen(0, '127.0.0.1');
      await once(server, 'listening');
      const address = server.address();
      if (!address || typeof address === 'string') throw new Error('No local test address.');
      const page = await browser.newPage();
      await page.goto(`http://127.0.0.1:${address.port}/`);
      const reply = await page.evaluate(() => new Promise((resolve, reject) => {
        const worker = new Worker('/worker.js', { type: 'module' });
        const timer = setTimeout(() => reject(new Error('Score worker did not reply')), 15_000);
        worker.onerror = e => reject(new Error(e.message));
        worker.onmessage = event => {
          clearTimeout(timer);
          worker.terminate();
          resolve(event.data);
        };
        const bytes = new Uint8Array([
          77,84,104,100,0,0,0,6,0,0,0,1,1,224,
          77,84,114,107,0,0,0,13,0,144,64,90,131,96,128,64,0,0,255,47,0,
        ]).buffer;
        worker.postMessage({ name: 'Exercise', midi: true, bytes }, [bytes]);
      }));
      expect(reply).toMatchObject({ score: { name: 'Exercise', parts: [{ notes: [{ key: 64 }] }] } });
    } finally {
      server.close();
      await browser.close();
    }
  });
}
