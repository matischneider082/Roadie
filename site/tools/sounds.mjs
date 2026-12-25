#!/usr/bin/env node
/**
 * Renders the six open strings with some of the app's own sounds, for the neck on the front page:
 *
 *   node site/tools/sounds.mjs [velvet-lounge ...]     writes site/assets/sounds/<id>.aac
 *
 * Uses the core that was built for the browser app (npm run wasm in apps/web). Recorded instruments are not
 * loaded, so the sounds chosen here should be ones that are modelled.
 */
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { openBrowser } from './browser.mjs';

const CORE = new URL('../../apps/web/public/roadie.wasm', import.meta.url);
const OUT = new URL('../assets/sounds/', import.meta.url);
/** Low E to high e. */
const STRINGS = [40, 45, 50, 55, 59, 64];
/** Seconds from one string to the next in the file. assets/neck.js knows this number too. */
const EVERY = 3;
const RATE = 44100;
const BEAT = 960;

const ids = process.argv.slice(2);
if (ids.length === 0) ids.push('velvet-lounge', 'steel-front-porch', 'slow-burn-organ');

const core = new WebAssembly.Instance(new WebAssembly.Module(readFileSync(CORE)), {}).exports;
core.rh_init();

const memory = () => new Uint8Array(core.memory.buffer);
function hand(value) {
  const bytes = new TextEncoder().encode(JSON.stringify(value));
  const at = core.rh_alloc(bytes.length) >>> 0;
  memory().set(bytes, at);
  return bytes.length;
}
function taken(failed) {
  const at = core.rh_out_ptr() >>> 0;
  const bytes = memory().slice(at, at + core.rh_out_len());
  if (failed) throw new Error(new TextDecoder().decode(bytes));
  return bytes;
}

/** One note as 16-bit stereo, 44.1 kHz, as many seconds long as the strings are apart. */
function note(preset, key, string) {
  const session = core.rh_session_new();
  const act = (action) => taken(core.rh_session_dispatch(session, hand(action)));
  const project = () => JSON.parse(new TextDecoder().decode(taken(core.rh_session_project_json(session))));
  act({ type: 'newProject', template: 'empty' });
  act({ type: 'addTrack', preset });
  act({ type: 'setTempo', bpm: 60 });
  const track = project().tracks.at(-1).id;
  act({ type: 'addRegion', track, start: 0, len: BEAT * 4 });
  const region = project().tracks.at(-1).regions[0].id;
  act({ type: 'addNote', region, note: { start: 0, len: BEAT * 2.2, key, vel: 84, string } });
  const wav = taken(core.rh_session_export_wav(session, RATE));
  core.rh_session_free(session);
  return wav;
}

mkdirSync(OUT, { recursive: true });
const browser = await openBrowser();
try {
  const page = await browser.page();
  // Sound can only be encoded on a page of a real place, and this folder is one.
  await page.open(new URL('../pages/404.html', import.meta.url).href);
  for (const id of ids) {
    const notes = STRINGS.map((key, i) => Buffer.from(note(id, key, 6 - i)).toString('base64'));
    const { aac, peak } = await page.run(encode, notes, RATE, EVERY);
    const bytes = Buffer.from(aac, 'base64');
    writeFileSync(new URL(`${id}.aac`, OUT), bytes);
    console.log(`${id}: ${Math.round(bytes.length / 1024)} KB, loudest ${peak.toFixed(2)} before levelling`);
  }
} finally {
  await browser.close();
}

/** Runs in the browser: lays the notes end to end, mono, levelled, and packs them as AAC. */
async function encode(wavs, rate, every) {
  const length = rate * every;
  const all = new Float32Array(length * wavs.length);
  const reader = new OfflineAudioContext(1, 1, rate);
  for (const [i, wav] of wavs.entries()) {
    const bytes = Uint8Array.from(atob(wav), (c) => c.charCodeAt(0));
    const heard = await reader.decodeAudioData(bytes.buffer);
    const [l, r] = [heard.getChannelData(0), heard.getChannelData(heard.numberOfChannels - 1)];
    for (let n = 0; n < Math.min(length, l.length); n++) {
      const fade = Math.min(1, (length - n) / (rate * 0.4));
      all[i * length + n] = ((l[n] + r[n]) / 2) * fade;
    }
  }
  const peak = all.reduce((most, x) => Math.max(most, Math.abs(x)), 0);
  for (let n = 0; n < all.length; n++) all[n] *= 0.8 / peak;

  const parts = [];
  let wrong;
  const encoder = new AudioEncoder({
    output(chunk) {
      const part = new Uint8Array(chunk.byteLength);
      chunk.copyTo(part);
      parts.push(part);
    },
    error: (e) => (wrong = e),
  });
  encoder.configure({ codec: 'mp4a.40.2', sampleRate: rate, numberOfChannels: 1, bitrate: 96000, aac: { format: 'adts' } });
  const step = 4410;
  for (let at = 0; at < all.length; at += step) {
    const data = all.slice(at, at + step);
    encoder.encode(
      new AudioData({ format: 'f32', sampleRate: rate, numberOfFrames: data.length, numberOfChannels: 1, timestamp: (at / rate) * 1e6, data }),
    );
  }
  await encoder.flush();
  if (wrong) throw wrong;
  const text = parts.map((part) => String.fromCharCode(...part)).join('');
  return { aac: btoa(text), peak };
}
