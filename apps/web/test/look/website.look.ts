/**
 * The website as site/build.mjs makes it: what a visitor finds, reads and reaches on a phone, a tablet and a computer,
 * with a finger, with the Tab key and without the script, and what is said when a file does not arrive. It is built once,
 * from this checkout, into a folder that is thrown away. site/ needs its packages for that: `npm ci` there.
 *
 *     npm run test:look
 */
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readdirSync, readFileSync, rmSync, statSync } from 'node:fs';
import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import { tmpdir } from 'node:os';
import { extname, join } from 'node:path';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { browserPath, Look, type Page } from './browser';

type Size = [width: number, height: number];
const COMPUTER: Size = [1280, 800];
const TABLET: Size = [820, 1180];
const PHONE: Size = [390, 844];
const LANDSCAPE: Size = [844, 390];
const NARROW: Size = [320, 640];

const web = join(import.meta.dirname, '../..');
const root = join(web, '../..');
const TYPES: Record<string, string> = {
  '.html': 'text/html; charset=utf-8', '.css': 'text/css', '.js': 'text/javascript', '.json': 'application/json',
  '.svg': 'image/svg+xml', '.webp': 'image/webp', '.png': 'image/png', '.woff2': 'font/woff2',
};

/** Six notes, three seconds apart, as in site/assets/sounds. A browser may not know the format of those files. */
function sound(): Buffer {
  const rate = 8000;
  const samples = new Int16Array(rate * 18).map((_, i) => (i % (rate * 3) < rate ? 12000 * Math.sin(i / 3) : 0));
  const head = Buffer.alloc(44);
  head.write('RIFF', 0);
  head.writeUInt32LE(36 + samples.byteLength, 4);
  head.write('WAVEfmt ', 8);
  head.writeUInt32LE(16, 16);
  for (const [at, value] of [[20, 1], [22, 1], [32, 2], [34, 16]] as const) head.writeUInt16LE(value, at);
  head.writeUInt32LE(rate, 24);
  head.writeUInt32LE(rate * 2, 28);
  head.write('data', 36);
  head.writeUInt32LE(samples.byteLength, 40);
  return Buffer.concat([head, Buffer.from(samples.buffer)]);
}

describe.skipIf(!browserPath)('the website', { timeout: 60_000 }, () => {
  let built: string;
  let server: Server;
  let look: Look;
  let page: Page;
  /** Paths that do not arrive, paths that wait until the test lets them go, and all that were asked for. */
  const lost = new Set<string>();
  const held = new Map<string, Promise<void>>();
  const asked: string[] = [];

  function serve(): Promise<Server> {
    const notes = sound();
    const made = createServer(async ({ url }, answer) => {
      const path = decodeURI(new URL(url!, 'http://x').pathname);
      asked.push(path);
      await held.get(path);
      if (lost.has(path)) return answer.destroy();
      const file = join(built, path.endsWith('/') ? `${path}index.html` : path);
      const there = !path.includes('..') && statSync(file, { throwIfNoEntry: false })?.isFile();
      const shown = there ? file : join(built, '404.html');
      answer.writeHead(there ? 200 : 404, { 'Content-Type': TYPES[extname(shown)] ?? 'application/octet-stream', 'Cache-Control': 'no-store' });
      answer.end(path.endsWith('.aac') ? notes : readFileSync(shown));
    });
    return new Promise((resolve) => made.listen(0, '127.0.0.1', () => resolve(made)));
  }

  beforeAll(async () => {
    look = await Look.start();
    const folder = mkdtempSync(join(tmpdir(), 'roadie-website-'));
    built = join(folder, 'site');
    // Vitest says "test" here, and React would then come as for its own developers.
    const { NODE_ENV: _, ...env } = process.env;
    const run = (cwd: string, ...words: string[]) => execFileSync(process.execPath, words, { cwd, env, stdio: ['ignore', 'ignore', 'inherit'] });
    const design = join(folder, 'design');
    run(web, 'node_modules/vite/bin/vite.js', 'build', '--config', 'vite.site.config.ts', '--outDir', design, '--emptyOutDir', '--logLevel', 'error');
    // The app is not needed here, and may not have been built. That is all it may complain about.
    run(root, 'site/build.mjs', '--design', design, '--out', built, '--lenient');
    server = await serve();
    page = await look.home();
  }, 240_000);
  afterAll(async () => {
    await look?.stop();
    server?.close();
    if (built) rmSync(join(built, '..'), { recursive: true, force: true });
  }, 30_000);
  afterEach(() => {
    lost.clear();
    held.clear();
    expect(page.errors.splice(0)).toEqual([]);
  });

  /** From now on this file is on its way, until the answer is called. */
  const hold = (path: string) => {
    let arrive!: () => void;
    held.set(path, new Promise((resolve) => (arrive = resolve)));
    return arrive;
  };
  interface How {
    theme?: 'light' | 'dark';
    /** The high-contrast colours of the system. */
    forced?: boolean;
    script?: boolean;
    touch?: boolean;
    /** The address that this one leads on to by itself. */
    to?: string;
  }
  const visit = async (path: string, size: Size = COMPUTER, { theme = 'light', forced = false, script = true, touch = false, to = path }: How = {}) => {
    const features = [
      { name: 'prefers-color-scheme', value: theme },
      { name: 'forced-colors', value: forced ? 'active' : 'none' },
      // Jumps arrive at once.
      { name: 'prefers-reduced-motion', value: 'reduce' },
    ];
    await page.send('Emulation.setEmulatedMedia', { features });
    await page.send('Emulation.setTouchEmulationEnabled', { enabled: touch, maxTouchPoints: 1 });
    await page.send('Emulation.setScriptExecutionDisabled', { value: !script });
    await page.send('Emulation.setDeviceMetricsOverride', { width: size[0], height: size[1], deviceScaleFactor: 1, mobile: false });
    await page.send('Page.navigate', { url: 'about:blank' });
    await page.send('Page.navigate', { url: `http://127.0.0.1:${(server.address() as AddressInfo).port}/${path}` });
    // The page may call itself complete before it has asked for its fonts, and would then move once they are there.
    await page.until(`document.readyState === 'complete' && location.pathname === ${JSON.stringify(`/${to.replace(/#.*/, '')}`)} && document.body.offsetHeight && document.fonts.status === 'loaded'`);
    // Without the script nothing in the page can wait for anything.
    if (script) await page.rest();
  };
  /** With the mouse on whatever is there, even in a page without its script. */
  const click = async (selector: string) => {
    const [x, y] = await page.evaluate<[number, number]>(`(() => {
      const box = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect();
      return [box.x + box.width / 2, box.y + box.height / 2];
    })()`);
    for (const [type, buttons] of [['mousePressed', 1], ['mouseReleased', 0]] as const) await page.send('Input.dispatchMouseEvent', { type, buttons, x, y, button: 'left', clickCount: 1 });
  };
  /** In the page: whether something is in the window, with nothing over its middle. */
  const IN_SIGHT = `((one) => {
    const [box] = one?.getClientRects() ?? [];
    if (!box) return false;
    const at = document.elementFromPoint((box.left + box.right) / 2, (box.top + box.bottom) / 2);
    return box.left >= -1 && box.right <= innerWidth + 1 && box.top >= -1 && box.bottom <= innerHeight + 1 && !!at && (one.contains(at) || at.contains(one));
  })`;
  const inSight = (selector: string) => page.evaluate<boolean>(`${IN_SIGHT}(document.querySelector(${JSON.stringify(selector)}))`);
  const pathname = () => page.evaluate<string>('location.pathname');
  /** Every page of the two books, by its address. */
  const pagesOf = (...books: string[]) => books.flatMap((book) => [`${book}/`, ...readdirSync(join(built, book), { withFileTypes: true }).filter((one) => one.isDirectory()).map((one) => `${book}/${one.name}/`)]);
  /** From the top of the page to its end with the Tab key. */
  const walk = async () => {
    const tab = { key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9 };
    const stops: { name: string; within: string }[] = [];
    for (;;) {
      for (const type of ['rawKeyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, ...tab });
      const stop = await page.evaluate<{ name: string; within: string } | null>(`(() => {
        const one = document.activeElement;
        if (!one || one === document.body) return null;
        const within = one.closest('h2, h3, #contents, #search, main, .bar, .foot');
        return { name: one.textContent.trim() || one.id, within: !within ? '' : within.matches('h2, h3') ? 'heading' : within.id || within.className };
      })()`);
      if (!stop || stops.length > 200) return stops;
      stops.push(stop);
    }
  };

  // ---------------------------------------------------------------- the search

  const search = async (words: string) => {
    await page.evaluate(`document.getElementById('wanted').focus()`);
    await page.type(words);
  };
  const hits = () => page.until(`document.querySelector('#found a')`);
  /** The lists under the field: what each is called, and where its hits lead. */
  const lists = () =>
    page.evaluate<{ name: string; to: string[] }[]>(`[...document.querySelectorAll('#found ol')].map((list) => ({
      name: list.ariaLabel ?? document.getElementById(list.getAttribute('aria-labelledby'))?.innerText ?? '',
      to: [...list.querySelectorAll('a')].map((link) => link.pathname),
    }))`);

  it('finds pages of the open book first, and says for whom the others are', async () => {
    await visit('guide/tune/');
    await search('record');
    await hits();
    const [own, others] = await lists();
    expect(own!.to[0]).toBe('/guide/record-and-loop/');
    expect(own!.to.filter((to) => !to.startsWith('/guide/'))).toEqual([]);
    expect(others?.name).toBe('For developers');
    expect(others!.to.filter((to) => !to.startsWith('/develop/'))).toEqual([]);
    await visit('develop/tests/');
    await search('undo');
    await hits();
    const [rules, guide] = await lists();
    expect(rules!.to.filter((to) => !to.startsWith('/develop/'))).toEqual([]);
    expect(guide?.name).toBe('In the guide');
    expect(guide!.to.filter((to) => !to.startsWith('/guide/'))).toEqual([]);
  });

  it.each([
    ['crackling', '/guide/when-notes-feel-late/'],
    ['lataency', '/guide/when-notes-feel-late/'],
    ['price', '/guide/what-roadie-is/'],
    ['save my song', '/guide/arrange-and-mix/'],
  ])('finds what somebody means by "%s"', async (words, first) => {
    await visit('guide/tune/');
    await search(words);
    await hits();
    expect((await lists())[0]!.to[0]).toBe(first);
  });

  it('says that the index did not arrive, and asks for it again', async () => {
    lost.add('/search.json');
    await visit('guide/tune/');
    await search('late');
    await page.until(`document.getElementById('search').innerText.includes('Search did not load. Check your connection and type again')`, 3000);
    lost.clear();
    await page.type('ncy');
    await hits();
    expect(await page.text('#search')).not.toContain('did not load');
  });

  it('says that it is searching until the index is there', async () => {
    const arrive = hold('/search.json');
    await visit('guide/tune/');
    await search('late');
    expect(await page.text('#search')).toContain('Searching');
    arrive();
    await hits();
    expect(await page.text('#search')).not.toContain('Searching');
  });

  it('tells a listener how many there are once the typing is over, and does not read the list to them', async () => {
    await visit('guide/tune/');
    await search('l');
    await hits();
    await new Promise((resolve) => setTimeout(resolve, 700));
    await page.evaluate(`{
      window.said = [];
      for (const live of document.querySelectorAll('#search :is([role=status], [aria-live])')) {
        new MutationObserver(() => said.push(live.textContent)).observe(live, { childList: true, subtree: true, characterData: true });
      }
    }`);
    for (const letter of 'ate') await page.type(letter);
    await page.until('said.length');
    await new Promise((resolve) => setTimeout(resolve, 700));
    const shown = await page.evaluate<number>(`document.querySelectorAll('#found a').length`);
    const said = await page.evaluate<string[]>('said');
    expect(said).toHaveLength(1);
    expect(said[0]).toMatch(new RegExp(`^${shown}( of \\d+)? results$`));
  });

  it('takes the arrows, Escape and Enter', async () => {
    const at = () => page.evaluate<number | string>(`document.activeElement.id || [...document.querySelectorAll('#found a')].indexOf(document.activeElement)`);
    await visit('guide/tune/');
    await search('late');
    await hits();
    const walked = [];
    for (const key of ['ArrowDown', 'ArrowDown', 'ArrowUp', 'ArrowUp', 'ArrowDown', 'Escape']) {
      await page.key(key);
      walked.push(await at());
    }
    expect(walked).toEqual([0, 1, 0, 'wanted', 0, 'wanted']);
    const [own] = await lists();
    await page.key('Enter');
    await page.until(`location.pathname === ${JSON.stringify(own!.to[0])}`, 3000);
  });

  it('opens the best hit as soon as it can, for whoever presses Enter before the index is there', async () => {
    const arrive = hold('/search.json');
    await visit('guide/tune/');
    await search('late');
    await page.key('Enter');
    expect(await pathname()).toBe('/guide/tune/');
    arrive();
    await page.until(`location.pathname === '/guide/when-notes-feel-late/'`, 3000);
  });

  it('is there at a wrong address too, with ways to every part of the website', async () => {
    await visit('develop/a-page/that-was-there/');
    const ways = await page.evaluate<string[]>(`[...document.querySelectorAll('main a')].map((link) => link.pathname)`);
    expect(ways).toEqual(expect.arrayContaining(['/', '/guide/', '/develop/', '/gear/']));
    await search('tune');
    await hits();
    expect((await lists()).map((list) => list.name)).toEqual(['In the guide', 'For developers']);
    await page.tap('#found a');
    await page.until(`location.pathname === '/guide/tune/'`, 3000);
  });

  // ---------------------------------------------------------------- the way through the books

  it('has the list of pages before the article, and no heading in the way of the Tab key', async () => {
    await visit('guide/arrange-and-mix/');
    const stops = await walk();
    const first = (within: string) => stops.findIndex((stop) => stop.within === within);
    expect(first('search')).toBeLessThan(first('contents'));
    expect(first('contents')).toBeLessThan(first('main'));
    expect(stops.filter((stop) => stop.within === 'heading')).toEqual([]);
    // Whoever knows the list passes it at once.
    expect(stops[0]!.name).toBe('Skip to the text');
  });

  it('lists the parts of a long page beside it, and keeps the list in the window', async () => {
    await visit('guide/arrange-and-mix/');
    const wanted = await page.evaluate<string[]>(`[...document.querySelectorAll('main :is(h2, h3)')].map((one) => '#' + one.id)`);
    expect(await page.evaluate(`[...document.querySelectorAll('#contents a')].map((link) => link.getAttribute('href')).filter((to) => to.startsWith('#'))`)).toEqual(wanted);
    await page.evaluate('scrollTo(0, 4000)').then(page.rest);
    await page.tap('#contents a[href="#edit-notes"]');
    const top = await page.evaluate<number>(`document.getElementById('edit-notes').getBoundingClientRect().top`);
    expect(top).toBeGreaterThanOrEqual(0);
    expect(top).toBeLessThan(60);
    // A page that is read at a glance needs none.
    await visit('guide/tune/');
    expect(await page.evaluate(`document.querySelectorAll('#contents a[href^="#"]').length`)).toBe(0);
    // The open page is in sight in the list, however far down it stands.
    for (const path of ['guide/tune/', 'guide/credits/', 'develop/interface/', 'develop/release-checklist/']) {
      await visit(path);
      expect(await inSight('#contents [aria-current]'), path).toBe(true);
    }
  });

  it.each([['with', true], ['without', false]])('opens the list of pages over the page on a phone, %s the script', async (_, script) => {
    await visit('guide/arrange-and-mix/', PHONE, { script });
    await page.evaluate('scrollTo(0, 3000)');
    await page.until(`scrollY === 3000 && ${IN_SIGHT}(document.querySelector('.to-contents'))`);
    expect(await inSight('#contents')).toBe(false);
    await click('.to-contents');
    await page.until(`document.querySelector('#contents a[href="../tune/"]').getClientRects().length`);
    expect(await page.evaluate('scrollY')).toBe(3000);
    await click('#contents button');
    await page.until(`!document.querySelector('#contents a[href="../tune/"]').getClientRects().length`);
    expect(await page.evaluate('scrollY')).toBe(3000);
  });

  it('shows a phone the open page and its parts in that list, and leads to one', async () => {
    await visit('guide/arrange-and-mix/', PHONE, { touch: true });
    await page.tap('.to-contents');
    expect(await inSight('#contents [aria-current]')).toBe(true);
    await page.tap('#contents a[href="#move-things-around"]');
    await page.until(`!document.querySelector('#contents a').getClientRects().length`);
    const top = await page.evaluate<number>(`document.getElementById('move-things-around').getBoundingClientRect().top`);
    // Under the line that stays at the top.
    expect(top).toBeGreaterThanOrEqual(48);
    expect(top).toBeLessThan(110);
  });

  it('names each page once on the first page of a book, where it has one column', async () => {
    await visit('guide/', PHONE);
    const names = await page.evaluate<string[]>(`[...document.querySelectorAll('a')].filter((link) => link.pathname === '/guide/tune/' && link.getClientRects().length).map((link) => link.innerText)`);
    expect(names).toEqual(['Tune']);
  });

  const dataOf = <T>(name: string) => JSON.parse(readFileSync(join(root, `site/${name}.json`), 'utf8')) as T;

  it.each([['with', true], ['without', false]])('leads from every address that was moved to where the text stands now, %s the script', async (_, script) => {
    const moved = Object.entries(dataOf<Record<string, string>>('moved'));
    expect(moved.length).toBeGreaterThan(20);
    for (const [old, now] of moved) {
      const [before, was] = old.split('#');
      const [after, part] = now.split('#');
      const isHere = script || before === after;
      await visit(old, PHONE, { script, to: isHere ? now : old });
      if (isHere) {
        expect(await inSight(part ? `[id="${part}"]` : 'h1'), old).toBe(true);
        continue;
      }
      // Whoever has no script finds the way in the place of the text.
      const way = `[id="${was}"] a`;
      expect(await page.evaluate(`document.querySelector(${JSON.stringify(way)}).href.slice(location.origin.length)`), old).toBe(`/${now}`);
      expect(await inSight(way), old).toBe(true);
    }
  }, 120_000);

  it('says under each heading what the download does not have yet, and nowhere else', async () => {
    const { version, lacks } = dataOf<{ version: string; lacks: Record<string, object> }>('download');
    const marks: [string, string][] = [];
    for (const path of pagesOf('guide', 'develop')) {
      await visit(path, PHONE);
      marks.push(...await page.evaluate<[string, string][]>(`[...document.querySelectorAll('.not-yet')].map((one) => {
        const heading = one.previousElementSibling;
        return [${JSON.stringify(path)} + (heading.matches('h1') ? '' : '#' + heading.id), one.innerText];
      })`));
    }
    expect(marks.map(([address]) => address).sort()).toEqual(Object.keys(lacks).sort());
    expect(marks.filter(([, words]) => !words.includes(`The ${version}`) && !words.includes(`the ${version}`) && !words.includes(`version ${version}`))).toEqual([]);
  }, 120_000);

  it('offers the download for each system, with its size, and all files of it', async () => {
    const { version } = dataOf<{ version: string }>('download');
    await visit('guide/get-roadie/', PHONE);
    const files = await page.evaluate<[string, string][]>(`[...document.querySelectorAll('main td a[href*="/releases/download/"]')].map((link) => [link.href.split('/').pop(), link.closest('td').innerText])`);
    expect(files.map(([name]) => name)).toEqual(['windows-x64.zip', 'macos-universal.zip', 'linux-x64.tar.gz'].map((end) => `Roadie-${version}-${end}`));
    for (const [name, words] of files) expect(words, name).toMatch(/, \d+ MB$/);
    expect(await page.evaluate(`[...document.querySelectorAll('main a[href$="/releases/latest"]')].some((link) => link.innerText === 'All files')`)).toBe(true);
  });

  it('counts the design page to the pages for developers, and leads there', async () => {
    await visit('design/');
    expect(await page.text('.bar [aria-current]')).toBe('Developers');
    await visit('develop/look/');
    expect(await page.has('#contents a[href="../../design/"]')).toBe(true);
  });

  // ---------------------------------------------------------------- tables, commands, boxes to tick

  /** In the page: whether a block of code is a drawing, with lines and arrows made of characters. */
  const DRAWN = `((one) => /[─►]/.test(one.textContent))`;

  it.each([
    ['a phone', PHONE],
    ['a small phone', NARROW],
    ['a tablet', TABLET],
    ['a computer', COMPUTER],
  ])('fits every table, every header and every page on %s', async (_, size) => {
    const cut: string[] = [];
    for (const path of [...pagesOf('guide', 'develop'), '', '404.html']) {
      await visit(path, size);
      cut.push(...await page.evaluate<string[]>(`[
        ...[...document.querySelectorAll('.table')].filter((one) => one.scrollWidth > one.clientWidth + 1).map((one) => ${JSON.stringify(path)} + ': a table is ' + one.scrollWidth + ' wide in ' + one.clientWidth),
        ...(document.documentElement.scrollWidth > innerWidth ? [${JSON.stringify(path)} + ' is ' + document.documentElement.scrollWidth + ' wide'] : []),
        ...(document.querySelector('.bar').offsetHeight > 80 ? [${JSON.stringify(path)} + ': the header has two lines'] : []),
      ]`));
    }
    expect(cut).toEqual([]);
  }, 120_000);

  it('says in each cell of a stacked table what its column is called', async () => {
    await visit('guide/what-roadie-is/', PHONE);
    const row = await page.evaluate<{ role: string | null; name: string; below: boolean }[]>(`(() => {
      const cells = [...document.querySelector('.table tbody tr').cells];
      return cells.map((cell, i) => ({
        role: cell.getAttribute('role'),
        name: getComputedStyle(cell, '::before').content,
        below: i === 0 || cell.getBoundingClientRect().top >= cells[i - 1].getBoundingClientRect().bottom - 1,
      }));
    })()`);
    expect(row.map((cell) => cell.role)).toEqual(['cell', 'cell', 'cell', 'cell']);
    expect(row.every((cell) => cell.below)).toBe(true);
    expect(row[1]!.name).toContain('Browser app');
    expect(row[2]!.name).toContain('Desktop app');
    expect(row[3]!.name).toContain('0.1.0 download');
  });

  it('keeps the lines of a drawing that is made of characters', async () => {
    await visit('develop/subscription-bridge/', PHONE);
    const [lines, shown] = await page.evaluate<[number, number]>(`(() => {
      const block = [...document.querySelectorAll('main pre code')].find(${DRAWN});
      return [block.textContent.trimEnd().split('\\n').length, Math.round(block.getBoundingClientRect().height / parseFloat(getComputedStyle(block).lineHeight))];
    })()`);
    expect(shown).toBe(lines);
  });

  it.each([['a phone', PHONE], ['a computer', COMPUTER]])('names a block that goes on beyond its edge, and only such a block, on %s', async (_, size) => {
    await visit('develop/make-an-instrument-pack/', size);
    const blocks = await page.evaluate<{ more: boolean; stop: string | null; role: string | null; name: string | null }[]>(`[...document.querySelectorAll('main pre')].map((one) => ({
      more: one.scrollWidth > one.clientWidth, stop: one.getAttribute('tabindex'), role: one.getAttribute('role'), name: one.ariaLabel,
    }))`);
    expect(blocks.filter((one) => one.more).length).toBeGreaterThan(0);
    for (const { more, stop, role, name } of blocks) {
      expect({ stop, role }).toEqual(more ? { stop: '0', role: 'region' } : { stop: null, role: null });
      if (more) expect(name).toBeTruthy();
    }
  });

  it('copies a command with one press, and says so', async () => {
    await visit('develop/build-from-source/', PHONE);
    await page.evaluate(`navigator.clipboard.writeText = (text) => { window.copied = text; return Promise.resolve(); }`);
    const [button, text] = await page.evaluate<[string, string]>(`(() => {
      const block = document.querySelector('main pre');
      const button = block.parentElement.querySelector('button');
      button?.setAttribute('data-look', '');
      return [button?.innerText, block.textContent.trimEnd()];
    })()`);
    expect(button).toBe('Copy');
    await page.tap('[data-look]');
    expect(await page.evaluate('copied')).toBe(text);
    expect(await page.text('[data-look]')).toBe('Copied');
    // A drawing is nothing to paste anywhere.
    await visit('develop/subscription-bridge/', PHONE);
    expect(await page.evaluate(`[...document.querySelectorAll('main pre')].filter(${DRAWN}).some((one) => one.parentElement.querySelector('button'))`)).toBe(false);
  });

  it('keeps the ticks of the release checklist in this browser until they are cleared', async () => {
    const tasks = readFileSync(join(root, 'docs/develop/release-checklist.md'), 'utf8').match(/^\s*- \[ \] /gm)!.length;
    const ticked = () => page.evaluate<number[]>(`[...document.querySelectorAll('main input[type=checkbox]')].flatMap((box, i) => (box.checked ? [i] : []))`);
    const again = async () => {
      await visit('develop/release-checklist/', PHONE);
      return ticked();
    };
    expect(await again()).toEqual([]);
    expect(await page.evaluate(`document.querySelectorAll('main input[type=checkbox]').length`)).toBe(tasks);
    expect(await page.text('main')).not.toContain('[ ]');
    for (const i of [2, 5]) {
      await page.evaluate(`(document.querySelectorAll('[data-look]').forEach((one) => one.removeAttribute('data-look')), document.querySelectorAll('main input[type=checkbox]')[${i}].closest('label').setAttribute('data-look', ''), document.querySelector('[data-look]').scrollIntoView({ block: 'center' }))`);
      await page.tap('[data-look]');
    }
    expect(await again()).toEqual([2, 5]);
    await page.press('Clear all ticks');
    expect(await ticked()).toEqual([]);
    expect(await again()).toEqual([]);
  });

  it('shows the colours it names', async () => {
    await visit('develop/look/');
    const pairs = await page.evaluate<[string, string | null][]>(`[...document.querySelectorAll('main code')].flatMap((code) =>
      [...code.textContent.matchAll(/#[0-9a-f]{6}\\b/gi)].map(([name], i) => [name, code.querySelectorAll('svg rect')[i]?.getAttribute('fill') ?? null]))`);
    expect(pairs.length).toBeGreaterThan(15);
    expect(pairs.filter(([name, shown]) => name !== shown)).toEqual([]);
  });

  // ---------------------------------------------------------------- pictures and drawings

  it.each([
    ['', NARROW], ['', PHONE], ['', TABLET], ['', [1000, 800]], ['', COMPUTER],
    ['guide/live-sessions/', NARROW], ['guide/live-sessions/', PHONE], ['guide/live-sessions/', LANDSCAPE],
    ['develop/how-it-fits-together/', NARROW], ['develop/how-it-fits-together/', PHONE], ['develop/how-it-fits-together/', [667, 375]],
    ['develop/how-it-fits-together/', TABLET], ['develop/how-it-fits-together/', COMPUTER],
  ] as [string, Size][])('draws no word under 15 px: %s at %s', async (path, size) => {
    await visit(path, size);
    const words = await page.evaluate<{ word: string; tall: number }[]>(`[...document.querySelectorAll('.drawing svg text')]
      .filter((one) => one.getClientRects().length)
      .map((one) => ({ word: one.textContent, tall: Math.round(parseFloat(getComputedStyle(one).fontSize) * one.getScreenCTM().a * 10) / 10 }))`);
    expect(words.length).toBeGreaterThan(4);
    expect(words.filter(({ tall }) => tall < 15)).toEqual([]);
  });

  it('opens a picture over the page, and goes back to where one was', async () => {
    for (const [path, size] of [['guide/what-roadie-is/', COMPUTER], ['guide/song-tones/', PHONE], ['', PHONE]] as [string, Size][]) {
      await visit(path, size);
      const from = await pathname();
      await page.evaluate(`document.querySelector('main a.picture').scrollIntoView({ block: 'center' })`);
      const at = await page.evaluate<number>('scrollY');
      await page.tap('main a.picture');
      await page.until(`document.querySelector('dialog[open] img')?.complete`, 3000);
      expect(await pathname()).toBe(from);
      // Large enough to read on a phone, where one moves it with a finger. A picture of a phone has two dots for each of its pixels.
      const [wide, natural, tall] = await page.evaluate<[number, number, boolean]>(`(() => {
        const one = document.querySelector('dialog[open] img');
        return [one.getBoundingClientRect().width, one.naturalWidth, one.naturalHeight > one.naturalWidth];
      })()`);
      expect(wide).toBeGreaterThan(Math.min(tall ? natural / 2 : natural, 700) * 0.9);
      expect(await page.evaluate(`document.querySelector('dialog[open] img').alt.length`)).toBeGreaterThan(10);
      // What a listener is told has opened.
      expect(await page.evaluate(`document.querySelector('dialog[open]').ariaLabel`)).toBe('Picture');
      await page.press('Close');
      expect(await page.has('dialog')).toBe(false);
      expect(await page.evaluate('scrollY')).toBe(at);
    }
  });

  it.each([
    ['a phone its own layout', PHONE, ['play-phone.webp', 'pedalboard-phone.webp']],
    ['a computer the wide one', COMPUTER, ['play.webp', 'pedalboard.webp']],
  ] as [string, Size, string[]][])('shows the app to %s, small and large', async (_, size, files) => {
    await visit('', size);
    const name = (one: string) => page.evaluate<string>(`${one}.currentSrc.split('/').pop()`);
    const shown = [];
    for (const i of [0, 1]) {
      const picture = `document.querySelectorAll('main picture img')[${i}]`;
      await page.evaluate(`${picture}.scrollIntoView({ block: 'center' })`);
      await page.until(`${picture}.complete && ${picture}.naturalWidth`, 3000);
      shown.push(await name(picture));
      await page.evaluate(`${picture}.closest('a').click()`);
      await page.until(`document.querySelector('dialog[open] img')?.complete`, 3000);
      expect(await name(`document.querySelector('dialog img')`)).toBe(files[i]);
      await page.press('Close');
    }
    expect(shown).toEqual(files);
  });

  // ---------------------------------------------------------------- the front page

  const NECK = '/assets/sounds/velvet-lounge.aac';
  /** What each string shows, from the high e down: its note, or nothing while it rests. */
  const strings = () => page.evaluate<string[]>(`[...document.querySelectorAll('.string')].map((line) => (line.querySelector('svg').getClientRects().length ? line.querySelector('b').innerText : ''))`);
  const AT_FIRST = ['F♯', 'B', 'G', 'D', 'B', 'E'];

  it('leaves the strings on the neck when their sound does not arrive, says so and tries again', async () => {
    lost.add(NECK);
    await visit('');
    await page.press('G');
    await page.until(`document.getElementById('strum').innerText.includes('The sound could not be loaded. Check your connection and try again.')`, 3000);
    expect(await strings()).toEqual(AT_FIRST);
    expect(await page.evaluate(`[...document.querySelectorAll('#strum [role=status]')].some((one) => one.innerText.includes('could not be loaded'))`)).toBe(true);
    lost.clear();
    await page.press('G');
    await page.until(`document.querySelectorAll('.string.rings').length === 6`, 3000);
    expect(await strings()).toEqual(['G', 'B', 'G', 'D', 'B', 'G']);
    expect(await page.text('#strum')).not.toContain('could not be loaded');
  });

  it('says that a sound is on its way, and changes nothing on the neck until it is there', async () => {
    const arrive = hold(NECK);
    await visit('');
    await page.press('D');
    await page.until(`document.getElementById('strum').innerText.includes('Loading the sound')`, 3000);
    expect(await strings()).toEqual(AT_FIRST);
    arrive();
    await page.until(`document.querySelectorAll('.string.rings').length === 4`, 3000);
    expect(await strings()).toEqual(['F♯', 'D', 'A', 'D', '', '']);
    expect(await page.text('#strum')).not.toContain('Loading');
  });

  it('plays the last chord again with another sound, and one at once before the first', async () => {
    await visit('');
    await page.tap('label:has([value="slow-burn-organ"])');
    await page.until(`document.querySelectorAll('.string.rings').length === 6`, 3000);
    expect(await strings()).toEqual(['F♯', 'B', 'G', 'D', 'B', 'E']);
    await page.press('G');
    await page.until(`document.querySelector('.string.s1 b').innerText === 'G'`, 3000);
    await page.tap('label:has([value="steel-front-porch"])');
    await page.until(`!document.getElementById('strum').innerText.includes('Loading')`);
    await new Promise((resolve) => setTimeout(resolve, 400));
    expect(await strings()).toEqual(['G', 'B', 'G', 'D', 'B', 'G']);
  });

  it('lights the key of the chord for as long as it sounds', async () => {
    const lit = () => page.evaluate<string[]>(`[...document.querySelectorAll('#strum .sounds')].map((one) => one.innerText)`);
    await visit('');
    expect(await lit()).toEqual([]);
    for (const chord of ['G', 'D']) {
      await page.press(chord);
      await page.until(`document.querySelector('#strum .sounds')?.innerText === '${chord}'`, 3000);
      expect(await lit()).toEqual([chord]);
    }
    await page.until(`!document.querySelector('#strum .sounds')`, 4000);
  });

  it('sounds at the first touch of a finger', async () => {
    // Neither may lend the page a press of its own, as page.evaluate does.
    const ask = async <T,>(expression: string) => ((await page.send('Runtime.evaluate', { expression, returnByValue: true, userGesture: false })) as { result: { value: T } }).result.value;
    const until = async (expression: string) => {
      for (let i = 0; i < 60 && !(await ask(expression)); i++) await new Promise((resolve) => setTimeout(resolve, 50));
      expect(await ask<boolean>(expression), expression).toBe(true);
    };
    const { identifier } = await page.send('Page.addScriptToEvaluateOnNewDocument', { source: `window.AudioContext = class extends AudioContext { constructor(how) { super(how); window.speakers = this; } }` });
    await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 1 });
    await page.send('Emulation.setDeviceMetricsOverride', { width: 390, height: 1300, deviceScaleFactor: 1, mobile: false });
    await page.send('Page.navigate', { url: 'about:blank' });
    await page.send('Page.navigate', { url: `http://127.0.0.1:${(server.address() as AddressInfo).port}/` });
    await until(`document.readyState === 'complete' && !document.getElementById('strum').hidden`);
    const [x, y] = await ask<[number, number]>(`(({ x, y, height }) => [x + 200, y + height / 2])(document.querySelector('.string.s4').getBoundingClientRect())`);
    await page.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
    // The string swings while the finger is still on it. A browser lets a page sound only when the finger has gone.
    await until(`!!document.querySelector('.string.rings')`);
    await page.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    await until(`speakers.state === 'running' && speakers.currentTime > 0`);
    await page.send('Page.removeScriptToEvaluateOnNewDocument', { identifier });
  });

  it.each([
    ['1280 × 800', COMPUTER], ['1366 × 768', [1366, 768]], ['1440 × 900', [1440, 900]], ['820 × 1180', TABLET],
  ] as [string, Size][])('has the whole neck in the first window at %s', async (_, size) => {
    await visit('', size);
    const [top, bottom] = await page.evaluate<[number, number]>(`(({ top, bottom }) => [top, bottom])(document.getElementById('neck').getBoundingClientRect())`);
    expect(top).toBeGreaterThan(0);
    expect(bottom).toBeLessThanOrEqual(size[1]);
  });

  it('begins every line of the strip at the left edge', async () => {
    for (const size of [TABLET, PHONE, NARROW]) {
      await visit('', size);
      const lines = await page.evaluate<number[]>(`(() => {
        const first = new Map();
        for (const one of document.querySelectorAll('#strum :is(p, legend, button, label span)')) {
          const box = one.getBoundingClientRect();
          if (box.width < 2) continue;
          const line = Math.round((box.top + box.bottom) / 2 / 24);
          // The words of a sound have room around them for the finger.
          const from = box.left + (one.matches('span') ? parseFloat(getComputedStyle(one).paddingLeft) : 0);
          first.set(line, Math.min(first.get(line) ?? Infinity, from));
        }
        return [...first.values()];
      })()`);
      expect(Math.max(...lines) - Math.min(...lines), `at ${size}`).toBeLessThanOrEqual(1);
    }
  });

  it('has one way into the app in sight wherever one is on the front page, and never two', async () => {
    for (const size of [COMPUTER, TABLET, PHONE, NARROW]) {
      await visit('', size);
      const end = await page.evaluate<number>('document.documentElement.scrollHeight - innerHeight');
      const seen = new Set<string>();
      for (let y = 0; ; y = Math.min(end, y + size[1] / 2)) {
        await page.evaluate(`(scrollTo(0, ${y}), new Promise((resolve) => setTimeout(resolve, 60)))`).then(page.rest);
        const [ways, folded] = await page.evaluate<[string[], number]>(`(() => {
          const bar = document.querySelector('.bar');
          const under = Math.max(0, bar.getBoundingClientRect().bottom);
          const sees = (one) => [...one.getClientRects()].some((box) => box.top < innerHeight && box.bottom > (bar.contains(one) ? 0 : under));
          return [[...document.querySelectorAll('.bar .play, main .button.first')].filter(sees).map((one) => (bar.contains(one) ? 'header' : 'page')), bar.offsetHeight];
        })()`);
        expect(ways, `at ${y} of ${size}`).toHaveLength(1);
        // The header does not grow by it.
        expect(folded, `at ${y} of ${size}`).toBeLessThan(80);
        seen.add(ways[0]!);
        if (y === end) break;
      }
      expect([...seen].sort()).toEqual(['header', 'page']);
    }
  });

  it('gives what follows a heading the same room everywhere, and the three ways one set of columns', async () => {
    await visit('');
    const rooms = await page.evaluate<number[]>(`[...document.querySelectorAll('main h2')].filter((one) => one.nextElementSibling?.matches('p')).map((one) => Math.round(one.nextElementSibling.getBoundingClientRect().top - one.getBoundingClientRect().bottom))`);
    expect(rooms.length).toBeGreaterThan(6);
    expect([...new Set(rooms)]).toEqual([16]);
    const columns = await page.evaluate<number[][]>(`[...document.querySelectorAll('.ways li')].map((row) => [...row.children].map((one) => Math.round(one.getBoundingClientRect().left)))`);
    expect(new Set(columns.map(String)).size).toBe(1);
  });

  it.each([['a phone', PHONE], ['a computer', COMPUTER]])('gives a finger 48 px for whatever is no part of a sentence, on %s', async (_, size) => {
    const small: string[] = [];
    for (const path of ['', 'guide/tune/', 'develop/tests/', '404.html']) {
      await visit(path, size, { touch: true });
      small.push(...await page.evaluate<string[]>(`[...document.querySelectorAll(':is(.bar, .go, .session-links, .more, .ways, .foot nav, .contents, .edit, .steps) a, .to-contents, .strum :is(button, label), .copy')]
        .filter((one) => one.getClientRects().length && !one.closest('.ways p'))
        .filter((one) => one.getBoundingClientRect().height < 47.5)
        .map((one) => ${JSON.stringify(path)} + ' ' + one.innerText + ': ' + Math.round(one.getBoundingClientRect().height))`));
      expect(await page.evaluate(`document.querySelectorAll('.foot a').length === document.querySelectorAll('.foot nav a').length`)).toBe(true);
    }
    expect(small).toEqual([]);
  });

  // ---------------------------------------------------------------- the colours of the system

  it('marks the open page and the chosen sound with the colours of the system too', async () => {
    /** The line under a word is painted as a background, which such a system gives the colour of the page. */
    const line = (selector: string) => page.evaluate<string>(`getComputedStyle(document.querySelector(${JSON.stringify(selector)}), '::after').backgroundColor`);
    const text = () => page.evaluate<string>('getComputedStyle(document.body).color');
    for (const theme of ['light', 'dark'] as const) {
      await visit('guide/play-along/', COMPUTER, { theme, forced: true });
      expect(await line('.bar nav [aria-current]')).toBe(await text());
      const underlined = await page.evaluate<string[]>(`[...document.querySelectorAll('#contents a')].filter((one) => getComputedStyle(one).textDecorationLine === 'underline').map((one) => one.innerText)`);
      expect(underlined).toEqual(['Roadie Radio']);
      await visit('', COMPUTER, { theme, forced: true });
      expect(await line('#strum input:checked + span')).toBe(await text());
    }
  });
});
