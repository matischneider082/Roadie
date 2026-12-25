#!/usr/bin/env node
/** Shows site/dist as GitHub will, on this computer only: http://127.0.0.1:5198/Roadie/ */
import { createServer } from 'node:http';
import { readFileSync, statSync } from 'node:fs';
import { extname, join, normalize, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const BASE = '/Roadie';
const dist = fileURLToPath(new URL('../dist', import.meta.url));
const TYPES = {
  '.html': 'text/html; charset=utf-8', '.css': 'text/css; charset=utf-8', '.js': 'text/javascript; charset=utf-8',
  '.json': 'application/json; charset=utf-8', '.svg': 'image/svg+xml', '.webp': 'image/webp', '.png': 'image/png',
  '.woff2': 'font/woff2', '.ttf': 'font/ttf', '.aac': 'audio/aac', '.wasm': 'application/wasm',
  '.xml': 'application/xml', '.webmanifest': 'application/manifest+json',
};

export function serve(port = 5198) {
  const server = createServer((request, response) => {
    const path = decodeURIComponent(new URL(request.url, 'http://x').pathname);
    let file = normalize(join(dist, path.startsWith(`${BASE}/`) ? path.slice(BASE.length) : '?'));
    if (file !== dist && !file.startsWith(dist + sep)) file = '?';
    const about = statSync(file, { throwIfNoEntry: false });
    if (about?.isDirectory()) {
      if (!path.endsWith('/')) return response.writeHead(301, { Location: `${path}/` }).end();
      file = join(file, 'index.html');
    }
    const found = statSync(file, { throwIfNoEntry: false })?.isFile();
    if (!found) file = join(dist, '404.html');
    response.writeHead(found ? 200 : 404, { 'Content-Type': TYPES[extname(file)] ?? 'application/octet-stream', 'Cache-Control': 'no-store' });
    response.end(request.method === 'HEAD' ? undefined : readFileSync(file));
  });
  return new Promise((ready, failed) => server.on('error', failed).listen(port, '127.0.0.1', () => ready(server)));
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  await serve();
  console.log(`http://127.0.0.1:5198${BASE}/   (Ctrl + C stops it)`);
}
