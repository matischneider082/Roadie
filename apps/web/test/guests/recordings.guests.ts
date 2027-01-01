import { once } from 'node:events';
import { readdirSync, readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import type { AddressInfo } from 'node:net';
import { gzipSync } from 'node:zlib';
import { chromium, firefox, webkit } from 'playwright-core';
import { expect, it } from 'vitest';
import { browsers } from './guest';

const BUILT = new URL('../../dist/', import.meta.url);
const TINY = readFileSync(new URL('../../../../crates/rh-dsp/tests/data/tiny.rhpack', import.meta.url));

// GitHub Pages compresses every file for the way. What a page is told about the length of such a file is up to the browser,
// so the built worker fetches one in each of them.
if (!browsers.length) it.skip('requires a Playwright browser to fetch a recording', () => {});
for (const kind of browsers) {
  it(`takes a recording that was compressed on the way in ${kind}`, async () => {
    const worker = readdirSync(new URL('assets/', BUILT)).find((name) => /^instruments\.worker-.*\.js$/.test(name));
    if (!worker) throw new Error('Build the browser app before testing the recordings.');
    const files: Record<string, [type: string, content: Uint8Array]> = {
      '/': ['text/html', Buffer.from('<!doctype html><title>Recordings</title>')],
      '/assets/worker.js': ['text/javascript', readFileSync(new URL(`assets/${worker}`, BUILT))],
      '/roadie.wasm': ['application/wasm', readFileSync(new URL('roadie.wasm', BUILT))],
      '/instruments/tiny.rhpack': ['application/octet-stream', TINY],
    };
    const server = createServer(({ url, method }, response) => {
      const file = files[url ?? ''];
      if (!file) return void response.writeHead(404).end();
      const sent = gzipSync(file[1]);
      const headers = { 'content-type': file[0], 'content-encoding': 'gzip', 'content-length': sent.length };
      response.writeHead(200, headers).end(method === 'HEAD' ? undefined : sent);
    });
    const browser = await { chromium, firefox, webkit }[kind].launch();
    try {
      server.listen(0, '127.0.0.1');
      await once(server, 'listening');
      const page = await browser.newPage();
      await page.goto(`http://127.0.0.1:${(server.address() as AddressInfo).port}/`);
      const said = await page.evaluate(async () => {
        const module = await WebAssembly.compileStreaming(fetch('/roadie.wasm'));
        const worker = new Worker('/assets/worker.js', { type: 'module' });
        const { port1, port2 } = new MessageChannel();
        // An engine that takes whatever it is given.
        port2.onmessage = ({ data }) => port2.postMessage(data ? 'next' : 'installed');
        return new Promise((resolve, reject) => {
          const timer = setTimeout(() => reject(new Error('The worker said nothing.')), 15_000);
          worker.onerror = (event) => reject(new Error(event.message));
          worker.onmessage = ({ data }) => {
            if (data.type === 'progress') return;
            clearTimeout(timer);
            worker.terminate();
            resolve(data);
          };
          worker.postMessage({ module, keep: true });
          worker.postMessage({ id: 'tiny', engine: port1 }, [port1]);
        });
      });
      expect(said).toMatchObject({ id: 'tiny', type: 'ready' });
    } finally {
      server.closeAllConnections();
      server.close();
      await browser.close();
    }
  });
}
