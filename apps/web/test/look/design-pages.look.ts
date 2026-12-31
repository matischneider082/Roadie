/**
 * gear/ and design/ on the website, which src/design makes: what fits, what a finger and the Tab key reach, and what is
 * left without the script or with the colours of the system. They are built as for site/build.mjs. That puts its header
 * and footer around them; here they stand alone, with the same style sheets and as strict a policy.
 *
 *     npm run test:look
 */
import { execFileSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import { tmpdir } from 'node:os';
import { extname, join } from 'node:path';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { CABS_HISTORY, INSTRUMENTS } from '../../src/ui/showroom/catalog';
import { GUITARS } from '../../src/ui/showroom/guitars';
import { browserPath, Look, type Page } from './browser';

type Size = [width: number, height: number];
const COMPUTER: Size = [1280, 800];
const LOW: Size = [1280, 540];
const TABLET: Size = [820, 1180];
const PHONE: Size = [390, 844];
const LANDSCAPE: Size = [844, 390];
const NARROW: Size = [320, 640];

/** In the page: whether something is in the window, with nothing over its middle. */
const IN_SIGHT = `((one) => {
  const [box] = one.getClientRects();
  if (!box) return false;
  const at = document.elementFromPoint((box.left + box.right) / 2, (box.top + box.bottom) / 2);
  return box.left >= 0 && box.right <= innerWidth + 1 && box.top >= 0 && box.bottom <= innerHeight + 1 && !!at && (one.contains(at) || at.contains(one));
})`;
const TO_KINDS = `[...document.querySelectorAll('nav[aria-label="Kinds of gear"] a[href^="#"]')]`;

const web = join(import.meta.dirname, '../..');
const site = join(web, '../../site');
const TYPES: Record<string, string> = { '.css': 'text/css', '.js': 'text/javascript', '.webp': 'image/webp', '.woff2': 'font/woff2' };

/** `front` is only the part of the front page that is about gear. */
type Name = 'gear' | 'design' | 'front';

/** Between the header and the footer of the website, with links from its top. */
const whole = (name: Name, built: string) => `<!doctype html>
<html lang="en" data-astryx-theme="roadie">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light dark">
<title>${name}</title>
${['style', 'roadie', made(name)].map((sheet) => `<link rel="stylesheet" href="/assets/${sheet}.css">`).join('\n')}
${name === 'design' ? '<script type="module" src="/assets/design.js"></script>' : ''}
</head>
<body class="${name}">
<header class="bar"><a class="home" href="/">Roadie</a></header>
${name === 'front' ? '<main>' : ''}
${readFileSync(join(built, `${made(name)}.html`), 'utf8').replace(/ (src|href)="(?!https?:|#)/g, ' $1="/')}
</body>
</html>`;

/** What the build calls it. */
const made = (name: Name) => (name === 'front' ? 'front-gear' : name);

/** Where site/build.mjs would take it from. */
function sourceOf(path: string, built: string): string {
  if (path === '/assets/roadie.css') return join(web, 'src/design/theme/roadie.css');
  const own = join(site, path);
  return existsSync(own) ? own : join(built, path.replace('/assets/', ''));
}

function serve(built: string): Promise<Server> {
  const server = createServer(({ url }, answer) => {
    const path = new URL(url!, 'http://x').pathname;
    const name = /^\/(gear|design|front)\/$/.exec(path)?.[1] as Name | undefined;
    const file = sourceOf(path, built);
    if (!name && (path.includes('..') || !TYPES[extname(path)] || !existsSync(file))) return answer.writeHead(404).end();
    answer.writeHead(200, { 'Content-Type': name ? 'text/html' : TYPES[extname(path)], 'Content-Security-Policy': "default-src 'self'" });
    answer.end(name ? whole(name, built) : readFileSync(file));
  });
  return new Promise((resolve) => server.listen(0, '127.0.0.1', () => resolve(server)));
}

describe.skipIf(!browserPath)('the pages of the website about gear and design', () => {
  let built: string;
  let server: Server;
  let look: Look;
  let page: Page;

  beforeAll(async () => {
    // Before the build, as for whoever has the app open while the website is made. The app has to come up afterwards.
    look = await Look.start();
    built = mkdtempSync(join(tmpdir(), 'roadie-pages-'));
    // Vitest says "test" here, and React would then come as for its own developers.
    const { NODE_ENV: _, ...env } = process.env;
    const vite = ['node_modules/vite/bin/vite.js', 'build', '--config', 'vite.site.config.ts', '--outDir', built, '--emptyOutDir', '--logLevel', 'error'];
    execFileSync(process.execPath, vite, { cwd: web, env, stdio: ['ignore', 'ignore', 'inherit'] });
    server = await serve(built);
    page = await look.home();
    await page.send('Network.enable');
  }, 180_000);
  afterAll(async () => {
    await look?.stop();
    server?.close();
    if (built) rmSync(built, { recursive: true, force: true });
  }, 30_000);
  afterEach(() => expect(page.errors.splice(0)).toEqual([]));

  /** `forced` are the high-contrast colours of the system, and `lost` is a file that does not arrive. */
  const visit = async (name: Name, size: Size, { forced = false, lost = [] as string[] } = {}) => {
    const { port } = server.address() as AddressInfo;
    const features = [
      // Jumps arrive at once.
      { name: 'prefers-reduced-motion', value: 'reduce' },
      { name: 'forced-colors', value: forced ? 'active' : 'none' },
    ];
    await page.send('Emulation.setEmulatedMedia', { features });
    await page.send('Network.setBlockedURLs', { urls: lost });
    await page.send('Page.navigate', { url: 'about:blank' });
    await page.send('Page.navigate', { url: `http://127.0.0.1:${port}/${name}/` });
    await page.until(`document.readyState === 'complete' && location.pathname === '/${name}/'`);
    await page.evaluate('document.fonts.ready.then(() => {})');
    await page.size(...size);
  };
  /** The same question in windows of several sizes. */
  const inEach = async <T>(sizes: readonly Size[], ask: string): Promise<Record<string, T>> => {
    const answers: Record<string, T> = {};
    for (const size of sizes) {
      await page.size(...size);
      answers[size.join(' × ')] = await page.evaluate<T>(ask);
    }
    return answers;
  };
  const nowhere = (sizes: readonly Size[]) => Object.fromEntries(sizes.map((size) => [size.join(' × '), []]));
  /** From the top of the page to its end with the Tab key: each stop, and whether a player sees it there. */
  const walk = async () => {
    const tab = { key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9 };
    const stops: { name: string; seen: boolean }[] = [];
    for (;;) {
      for (const type of ['rawKeyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, ...tab });
      const stop = await page.evaluate<{ name: string; seen: boolean } | null>(`(() => {
        const one = document.activeElement;
        return one && one !== document.body ? { name: one.ariaLabel ?? one.innerText.trim(), seen: ${IN_SIGHT}(one) } : null;
      })()`);
      if (!stop) return stops;
      stops.push(stop);
      if (stops.length > 200) throw new Error('The Tab key never comes to the end of the page');
    }
  };

  it('keeps every part of the amplifier to try on its case', async () => {
    const sizes: Size[] = [NARROW, PHONE, [700, 900], [799, 1000], LANDSCAPE, LOW, COMPUTER];
    await visit('design', COMPUTER);
    const astray = await inEach<string[]>(
      sizes,
      `(() => {
        const box = (one) => one.getBoundingClientRect();
        const front = document.querySelector('#live-amp .amp-front');
        const parts = [...front.querySelectorAll('.knob, .board-valves, .footswitch')];
        const called = (one) => one.querySelector('[role=slider]')?.ariaLabel ?? one.getAttribute('class').trim();
        const holds = (a, b) => b.left >= a.left - 1 && b.right <= a.right + 1 && b.top >= a.top - 1 && b.bottom <= a.bottom + 1;
        const meets = (a, b) => a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1;
        return parts.flatMap((one, i) => [
          ...(holds(box(front), box(one)) ? [] : [called(one) + ' is off the case']),
          ...parts.slice(i + 1).filter((other) => meets(box(one), box(other))).map((other) => called(one) + ' lies over ' + called(other)),
        ]);
      })()`,
    );
    expect(astray).toEqual(nowhere(sizes));
  }, 60_000);

  it.each([
    ['gear', '#cabinets'],
    ['design', '#type'],
  ] as const)('shows every cell of the table on %s/ in every window', async (name, part) => {
    const sizes: Size[] = [NARROW, PHONE, [768, 1024], TABLET, LANDSCAPE, [1024, 768], COMPUTER];
    await visit(name, COMPUTER);
    const cut = await inEach<string[]>(
      sizes,
      `[...document.querySelectorAll('${part} :is(th, td)')]
        .filter((one) => one.checkVisibility())
        .filter((one) => {
          const frame = one.closest('[role=group]').getBoundingClientRect();
          const words = document.createTreeWalker(one, NodeFilter.SHOW_TEXT);
          const range = document.createRange();
          while (words.nextNode()) {
            // What is only read out has a box of one pixel.
            if (words.currentNode.parentElement.getBoundingClientRect().width < 2) continue;
            range.selectNodeContents(words.currentNode);
            const { left, right } = range.getBoundingClientRect();
            if (left < Math.max(0, frame.left) - 1 || right > Math.min(innerWidth, frame.right) + 1) return true;
          }
        })
        .map((one) => one.innerText.trim())`,
    );
    expect(cut).toEqual(nowhere(sizes));
  }, 60_000);

  it.each([
    ['gear', INSTRUMENTS.length + CABS_HISTORY.length],
    ['design', 10],
  ] as const)('shows where the Tab key is on %s/ in the narrowest window', async (name, least) => {
    await visit(name, NARROW);
    const stops = await walk();
    expect(stops.length).toBeGreaterThan(least);
    expect(stops.filter(({ seen }) => !seen).map((stop) => stop.name)).toEqual([]);
  }, 60_000);

  it.each(['gear', 'design', 'front'] as const)('leaves a finger room on every link and choice of %s/', async (name) => {
    const sizes: Size[] = [NARROW, PHONE, [768, 1024], COMPUTER];
    await visit(name, COMPUTER);
    const tight = await inEach<string[]>(
      sizes,
      `(() => {
        const targets = [...document.querySelectorAll('main :is(a, label)')].filter((one) => one.getClientRects().length);
        const boxes = targets.map((one) => [one.innerText.trim() || one.title, [...one.getClientRects()]]);
        const far = (a, b) => Math.max(a.left - b.right, b.left - a.right, a.top - b.bottom, b.top - a.bottom);
        return boxes.flatMap(([name, box], i) => [
          ...(box.some(({ height }) => height < 47.5) ? [name + ' is too low'] : []),
          ...boxes.slice(i + 1).filter(([, other]) => box.some((a) => other.some((b) => far(a, b) < 7.5))).map(([other]) => name + ' is too close to ' + other),
        ]);
      })()`,
    );
    expect(tight).toEqual(nowhere(sizes));
  }, 60_000);

  it.each(['gear', 'design'] as const)('keeps the sign of a link to another website at its last word on %s/', async (name) => {
    const sizes: Size[] = [NARROW, PHONE, [768, 1024], LANDSCAPE, COMPUTER];
    await visit(name, COMPUTER);
    const astray = await inEach<string[]>(
      sizes,
      `[...document.querySelectorAll('main a[target=_blank]')]
        .filter((one) => {
          const words = document.createRange();
          words.selectNodeContents(one.firstElementChild);
          const last = [...words.getClientRects()].at(-1);
          const sign = one.querySelector('svg').getBoundingClientRect();
          return sign.left < last.right - 1 || sign.left > last.right + 16 || sign.top < last.top || sign.bottom > last.bottom;
        })
        .map((one) => one.firstElementChild.innerText)`,
    );
    expect(astray).toEqual(nowhere(sizes));
  }, 60_000);

  it.each([COMPUTER, LOW, TABLET, PHONE, LANDSCAPE, NARROW])('leads to every kind of gear, and from there to the others, at %i × %i', async (...size) => {
    await visit('gear', size);
    const kinds = await page.evaluate<string[]>(`${TO_KINDS}.map(({ hash }) => hash)`);
    expect(kinds.length).toBeGreaterThan(6);
    for (const kind of kinds) {
      await page.evaluate(`document.querySelector('nav a[href="${kind}"]').scrollIntoView({ block: 'center' })`);
      await page.tap(`nav a[href="${kind}"]`);
      const found = await page.evaluate(`({
        title: ${IN_SIGHT}(document.querySelector('${kind} h2')),
        others: [...${TO_KINDS}, ...document.querySelectorAll('a[href="#kinds"]')].some(${IN_SIGHT}),
        app: [...document.querySelectorAll('main a[href$="/play/"]')].some(${IN_SIGHT}),
      })`);
      expect(found, kind).toEqual({ title: true, others: true, app: true });
    }
  }, 60_000);

  it('underlines the kind that is on the screen, in the list that stays there', async ({ skip }) => {
    await visit('gear', COMPUTER);
    skip(!(await page.evaluate<boolean>(`CSS.supports('scroll-target-group', 'auto')`)), 'This browser does not tell a list of links where the page is.');
    const underlined = () => page.evaluate<string[]>(`${TO_KINDS}.filter((one) => getComputedStyle(one, '::after').borderBottomStyle === 'solid').map(({ hash }) => hash)`);
    for (const kind of ['#horns', '#guitars', '#cabinets']) {
      await page.tap(`nav a[href="${kind}"]`);
      expect(await underlined()).toEqual([kind]);
    }
  });

  it('leads back to the menu from the end of the page', async () => {
    await visit('gear', PHONE);
    await page.evaluate(`document.querySelector('main a[href="#top"]').scrollIntoView({ block: 'center' })`);
    await page.tap('main a[href="#top"]');
    expect(await page.evaluate('scrollY')).toBe(0);
  });

  it('shows a guitar in the finish that is chosen, with a finger and with the arrow keys', async () => {
    const { id, name, finishes } = GUITARS[0]!;
    await visit('gear', PHONE);
    const worn = () =>
      page.evaluate<string[]>(`(() => {
        const pictures = [...document.querySelectorAll('#guitars img[src*="/${id}-"]')].filter((one) => one.checkVisibility({ visibilityProperty: true }));
        return [...pictures.map(({ alt }) => alt), document.querySelector('#guitars [role=radiogroup]').innerText.replace(/\\s+/g, ' ').trim()];
      })()`);
    const as = (i: number) => [`${name} in ${finishes[i]!.name.toLowerCase()}`, `Finish ${finishes[i]!.name}`];
    expect(await worn()).toEqual(as(0));
    const last = `#guitars input[aria-label="${finishes[2]!.name}"]`;
    await page.evaluate(`document.querySelector('${last}').scrollIntoView({ block: 'center' })`);
    await page.tap(last);
    expect(await worn()).toEqual(as(2));
    await page.key('ArrowUp');
    expect(await worn()).toEqual(as(1));
  });

  it('has a guitar in its other finishes before one of them is chosen', async () => {
    await visit('gear', PHONE);
    await page.evaluate(`document.querySelector('#guitars .gear-card').scrollIntoView()`);
    await page.until(`[...document.querySelectorAll('#guitars .gear-card:first-child .gear-picture')].every(({ naturalWidth }) => naturalWidth > 0)`, 3_000);
  });

  it('sets the bars of a row at one height, and leaves no card alone in the last row of a computer', async () => {
    await visit('gear', COMPUTER);
    const rows = await page.evaluate<{ kind: string; cards: number; heights: number }[]>(`[...document.querySelectorAll('section.part')].flatMap(({ id, children }) => {
      const cards = [...children].flatMap((one) => [...one.querySelectorAll('.gear-card')]);
      const rows = Map.groupBy(cards, (card) => Math.round(card.getBoundingClientRect().top));
      return [...rows.values()].map((row) => ({ kind: id, cards: row.length, heights: new Set(row.map((card) => Math.round(card.querySelector('.gear-tone').getBoundingClientRect().top))).size }));
    })`);
    expect(rows.length).toBeGreaterThan(12);
    expect(rows.filter(({ heights }) => heights > 1)).toEqual([]);
    expect(rows.filter(({ kind, cards }, i) => cards === 1 && rows[i + 1]?.kind !== kind)).toEqual([]);
  });

  it('reads the bars out as names with numbers, and not as something that still loads', async () => {
    await visit('gear', COMPUTER);
    const { nodes } = (await page.send('Accessibility.getFullAXTree')) as { nodes: { ignored: boolean; role?: { value: string }; name?: { value: string } }[] };
    const read = nodes.filter(({ ignored }) => !ignored).map(({ role, name }) => `${role?.value} ${name?.value ?? ''}`.trim());
    expect(read.filter((one) => one.startsWith('progress'))).toEqual([]);
    expect(read.filter((one) => one === 'list Tone comparison').length).toBeGreaterThan(INSTRUMENTS.length);
  });

  it('shows its buttons as samples, which nobody can press', async () => {
    await visit('design', COMPUTER);
    const names = (await walk()).map(({ name }) => name);
    expect(names).toContain('Gain');
    expect(names.filter((name) => ['Let in', 'Not now', 'Copy the link'].includes(name))).toEqual([]);
  });

  it('asks nobody to drag a knob until its script is there', async () => {
    await visit('design', COMPUTER, { lost: ['*/assets/design.js'] });
    expect(await page.text('#controls')).toContain('need JavaScript');
    expect(await page.text('#controls')).not.toContain('Drag a knob');
    await visit('design', COMPUTER);
    await page.until('!document.querySelector("#live-amp").inert');
    expect(await page.text('#controls')).not.toContain('need JavaScript');
    expect(await page.text('#controls')).toContain('Drag a knob');
  });

  it('shows its colours, and says them, where the system has colours of its own', async () => {
    await visit('design', COMPUTER, { forced: true });
    const samples = await page.evaluate<{ shown: string; said: string }[]>(`[...document.querySelectorAll('#colour li')].map((one) => ({
      shown: '#' + getComputedStyle(one.firstElementChild).backgroundColor.match(/\\d+/g).slice(0, 3).map((part) => Number(part).toString(16).padStart(2, '0')).join(''),
      said: one.innerText,
    }))`);
    expect(samples.length).toBeGreaterThan(20);
    expect(new Set(samples.map(({ shown }) => shown)).size).toBeGreaterThan(18);
    for (const { shown, said } of samples) expect(said).toContain(shown);
  });
});
