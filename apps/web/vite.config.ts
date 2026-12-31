import react from '@vitejs/plugin-react';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import type { Plugin } from 'vite';
import { defineConfig } from 'vitest/config';
import { instruments } from './build/instruments.ts';
import { isolationHeaders as headers, offline } from './build/offline.ts';
import { astryxStyles } from './build/used-styles.ts';

const repository = fileURLToPath(new URL('../..', import.meta.url));
const packs = fileURLToPath(new URL('../../assets/instruments', import.meta.url));
const core = fileURLToPath(new URL('public/roadie.wasm', import.meta.url));

function coreVersion(): string {
  if (!existsSync(core)) return 'none';
  return createHash('sha256').update(readFileSync(core)).digest('hex').slice(0, 12);
}

const version = coreVersion();

/** Vite's own scripts for developing are written into the page, which the page's policy is there to forbid. */
const freeWhileDeveloping: Plugin = {
  name: 'roadie-no-policy',
  apply: 'serve',
  transformIndexHtml: (html) => html.replace(/<meta\s+http-equiv="Content-Security-Policy"[^>]*>/, ''),
};

export default defineConfig({
  // Relative addresses, so that the built app also works from a subfolder.
  base: './',
  plugins: [react(), astryxStyles('src/main.tsx'), freeWhileDeveloping, instruments(packs), offline({ 'roadie.wasm': `roadie.wasm?v=${version}` })],
  define: { __CORE_VERSION__: JSON.stringify(version) },
  // The website and player share compressed fonts under site/assets/fonts.
  server: { port: 5199, strictPort: true, headers, fs: { allow: [repository] } },
  preview: { port: 5199, strictPort: true, headers },
  // Worklets load as modules.
  worker: { format: 'es' },
  build: { target: 'es2024' },
  test: {
    environment: 'node',
    projects: [
      { extends: true, test: { name: 'core', include: ['test/**/*.test.ts'] } },
      // In a real browser, so not part of `npm test`. One file after another: they share a port, and some measure time.
      { extends: true, test: { name: 'look', include: ['test/look/*.look.ts'], fileParallelism: false } },
      // In several of them at once, with the desktop app as their host.
      { extends: true, test: { name: 'guests', include: ['test/guests/*.guests.ts'], testTimeout: 45_000 } },
    ],
  },
});
