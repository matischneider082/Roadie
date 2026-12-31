// A browser without a window, for the tools in this folder: it shrinks pictures, encodes sounds and looks at
// the finished pages. Uses the Edge, Chrome or Chromium that is already on the computer, nothing else.
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const PLACES = [
  process.env.CHROME,
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
  'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  '/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge',
  '/usr/bin/google-chrome',
  '/usr/bin/chromium',
  '/usr/bin/chromium-browser',
  '/usr/bin/microsoft-edge',
];

/** Starts a browser with a profile of its own, which is deleted by `close`. */
export async function openBrowser() {
  const program = PLACES.find((place) => place && existsSync(place));
  if (!program) throw new Error('No Chrome, Edge or Chromium found. Put its full path in the variable CHROME.');
  const profile = mkdtempSync(join(tmpdir(), 'roadie-site-'));
  const child = spawn(program, [
    '--headless=new',
    '--remote-debugging-port=0', // on 127.0.0.1 only, which is what browsers do by themselves
    `--user-data-dir=${profile}`,
    '--no-first-run',
    '--disable-extensions',
    '--disable-background-networking',
    '--hide-scrollbars',
    '--mute-audio',
    // Draws in 3D without a graphics card too, for tools/gear.mjs. Only our own pages are opened here.
    '--enable-unsafe-swiftshader',
    'about:blank',
  ]);
  let said = '';
  const stopped = () => new Error(`The browser stopped: ${said.slice(-2000)}`);
  const address = await new Promise((found, failed) => {
    child.stderr.on('data', (text) => {
      said += text;
      const match = /DevTools listening on (ws:\S+)/.exec(said);
      if (match) found(match[1]);
    });
    child.on('exit', () => failed(stopped()));
  });

  const socket = new WebSocket(address);
  await new Promise((open, failed) => ((socket.onopen = open), (socket.onerror = failed)));
  const waiting = new Map();
  const listeners = new Set();
  let last = 0;
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data);
    if (message.id) {
      const { done, failed } = waiting.get(message.id);
      waiting.delete(message.id);
      if (message.error) failed(new Error(message.error.message));
      else done(message.result);
    } else for (const listener of listeners) listener(message);
  };
  // Whoever still waits for an answer hears that there will be none.
  let isGone = false;
  child.on('exit', () => {
    isGone = true;
    for (const { failed } of waiting.values()) failed(stopped());
    waiting.clear();
  });
  const send = (method, params = {}, sessionId) =>
    new Promise((done, failed) => {
      if (isGone) return failed(stopped());
      waiting.set(++last, { done, failed });
      socket.send(JSON.stringify({ id: last, method, params, sessionId }));
    });

  return {
    async page() {
      const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
      const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
      const page = {
        send: (method, params) => send(method, params, sessionId),
        on(method, then) {
          listeners.add((m) => m.sessionId === sessionId && m.method === method && then(m.params));
        },
        async open(url) {
          const loaded = new Promise((done) => page.on('Page.loadEventFired', done));
          await page.send('Page.navigate', { url });
          await loaded;
        },
        /** Runs a function in the page and returns what it returns. */
        async run(work, ...args) {
          const { result, exceptionDetails: wrong } = await page.send('Runtime.evaluate', {
            expression: `(${work})(${args.map((a) => JSON.stringify(a)).join(',')})`,
            awaitPromise: true,
            returnByValue: true,
            userGesture: true,
          });
          if (wrong) throw new Error(wrong.exception?.description ?? wrong.text);
          return result.value;
        },
        close: () => send('Target.closeTarget', { targetId }),
      };
      await page.send('Page.enable');
      await page.send('Runtime.enable');
      return page;
    },
    async close() {
      if (!isGone) {
        const gone = new Promise((done) => child.on('exit', done));
        await send('Browser.close').catch(() => child.kill());
        await gone;
      }
      rmSync(profile, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
    },
  };
}
