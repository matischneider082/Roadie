/**
 * A real browser for the tests of what only a browser knows: what fits, what is covered, what a finger or a key
 * reaches. Edge or Chrome, whichever is installed, without a window, without sound, with a profile that is thrown
 * away, and unable to reach any other computer. Driven over its debugging port, so nothing has to be installed.
 */
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createServer, type ViteDevServer } from 'vite';
import { vi } from 'vitest';
import { Line, PretendHost, SECRET } from '../jam-host';

const INSTALLED = [
  process.env.BROWSER_PATH,
  'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  '/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge',
  '/usr/bin/google-chrome',
  '/usr/bin/chromium',
  '/usr/bin/microsoft-edge',
].filter((path): path is string => path !== undefined);
export const browserPath = INSTALLED.find((path) => existsSync(path));

/** A value as it stands in code that runs in the page. */
export const quoted = (value: unknown): string =>
  String(JSON.stringify(value)).replace(/[<>\u2028\u2029]/g, (one) => `\\u${one.charCodeAt(0).toString(16).padStart(4, '0')}`);

const PORT = Number(process.env.LOOK_PORT ?? 5205);
/** Not this computer by name, so the page is as insecure as that of the "Same Wi-Fi" link. */
const PLAIN = 'band.test';

/** No sound device is opened, no guitar and no microphone asked for. */
const QUIET = `
  const Real = window.AudioContext;
  window.AudioContext = class extends Real {
    constructor(options) { super({ ...options, latencyHint: 0.06, sinkId: { type: 'none' } }); }
  };
  if (!new URLSearchParams(location.search).has('guitar') && 'requestMIDIAccess' in navigator) {
    navigator.requestMIDIAccess = () => Promise.reject(new DOMException('not in tests', 'NotAllowedError'));
  }
  Object.defineProperty(navigator, 'mediaDevices', { value: undefined });
`;

/** In a guest's page: the host is in the test, at the other end of `toHost`. */
const TO_THE_HOST = `
  window.WebSocket = class {
    readyState = 0;
    bufferedAmount = 0;
    constructor() {
      window.hostSays = (kind, data) => {
        if (kind === 'open') this.readyState = 1;
        if (kind === 'close') this.readyState = 3;
        this['on' + kind]?.(new MessageEvent(kind, { data }));
      };
      toHost('');
    }
    send(text) { toHost(text); }
    close() { this.readyState = 3; }
  };
`;

type Params = Record<string, unknown>;
interface Message {
  id?: number;
  method?: string;
  sessionId?: string;
  params: Params;
  result?: Params;
  error?: { message: string };
}

export class Page {
  /** Complaints of the page, for a test that wants to see none. */
  readonly errors: string[] = [];
  constructor(
    readonly send: (method: string, params?: Params) => Promise<Params>,
    readonly close: () => Promise<unknown>,
    /** Pages with the same one share what the browser keeps, as two tabs do. */
    readonly profile: string,
  ) {}

  async size(width: number, height: number): Promise<void> {
    await this.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
    await this.rest();
  }
  /** The value of an expression in the page, once it is there if it is a promise. */
  async evaluate<T>(expression: string): Promise<T> {
    const answer = await this.send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true, userGesture: true });
    const { result, exceptionDetails } = answer as { result: { value: T }; exceptionDetails?: { exception?: { description: string }; text: string } };
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  }
  async until(expression: string, ms = 30_000): Promise<void> {
    const end = Date.now() + ms;
    while (Date.now() < end) {
      if (await this.evaluate<boolean>(`Boolean(${expression})`).catch(() => false)) return;
      await new Promise((resolve) => setTimeout(resolve, 40));
    }
    const text = await this.evaluate<string>('document.body.innerText').catch(() => '');
    throw new Error(`This never came true: ${expression}\n${this.errors.join('\n')}\n${text}`);
  }
  /** Until React has drawn and the page has laid itself out. */
  rest = (): Promise<unknown> => this.evaluate('new Promise((done) => setTimeout(() => requestAnimationFrame(() => requestAnimationFrame(done)), 60))');

  has = (selector: string): Promise<boolean> => this.evaluate(`Boolean(document.querySelector(${JSON.stringify(selector)})?.getClientRects().length)`);
  text = (selector: string): Promise<string | null> =>
    this.evaluate(`document.querySelector(${JSON.stringify(selector)})?.innerText.replace(/\\s+/g, ' ').trim() ?? null`);

  /** A click in the middle of something, which fails when anything lies over it. */
  async tap(selector: string): Promise<void> {
    const at = await this.evaluate<[number, number, string | null]>(`(() => {
      const element = document.querySelector(${JSON.stringify(selector)});
      if (!element) return [0, 0, 'nothing like it'];
      const { x, y, width, height } = element.getBoundingClientRect();
      const top = document.elementFromPoint(x + width / 2, y + height / 2);
      const isFree = element.contains(top) || top?.contains(element);
      return [x + width / 2, y + height / 2, isFree ? null : top?.outerHTML.slice(0, 120) ?? 'the edge of the window'];
    })()`);
    if (at[2] !== null) throw new Error(`Cannot tap ${selector}, because of ${at[2]}`);
    await this.click(at[0], at[1]);
  }
  async click(x: number, y: number): Promise<void> {
    const at = { x, y, button: 'left', clickCount: 1 };
    await this.send('Input.dispatchMouseEvent', { type: 'mousePressed', buttons: 1, ...at });
    await this.send('Input.dispatchMouseEvent', { type: 'mouseReleased', buttons: 0, ...at });
    await this.rest();
  }
  /** The words on it, or what is read aloud for it. */
  press(words: string): Promise<void> {
    const mark = `[...document.querySelectorAll('button, [role=radio], [role=menuitemradio]')]
      .find((one) => one.getClientRects().length && [one.ariaLabel, one.innerText?.trim()].includes(${JSON.stringify(words)}))`;
    return this.evaluate(`${mark}?.setAttribute('data-look', '')`)
      .then(() => this.tap('[data-look]'))
      .finally(() => this.evaluate(`document.querySelectorAll('[data-look]').forEach((one) => one.removeAttribute('data-look'))`));
  }
  /** `held`: Shift or Ctrl, which go down first. */
  async key(key: string, held?: 'shift' | 'ctrl'): Promise<void> {
    const codes: Record<string, number> = { Backspace: 8, Tab: 9, Enter: 13, Escape: 27, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, Delete: 46 };
    const text = key === 'Enter' ? '\r' : key.length === 1 && held !== 'ctrl' ? key : undefined;
    const code = /^\d$/.test(key) ? `Digit${key}` : key.length === 1 ? `Key${key.toUpperCase()}` : key;
    const modifiers = held === 'shift' ? 8 : held === 'ctrl' ? 2 : 0;
    const event = { key, code, modifiers, windowsVirtualKeyCode: codes[key] ?? key.toUpperCase().charCodeAt(0) };
    await this.send('Input.dispatchKeyEvent', { type: text ? 'keyDown' : 'rawKeyDown', text, ...event });
    await this.send('Input.dispatchKeyEvent', { type: 'keyUp', ...event });
    await this.rest();
  }
  /** Fingers going down, moving or lifting; `at` are those that touch now. */
  async fingers(type: 'touchStart' | 'touchMove' | 'touchEnd', at: readonly (readonly [number, number])[]): Promise<void> {
    await this.send('Input.dispatchTouchEvent', { type, touchPoints: at.map(([x, y], id) => ({ x, y, id })) });
  }
  async type(text: string): Promise<void> {
    await this.send('Input.insertText', { text });
    await this.rest();
  }
  /** Wait for the previous song to save and the template to appear before using its tracks. */
  async openSlowSoul(): Promise<void> {
    if (!(await this.evaluate<boolean>("studio.replaceSong({ type: 'newProject', template: 'slowSoul' })"))) {
      throw new Error('Could not open the Slow soul template');
    }
    await this.rest();
  }
}

interface GuestOptions {
  /** Through the "Same Wi-Fi" link: a plain address, no sound in this browser, no guitar. */
  plain?: boolean;
  size?: [number, number];
  host?: PretendHost;
}

/** The dev server and the browser, for all tests of a file. */
export class Look {
  #server!: ViteDevServer;
  #stop!: () => Promise<void>;
  #send!: (method: string, params?: Params, sessionId?: string) => Promise<Params>;
  #listeners = new Set<(message: Message) => void>();

  static async start(): Promise<Look> {
    const look = new Look();
    look.#server = await createServer({ server: { port: PORT, host: '127.0.0.1', allowedHosts: [PLAIN] }, logLevel: 'error' });
    await look.#server.listen();
    await look.#launch();
    return look;
  }

  async #launch(): Promise<void> {
    const profile = mkdtempSync(join(tmpdir(), 'roadie-look-'));
    const child = spawn(browserPath!, [
      '--headless=new', '--mute-audio', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--no-first-run',
      '--no-default-browser-check', '--disable-extensions', '--disable-background-networking', '--disable-sync',
      `--host-resolver-rules=MAP ${PLAIN} 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`, 'about:blank',
    ], { stdio: ['ignore', 'ignore', 'pipe'] });
    const address = await new Promise<string>((resolve, reject) => {
      let said = '';
      child.stderr!.setEncoding('utf8').on('data', (text: string) => {
        said += text;
        const found = /DevTools listening on (ws:\S+)/.exec(said);
        if (found) resolve(found[1]!);
      });
      child.on('exit', () => reject(new Error(`The browser ended at once: ${said}`)));
    });
    const socket = new WebSocket(address);
    await new Promise((resolve) => (socket.onopen = resolve));
    const waiting = new Map<number, (message: Message) => void>();
    let ids = 0;
    socket.onmessage = ({ data }) => {
      const message = JSON.parse(data as string) as Message;
      if (message.id === undefined) return this.#listeners.forEach((listener) => listener(message));
      const answer = waiting.get(message.id);
      if (typeof answer === 'function') answer(message);
    };
    this.#send = (method, params = {}, sessionId) =>
      new Promise((resolve, reject) => {
        const id = ++ids;
        waiting.set(id, ({ result, error }) => {
          waiting.delete(id);
          if (error) reject(new Error(`${method}: ${error.message}`));
          else resolve(result!);
        });
        socket.send(JSON.stringify({ id, method, params, sessionId }));
      });
    this.#stop = async () => {
      const over = new Promise((resolve) => child.on('exit', resolve));
      void this.#send('Browser.close').catch(() => {});
      await Promise.race([over, new Promise((resolve) => setTimeout(resolve, 3000))]);
      child.kill();
      rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    };
  }

  async stop(): Promise<void> {
    await this.#stop?.();
    await this.#server?.close();
  }

  /** A page of its own, with storage that nobody else sees, or with that of another one. */
  async #open(before: string, hear?: (page: Page, text: string) => void, profile?: string): Promise<Page> {
    const browserContextId = profile ?? ((await this.#send('Target.createBrowserContext')) as { browserContextId: string }).browserContextId;
    const { targetId } = await this.#send('Target.createTarget', {
      url: 'about:blank',
      browserContextId,
      // Nothing is drawn in a tab that is behind another one.
      ...(profile !== undefined && { newWindow: true }),
    });
    const { sessionId } = (await this.#send('Target.attachToTarget', { targetId, flatten: true })) as { sessionId: string };
    const page = new Page(
      (method, params) => this.#send(method, params, sessionId),
      () => (profile === undefined ? this.#send('Target.disposeBrowserContext', { browserContextId }) : this.#send('Target.closeTarget', { targetId })),
      browserContextId,
    );
    this.#listeners.add(({ method, params, sessionId: from }) => {
      if (from !== sessionId) return;
      if (method === 'Runtime.bindingCalled') hear?.(page, params.payload as string);
      if (method === 'Runtime.exceptionThrown') page.errors.push(JSON.stringify(params.exceptionDetails));
    });
    await page.send('Page.enable');
    await page.send('Runtime.enable');
    if (hear) await page.send('Runtime.addBinding', { name: 'toHost' });
    await page.send('Page.addScriptToEvaluateOnNewDocument', { source: QUIET + before });
    return page;
  }

  /** The app with a song of one's own, after the first tap. `query` is for the pretend guitar, `profile` for a second tab. */
  async home({ size = [1536, 864], query = '', profile }: { size?: [number, number]; query?: string; profile?: string } = {}): Promise<Page> {
    const page = await this.#open('', undefined, profile);
    await page.size(...size);
    await page.send('Page.navigate', { url: `http://127.0.0.1:${this.#port}/${query}` });
    await page.until('window.studio && document.querySelector(".start-button")');
    await page.tap('.start-button');
    await page.until('!document.querySelector(".start-screen")');
    return page;
  }

  /** The app of somebody who has been let into the session of a pretend host. */
  async guest({ plain = false, size = [1536, 864], host = new PretendHost() }: GuestOptions = {}): Promise<Page> {
    // Its sockets are for guests in this process.
    vi.unstubAllGlobals();
    let line: Line | null = null;
    const page = await this.#open(TO_THE_HOST, (guest, text) => {
      if (text) return line?.send(text);
      line = host.line = new Line(host);
      const say = (kind: string) => (event: Event) => {
        const data = JSON.stringify(event instanceof MessageEvent ? event.data : (event as Partial<MessageEvent>).data ?? null);
        guest.evaluate(`hostSays('${kind}', ${data})`).catch(() => {});
      };
      line.onopen = say('open');
      line.onmessage = say('message');
      line.onclose = say('close');
    });
    await page.size(...size);
    await page.send('Page.navigate', { url: `http://${plain ? PLAIN : '127.0.0.1'}:${this.#port}/#join=${SECRET}` });
    await page.until('window.studio && document.querySelector(".door input")');
    await page.tap('.door input');
    await page.type('Ana');
    await page.key('Enter');
    await page.until('studio.jam.state === "joined" && document.querySelector(".second-row")');
    await page.rest();
    return page;
  }

  get #port(): number {
    return this.#server.config.server.port;
  }
}
