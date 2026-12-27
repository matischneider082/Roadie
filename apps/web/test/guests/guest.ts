/** One guest: a browser with a window of its own, and everything a person would see, hear and touch there. */
import { existsSync } from 'node:fs';
import { chromium, devices, firefox, webkit, type Browser, type BrowserContextOptions, type Page } from 'playwright-core';
import type { GuestMsg, HostMsg } from '../../src/core/jam/messages';
import type { Host } from './host';
import { homeAddress, Wire } from './wire';

export type Kind = 'chromium' | 'firefox' | 'webkit';
const KINDS = { chromium, firefox, webkit };

/** Those that are installed, or those that `GUEST_BROWSERS` asks for, which then have to be there. */
export const browsers: readonly Kind[] =
  (process.env.GUEST_BROWSERS?.split(',') as Kind[] | undefined) ??
  (Object.keys(KINDS) as Kind[]).filter((kind) => existsSync(KINDS[kind].executablePath()));

/** Sound is made and measured but not played. */
const LAUNCH = {
  chromium: { args: ['--mute-audio'] },
  // It would otherwise wait for a click it can see. Playwright's clicks count, taps do not everywhere.
  firefox: { firefoxUserPrefs: { 'media.volume_scale': '0.0' } },
  webkit: {},
};

export type Shape = 'laptop' | 'phone';

/** Listens at the page's loudspeaker. */
const EARS = `(() => {
  const ears = [];
  const contexts = [];
  const { connect } = AudioNode.prototype;
  AudioNode.prototype.connect = function (to, ...rest) {
    if (to instanceof AudioDestinationNode) {
      const ear = new AnalyserNode(this.context, { fftSize: 32768 });
      connect.call(this, ear);
      ears.push(ear);
      contexts.push(this.context);
    }
    return connect.call(this, to, ...rest);
  };
  /** What the browser says about when its sound is heard, for when something is off. */
  window.speaker = () => {
    const context = contexts.at(-1);
    if (!context) return 'none';
    const skipPulse = /\\bLinux\\b/i.test(navigator.userAgent) && !/\\bAndroid\\b/i.test(navigator.userAgent) && /\\bFirefox\\//i.test(navigator.userAgent);
    const { state, currentTime, baseLatency, sampleRate } = context;
    const outputLatency = skipPulse ? undefined : context.outputLatency;
    const { contextTime, performanceTime } = skipPulse ? {} : (context.getOutputTimestamp?.() ?? {});
    return JSON.stringify({ state, now: performance.now(), currentTime, contextTime, performanceTime, baseLatency, outputLatency, sampleRate });
  };
  const touches = [];
  for (const type of ['mousemove', 'mousedown', 'mouseup', 'touchstart', 'touchend', 'click', 'submit', 'input']) {
    window.addEventListener(type, ({ target, clientX, clientY }) => {
      touches.push([Math.round(performance.now()), type, target.tagName, target.textContent?.slice(0, 12), clientX, clientY].join(' '));
    }, true);
  }
  /** What arrived here of the clicks, for when something is off. */
  window.touches = () => touches.slice(-12);
  /** The largest sample of the last two thirds of a second. */
  window.loudness = () => {
    const ear = ears.at(-1);
    if (!ear) return -1;
    const samples = new Float32Array(ear.fftSize);
    ear.getFloatTimeDomainData(samples);
    return samples.reduce((most, one) => Math.max(most, Math.abs(one)), 0);
  };
})()`;

/** What browsers say themselves when a connection breaks, and about a page that is not encrypted. */
const EXPECTED = /WebSocket|wss?:\/\/|Cross-Origin-Opener-Policy/i;
/** The recordings of instruments are not in the repository. The page can do without, but WebKit mentions it here. */
const RECORDING = /\/instruments\/[a-z0-9-]+\.rhpack$/;
/** To take a picture in WebKit, Playwright adds a style of its own, and the page's rules rightly refuse it. */
const PICTURE_STYLE = /^Refused to apply a stylesheet/;

type Notes = Extract<HostMsg, { type: 'notes' }>;
export interface Heard {
  player: number;
  track: number;
  key: number;
}

export class Guest {
  readonly errors: string[] = [];
  /** The beginning of every note of others that arrived, in order. */
  readonly heard: Heard[] = [];
  sockets = 0;
  #posing = false;
  /** When which run of the song began here, and to which one the notes played here were said to belong. */
  readonly runs: string[] = [];

  private constructor(
    readonly name: string,
    readonly kind: Kind,
    readonly shape: Shape,
    /** The song sounds in this browser, not only at the host's. */
    readonly hasSound: boolean,
    readonly page: Page,
    readonly wire: Wire,
    readonly host: Host,
  ) {
    page.on('pageerror', (error) => this.errors.push(`${error.name}: ${error.message}`));
    page.on('console', (message) => {
      const [text, { url }] = [message.text(), message.location()];
      if (message.type() !== 'error' || EXPECTED.test(text) || RECORDING.test(url)) return;
      if (this.#posing && PICTURE_STYLE.test(text)) return;
      this.errors.push(`${text} ${url}`.trim());
    });
    page.on('websocket', (socket) => {
      this.sockets++;
      socket.on('framesent', ({ payload }) => {
        const message = JSON.parse(String(payload)) as GuestMsg;
        if (message.type !== 'notes' || !message.notes.some(({ ev }) => ev.type === 'on')) return;
        this.runs.push(`${Date.now() % 1e6} plays in ${message.run} at ${message.notes[0]!.tick.toFixed()}`);
      });
      socket.on('framereceived', ({ payload }) => {
        const message = JSON.parse(String(payload)) as HostMsg;
        if (message.type === 'transport') {
          const { run, state, tick } = message.transport;
          this.runs.push(`${Date.now() % 1e6} ${state} in ${run} at ${tick.toFixed()}`);
        }
        if (message.type !== 'notes') return;
        const { player, track, notes } = message as Notes;
        for (const { ev } of notes) if (ev.type === 'on') this.heard.push({ player, track, key: ev.key });
      });
    });
  }

  static async open(host: Host, who: { name: string; kind: Kind; shape: Shape; hasSound: boolean }): Promise<Guest> {
    const { name, kind, shape, hasSound } = who;
    const wire = await Wire.to(host.now.link!, hasSound ? undefined : homeAddress());
    // Everybody has their own. Of two windows of one Firefox that are clicked at the same moment, one gets both clicks.
    const browser = await launch(kind);
    const context = await browser.newContext(looks(kind, shape));
    await context.addInitScript(EARS);
    const page = await context.newPage();
    page.setDefaultTimeout(20_000);
    const guest = new Guest(name, kind, shape, hasSound, page, wire, host);
    await page.goto(wire.link(host.now.link!));
    return guest;
  }

  /** With a finger on a phone, else with the mouse. */
  async touch(selector: string, position?: { x: number; y: number }): Promise<void> {
    const one = this.page.locator(selector);
    await (this.shape === 'phone' ? one.tap({ position }) : one.click({ position }));
  }
  press(words: string): Promise<void> {
    return this.touch(`role=button[name="${words}"]`);
  }
  see(text: string): Promise<void> {
    return this.page.getByText(text).first().waitFor();
  }

  /** Until an expression is true in the page. Playwright's own way of waiting is against the page's policy. */
  async until(expression: string, ms = 15_000): Promise<void> {
    const end = Date.now() + ms;
    while (!(await this.page.evaluate<boolean>(expression))) {
      if (Date.now() > end) throw new Error(`This never came true for ${this.name} in ${this.kind}: ${expression}`);
      await new Promise((resolve) => setTimeout(resolve, 40));
    }
  }

  async knock(): Promise<void> {
    await this.page.getByLabel('Your name').fill(this.name);
    await this.press('Join');
  }

  /** Until the page shows an instrument and, where there is sound, makes it. */
  async isIn(people: number): Promise<void> {
    await this.page.locator(`.people[aria-label^="${people} people"]`).waitFor();
    await this.page.locator('.surface canvas.neck').waitFor();
    if (this.hasSound) await this.until('loudness() >= 0');
  }

  get player(): Host['now']['players'][number] {
    return this.host.player(this.name);
  }

  /** Touch the middle string of the neck, or a white key. */
  async play(): Promise<void> {
    const box = (await this.page.locator('.surface canvas.neck').boundingBox())!;
    await this.touch('.surface canvas.neck', { x: box.width * 0.4, y: box.height * 0.6 });
  }

  /** The song or another player sounds here. */
  async hears(isLoud = true): Promise<void> {
    await this.until(`loudness() ${isLoud ? '> 0.003' : '< 0.001'}`);
  }

  /** For looking at it oneself, when `GUEST_PICTURES` names a folder. */
  async picture(what: string): Promise<void> {
    const folder = process.env.GUEST_PICTURES;
    if (!folder) return;
    this.#posing = true;
    await this.page.screenshot({ path: `${folder}/${this.kind}-${this.shape}-${what}.png` }).catch(() => {});
    this.#posing = false;
  }

  /** Its name and version. */
  get browser(): string {
    return `${this.kind} ${this.page.context().browser()!.version()}`;
  }

  async close(): Promise<void> {
    await this.page.context().browser()!.close();
    await this.wire.close();
  }
}

function looks(kind: Kind, shape: Shape): BrowserContextOptions {
  if (shape === 'laptop') return { viewport: { width: 1280, height: 760 } };
  if (kind === 'webkit') return devices['iPhone 15'];
  if (kind === 'chromium') return devices['Pixel 7'];
  // Firefox cannot be told that it is a phone, only that it has the size and the touch screen of one.
  return { viewport: { width: 412, height: 839 }, hasTouch: true };
}

/** The way to the host leads through this computer only, whatever proxy the rest of it uses. */
const withoutProxy = () =>
  Object.fromEntries(Object.entries(process.env).filter((one): one is [string, string] => one[1] !== undefined && !/_proxy$/i.test(one[0])));

const launch = (kind: Kind): Promise<Browser> => KINDS[kind].launch({ ...LAUNCH[kind], env: withoutProxy() });
