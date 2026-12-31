import { existsSync, readFileSync } from 'node:fs';
import { createServer, type Server } from 'node:http';
import { once } from 'node:events';
import { join, normalize, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, firefox, webkit } from 'playwright-core';
import { expect, it } from 'vitest';
import { browsers, type Kind } from './guest';

// Plain static-host content types matching GitHub Pages (no COOP/COEP/CORP HTTP headers).
const MIME: Record<string, string> = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.wasm': 'application/wasm',
  '.json': 'application/json',
  '.webmanifest': 'application/manifest+json',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.woff2': 'font/woff2',
  '.txt': 'text/plain; charset=utf-8',
};

// Minimal valid Type-0 MIDI file with one note (E4) for practice.worker import verification.
const SAMPLE_MIDI = Buffer.from([
  77, 84, 104, 100, 0, 0, 0, 6, 0, 0, 0, 1, 1, 224,
  77, 84, 114, 107, 0, 0, 0, 13, 0, 144, 64, 90, 131, 96, 128, 64, 0, 0, 255, 47, 0,
]);

// Import a named part to distinguish a successful notation load from the preceding MIDI preview.
const SAMPLE_XML = Buffer.from(`<?xml version="1.0" encoding="UTF-8"?>
<score-partwise version="3.1">
  <part-list><score-part id="P1"><part-name>Evening keys</part-name></score-part></part-list>
  <part id="P1"><measure number="1">
    <attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time></attributes>
    <note><pitch><step>E</step><octave>4</octave></pitch><duration>1</duration><type>quarter</type></note>
  </measure></part>
</score-partwise>`);

// Minimal valid single-page PDF document for pdf.worker.min verification.
const SAMPLE_PDF = buildMinimalPdf();

// Expected unbundled instrument pack 404s and non-HTTPS COOP browser console notices.
const EXPECTED_CONSOLE = /Cross-Origin-Opener-Policy/i;
// Missing .rhpack recordings are expected when instrument packs have not been fetched.
const RECORDING = /\/instruments\/[a-z0-9-]+\.rhpack$/;

// Browser launch flags matching guest.ts so headless AudioContext runs without blocking.
const LAUNCH: Record<Kind, object> = {
  chromium: { args: ['--mute-audio'] },
  firefox: { firefoxUserPrefs: { 'media.volume_scale': '0.0' } },
  webkit: {},
};

// Build a minimal syntactically valid PDF with accurate xref offsets for pdfjs-dist.
function buildMinimalPdf(): Buffer {
  const objects = [
    '1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n',
    '2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n',
    '3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>\nendobj\n',
  ];
  let pdf = '%PDF-1.4\n';
  const offsets: number[] = [];
  for (const obj of objects) {
    offsets.push(Buffer.byteLength(pdf, 'utf8'));
    pdf += obj;
  }
  const xrefAt = Buffer.byteLength(pdf, 'utf8');
  pdf += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n`;
  for (const offset of offsets) pdf += `${String(offset).padStart(10, '0')} 00000 n \n`;
  pdf += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${xrefAt}\n%%EOF\n`;
  return Buffer.from(pdf, 'utf8');
}

// Serve the built browser app over plain HTTP without COOP/COEP headers to reproduce static hosting.
async function startStaticDistServer(distDir: string): Promise<{ server: Server; url: string }> {
  const root = resolve(distDir);
  if (!existsSync(join(root, 'sw.js'))) throw new Error('Build the browser app before testing Visit-2 isolation.');
  const server = createServer((req, res) => {
    const pathname = (req.url ?? '/').split('?')[0] ?? '/';
    const rel = pathname === '/' ? 'index.html' : pathname.replace(/^\/+/, '');
    const target = resolve(root, normalize(rel));
    const bounded = relative(root, target);
    if (bounded.startsWith('..') || !existsSync(target)) {
      res.writeHead(404).end();
      return;
    }
    const ext = target.slice(target.lastIndexOf('.'));
    res.writeHead(200, { 'Content-Type': MIME[ext] ?? 'application/octet-stream' }).end(readFileSync(target));
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('No local test address.');
  return { server, url: `http://127.0.0.1:${address.port}/` };
}

// Verify Visit-2 service-worker isolation keeps all dedicated workers and AudioWorklets working.
if (!browsers.length) it.skip('requires a Playwright browser to test Visit-2 COEP isolation', () => {});
for (const kind of browsers) {
  it(`keeps workers and worklets functional under Visit-2 sw.js COEP isolation in ${kind}`, async () => {
    const distDir = fileURLToPath(new URL('../../dist', import.meta.url));
    const { server, url } = await startStaticDistServer(distDir);
    const browser = await ({ chromium, firefox, webkit })[kind].launch(LAUNCH[kind]);
    const failedRequests: string[] = [];
    const httpErrors: string[] = [];
    const pageErrors: string[] = [];
    const consoleErrors: string[] = [];
    let fakePdfWorker = false;
    try {
      const context = await browser.newContext({ acceptDownloads: true });
      const page = await context.newPage();
      page.setDefaultTimeout(20_000);
      // Ignore only aborted fetches of unbundled .rhpack packs; keep COEP/CORP blocks and all other failures failing.
      page.on('requestfailed', (req) => {
        const reason = req.failure()?.errorText ?? '';
        if (RECORDING.test(req.url()) && reason === 'net::ERR_ABORTED') return;
        failedRequests.push(`${req.url()} ${reason}`.trim());
      });
      page.on('response', (res) => {
        if (res.status() >= 400 && !RECORDING.test(res.url())) httpErrors.push(`${res.status()} ${res.url()}`);
      });
      page.on('pageerror', (err) => pageErrors.push(`${err.name}: ${err.message}`));
      page.on('console', (msg) => {
        const [text, { url: sourceUrl }] = [msg.text(), msg.location()];
        if (msg.type() === 'warning' && /Setting up fake worker/i.test(text)) fakePdfWorker = true;
        if (msg.type() === 'error' && !EXPECTED_CONSOLE.test(text) && !RECORDING.test(sourceUrl)) {
          consoleErrors.push(`${text} ${sourceUrl}`.trim());
        }
      });

      // Visit 1: register and activate sw.js on an unisolated static-host page.
      await page.goto(url, { waitUntil: 'load' });
      const registered = await page.evaluate(async () => {
        if (!('serviceWorker' in navigator)) return false;
        const reg = await navigator.serviceWorker.ready;
        return Boolean(reg.active);
      });
      expect(registered).toBe(true);

      // Visit 2: reload so sw.js controls navigation (COOP+COEP) and all subresources (COEP+CORP).
      await page.reload({ waitUntil: 'load' });
      const visit2 = await page.evaluate(() => ({
        controlled: Boolean(navigator.serviceWorker.controller),
        isolated: window.crossOriginIsolated,
      }));
      expect(visit2).toEqual({ controlled: true, isolated: true });

      // Start sound engine: exercises engine.worklet and instruments.worker under Visit-2 COEP.
      await page.locator('.start-button').click();
      await page.locator('.start-screen').waitFor({ state: 'detached' });

      // Open Song sheet and start "Slow soul" so the song has tracks to export as WAV.
      await page.locator('button[aria-label^="Song:"]').click();
      await page.getByRole('button', { name: /Slow soul/i }).click();
      const confirmNew = page.getByRole('button', { name: 'Start new' });
      if (await confirmNew.isVisible().catch(() => false)) await confirmNew.click();

      // Re-open Song sheet and export WAV via export.worker + roadie.wasm.
      await page.locator('button[aria-label^="Song:"]').click();
      const [download] = await Promise.all([
        page.waitForEvent('download'),
        page.getByRole('button', { name: 'Export WAV' }).click(),
      ]);
      expect(download.suggestedFilename()).toMatch(/\.wav$/i);

      // Import MIDI via practice.worker (verifies module worker load and event.origin === '').
      await page.getByText('Import a score or tab', { exact: true }).click();
      const scoreInput = page.locator('input[aria-label="Local score file"]');
      await scoreInput.setInputFiles({ name: 'test.mid', mimeType: 'audio/midi', buffer: SAMPLE_MIDI });
      await page.getByRole('button', { name: /Open 1 selected parts in Arrange/i }).waitFor();

      // The notation parser is loaded on demand by the same isolated worker.
      await scoreInput.setInputFiles({ name: 'test.musicxml', mimeType: 'application/xml', buffer: SAMPLE_XML });
      await page.locator('.practice-part').getByText(/Evening\skeys/).waitFor();

      // Import PDF via pdf.worker.min.mjs (verifies worker load without falling back to fake worker).
      await scoreInput.setInputFiles({ name: 'test.pdf', mimeType: 'application/pdf', buffer: SAMPLE_PDF });
      await page.getByText('Page 1 of 1').waitFor();

      // The separate play-along worker must accept local files under the same isolation policy.
      await page.getByRole('button', { name: /^Play a song/ }).click();
      await page.getByLabel('Song file from this device').setInputFiles({
        name: 'Exercise.mid', mimeType: 'audio/midi', buffer: SAMPLE_MIDI,
      });
      await page.getByRole('button', { name: 'Start playing' }).click();
      await page.locator('.stage-highway canvas').waitFor();
      await page.getByRole('button', { name: 'Pause' }).click();
      await page.getByRole('button', { name: 'Finish this run' }).click();
      await page.locator('.stage-results-score').waitFor();

      expect(fakePdfWorker).toBe(false);
      expect(failedRequests).toEqual([]);
      expect(httpErrors).toEqual([]);
      expect(pageErrors).toEqual([]);
      expect(consoleErrors).toEqual([]);
    } finally {
      server.close();
      await browser.close();
    }
  });
}
