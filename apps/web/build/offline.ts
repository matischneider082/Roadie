import { createHash } from 'node:crypto';
import { readdirSync, readFileSync } from 'node:fs';
import { join, relative } from 'node:path';
import type { Plugin } from 'vite';

/**
 * Makes the built app work without a network: writes `sw.js`, which lists every file of the build.
 *
 * Updates cannot get stuck. Pages always come from the network when there is one, and they name
 * their scripts and the core by content hash, so an old worker has no old copy to offer. The list
 * is part of `sw.js`: each build is a new worker with a cache of its own. It takes over at once, or
 * going offline after an update would bring the old build back. The cache before it stays, for a
 * window that is still open on that build and has yet to load its export worker, say.
 *
 * `addresses` maps files of the public folder to what the page really asks for.
 */
export function offline(addresses: Record<string, string>): Plugin {
  let publicFolder = '';
  return {
    name: 'roadie-offline',
    apply: 'build',
    enforce: 'post',
    configResolved(config) {
      publicFolder = config.publicDir;
    },
    generateBundle(_options, bundle) {
      const page = bundle['index.html'];
      if (page?.type !== 'asset') this.error('index.html is not in the bundle, so sw.js cannot be written');
      const publicFiles = filesIn(publicFolder);
      const built = Object.keys(bundle).filter((file) => file !== 'index.html');
      const files = ['./', ...built, ...publicFiles.map((file) => addresses[file] ?? file)];

      const version = createHash('sha256').update(JSON.stringify(files)).update(page.source);
      for (const file of publicFiles) version.update(readFileSync(join(publicFolder, file)));
      const source = serviceWorker(version.digest('hex').slice(0, 12), files);
      this.emitFile({ type: 'asset', fileName: 'sw.js', source });
    },
  };
}

function filesIn(folder: string): string[] {
  return readdirSync(folder, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => relative(folder, join(entry.parentPath, entry.name)).replaceAll('\\', '/'));
}

// COOP and COEP isolate top-level HTML pages so SharedArrayBuffer MIDI queues work on static hosts.
export const isolationHeaders = {
  'Cross-Origin-Opener-Policy': 'same-origin',
  'Cross-Origin-Embedder-Policy': 'require-corp',
};

// COEP and CORP allow same-origin dedicated workers, worklets, and assets to load inside isolated pages.
const resourceIsolationHeaders = {
  'Cross-Origin-Embedder-Policy': 'require-corp',
  'Cross-Origin-Resource-Policy': 'same-origin',
};

// Build the generated service worker script with pre-cached asset list and isolation policies.
export function serviceWorker(version: string, files: string[]): string {
  return `const CACHE = 'roadie-${version}';
const FILES = ${JSON.stringify(files)};

self.addEventListener('install', (event) => {
  // 'reload' skips the browser's own cache, which may hold files of an older build.
  const requests = FILES.map((file) => new Request(file, { cache: 'reload' }));
  event.waitUntil(
    caches
      .open(CACHE)
      .then((cache) => cache.addAll(requests))
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener('activate', (event) => {
  const others = (names) => names.filter((name) => name.startsWith('roadie-') && name !== CACHE);
  const outdated = (names) => others(names).slice(0, -1);
  event.waitUntil(caches.keys().then((names) => Promise.all(outdated(names).map((n) => caches.delete(n)))));
});

const cached = (request) => caches.open(CACHE).then((cache) => cache.match(request));

// Static hosts may not support custom headers. Enable shared MIDI on the next
// ordinary visit, without reloading a song or losing a one-use jam invitation.
function isolatePage(response) {
  if (!response.ok || response.redirected || !response.headers.get('Content-Type')?.startsWith('text/html')) return response;
  const headers = new Headers(response.headers);
  const policy = ${JSON.stringify(isolationHeaders)};
  if (Object.keys(policy).some((key) => headers.has(key))) return response;
  for (const [key, value] of Object.entries(policy)) headers.set(key, value);
  return new Response(response.body, { status: response.status, statusText: response.statusText, headers });
}

// Attach COEP and CORP to same-origin subresources on serve so workers and worklets load under COEP.
function isolateResource(response) {
  if (!response.ok || response.redirected || (response.type !== 'basic' && response.type !== 'default')) return response;
  if (response.url && new URL(response.url).origin !== location.origin) return response;
  const coep = response.headers.get('Cross-Origin-Embedder-Policy');
  if (coep && coep.trim().toLowerCase() !== 'require-corp') return response;
  const policy = ${JSON.stringify(resourceIsolationHeaders)};
  const headers = new Headers(response.headers);
  let changed = false;
  for (const [key, value] of Object.entries(policy)) {
    if (!headers.has(key)) {
      headers.set(key, value);
      changed = true;
    }
  }
  return changed ? new Response(response.body, { status: response.status, statusText: response.statusText, headers }) : response;
}

// An open tab can still need the previous build. Ignore caches owned by other apps.
async function previous(request) {
  const names = await caches.keys();
  const cacheName = names.reverse().find((name) => name.startsWith('roadie-') && name !== CACHE);
  return cacheName ? caches.match(request, { cacheName }) : undefined;
}

// Intercept same-origin GET requests and apply page or subresource isolation headers on serve.
self.addEventListener('fetch', (event) => {
  const { request } = event;
  if (request.method !== 'GET' || new URL(request.url).origin !== location.origin) return;
  // Leave private responses, sign-in redirects and room embeds entirely to the host.
  if (/^\\/(?:room|api|oauth2)(\\/|$)/.test(new URL(request.url).pathname)) return;
  event.respondWith(
    request.mode === 'navigate'
      ? fetch(request, { cache: 'no-cache' }).catch(async () => (await cached('./')) ?? Response.error()).then(isolatePage)
      : cached(request).then(async (hit) => hit ?? (await previous(request)) ?? fetch(request)).then(isolateResource),
  );
});
`;
}
