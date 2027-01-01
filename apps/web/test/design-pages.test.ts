/** What the website shows of the design system, and how its styles are cut down to it. */
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { astryxScripts, keepUsed, wordsIn } from '../build/used-styles';
import { SessionCore } from '../src/core/session';
import { render } from '../src/design/pages/render';
import { AMPS, CABS } from '../src/ui/board/kinds';
import { ampHistoryOf, AMPS_HISTORY, cabHistoryOf, CABS_HISTORY, INSTRUMENTS, searchCatalog } from '../src/ui/showroom/catalog';
import { buildGuitar } from '../src/ui/showroom/geometry';
import { GUITARS } from '../src/ui/showroom/guitars';
import { sharedSound } from '../src/ui/showroom/putOn';
import { stylesToClasses } from '../vite.site.config';
import { coreModule } from './support/core';

const pages = new Map(render());
const site = join(import.meta.dirname, '../../../site');

describe('the pages', () => {
  it('show every instrument, amplifier and cabinet, each with a source', () => {
    const gear = pages.get('gear')!;
    const text = gear.replace(/&#x27;/g, "'");
    for (const { name } of GUITARS) expect(text).toContain(`>${name}</h3>`);
    for (const { id, name, source } of INSTRUMENTS) {
      if (!GUITARS.some((guitar) => guitar.id === id)) expect(text).toContain(`>${name}</h3>`);
      expect(text).toContain(source.label);
    }
    for (const { id, name, source } of AMPS_HISTORY.filter((amp) => amp.id !== 'none')) {
      expect(text).toContain(`>${name}</h3>`);
      expect(text).toContain(AMPS.find(({ value }) => value === id)!.about);
      expect(gear).toContain(source.url);
    }
    for (const { id, name } of CABS_HISTORY) {
      expect(text).toContain(name);
      // What the pedalboard says of this one is about "this amp", and a table has none.
      expect(text).toContain(id === 'matched' ? 'Follows the amplifier you choose.' : CABS.find(({ value }) => value === id)!.about);
    }
  });

  it('have one title each, no id twice, and words for every picture', () => {
    for (const [name, html] of pages) {
      const ids = [...html.matchAll(/\sid="([^"]+)"/g)].map(([, id]) => id);
      expect(new Set(ids).size, name).toBe(ids.length);
    }
    for (const name of ['gear', 'design']) expect(pages.get(name)!.match(/<h1/g)).toHaveLength(1);
    for (const html of pages.values()) for (const [picture] of html.matchAll(/<img[^>]*>/g)) expect(picture).toMatch(/\salt="[^"]{8,}"/);
  });

  it('have a picture of every guitar in every finish, and of every other instrument', () => {
    for (const { id } of INSTRUMENTS.filter((entry) => !GUITARS.some((guitar) => guitar.id === entry.id))) {
      expect(existsSync(join(site, `pictures/gear/${id}.webp`)), `${id}: run node site/tools/gear.mjs`).toBe(true);
      expect(pages.get('gear'), id).toContain(`pictures/gear/${id}.webp`);
    }
    for (const { id, finishes } of GUITARS)
      finishes.forEach((_, i) => expect(existsSync(join(site, `pictures/guitars/${id}-${i}.webp`)), `${id}-${i}: run node site/tools/gear.mjs`).toBe(true));
  });
});

describe('the page about gear', () => {
  const plain = (html: string) => html.replace(/&#x27;/g, "'").replace(/&amp;/g, '&');
  const wordsOf = (html: string) => plain(html.replace(/<[^>]+>/g, ' ')).replace(/\s+/g, ' ').trim();
  const page = plain(pages.get('gear')!);
  const parts = new Map([...page.matchAll(/<section class="part" id="(\w+)">(.*?)<\/section>/gs)].map(([, id, html]) => [id!, html!]));
  /** From one name to the next. */
  const cardsOf = (part: string) => part.split('<h3').slice(1).map((card) => `<h3${card}`);
  const cards = new Map([...parts.values()].flatMap(cardsOf).map((card) => [wordsOf(/<h3.*?<\/h3>/s.exec(card)![0]), card]));

  it('leads to each kind of gear, and says how many there are', () => {
    const [, list] = /<nav[^>]* aria-label="Kinds of gear"[^>]*>(.*?)<\/nav>/s.exec(page)!;
    const kinds = [...list!.matchAll(/href="#(\w+)"[^>]*>(.*?)<\/a>/gs)].map(([, id, words]) => ({ id: id!, words: wordsOf(words!) }));
    const counts = kinds.map(({ id }) => cardsOf(parts.get(id)!).length || parts.get(id)!.split('<tr').length - 2);
    expect(kinds.map(({ words }) => Number(words.split(' ').at(-1)))).toEqual(counts);
    expect(counts.reduce((sum, count) => sum + count)).toBe(INSTRUMENTS.length + AMPS_HISTORY.length - 1 + CABS_HISTORY.length);
  });

  it('says of every instrument which sound of the app it is, in the words of the Showroom', () => {
    const session = new SessionCore(coreModule);
    session.dispatch({ type: 'newProject', template: 'empty' });
    const { patches } = session.catalog();
    for (const hit of searchCatalog({ kind: 'instrument' })) {
      const rig = GUITARS.find(({ id }) => id === hit.id)?.rig;
      const card = wordsOf(cards.get(hit.name)!);
      if (!rig) expect(card).toContain(sharedSound(hit, patches));
      else {
        const through = rig.cab === 'direct' ? 'straight into the desk' : `through ${cabHistoryOf(rig.cab)!.name}`;
        expect(card).toContain(`In the Showroom this is a sound of its own. Its amp is ${ampHistoryOf(rig.amp)!.name}, ${through}.`);
      }
    }
  });

  it('says what each cabinet is called in the menu of the pedalboard', () => {
    const rows = new Map(parts.get('cabinets')!.split('<tr').slice(2).map((row) => [wordsOf(/<strong>(.*?)<\/strong>/s.exec(row)![1]!), wordsOf(`<tr${row}`)]));
    expect(rows.size).toBe(CABS.length);
    for (const { value, name } of CABS) expect(rows.get(cabHistoryOf(value)!.name)).toContain(`On the pedalboard: ${name} `);
  });

  it('explains the bars before the first of them, and ends with a way into the app', () => {
    expect(page.indexOf('not measurements')).toBeGreaterThan(0);
    expect(page.indexOf('not measurements')).toBeLessThan(page.indexOf('<h3'));
    const end = [...parts.values()].at(-1)!;
    for (const href of ['play/', 'guide/song-tones/', '#top']) expect(end).toContain(`href="${href}"`);
  });

  it('has every guitar in each of its finishes', () => {
    const styles = readFileSync(join(import.meta.dirname, '../src/design/gear/gear.css'), 'utf8');
    for (const { id, name, finishes } of GUITARS) {
      const card = cards.get(name)!;
      expect([...card.matchAll(/<input[^>]* aria-label="([^"]+)"/g)].map(([, finish]) => finish), id).toEqual(finishes.map((finish) => finish.name));
      expect(card.match(/<input[^>]* checked/g), id).toHaveLength(1);
      finishes.forEach((_, i) => {
        expect(page).toContain(`src="pictures/guitars/${id}-${i}.webp"`);
        // There is no script, so a finish without a rule of its own would show all of them at once.
        expect(styles, `${id}-${i}`).toContain(`label:nth-of-type(${i + 1}) > :checked) .gear-by-finish > :not(:nth-child(${i + 1}))`);
      });
    }
  });

  it('gives the same few facts of every one of a kind, each under one name', () => {
    const named = [...parts].map(([id, part]) => [id, cardsOf(part).map((card) => [...card.matchAll(/<dt[^>]*>(.*?)<\/dt>/gs)].map(([, name]) => wordsOf(name!)))] as const);
    for (const [id, all] of named) {
      if (id === 'amps') continue;
      for (const names of all) {
        expect(names.length, id).toBeGreaterThan(1);
        expect(names.length, id).toBeLessThan(5);
      }
      const follow = new Set(all.flatMap((names) => names.flatMap((one, i) => names.slice(i + 1).map((next) => `${one} > ${next}`))));
      expect([...follow].filter((pair) => follow.has(pair.split(' > ').reverse().join(' > '))), id).toEqual([]);
    }
    const names = new Set(named.flatMap(([, all]) => all.flat()));
    expect(names.size).toBeLessThan(30);
    for (const twice of ['Scale', 'Pickup']) expect(names).not.toContain(twice);
  });

  it('says of every link to another website that it opens a new tab', () => {
    for (const name of ['gear', 'design']) {
      const away = [...pages.get(name)!.matchAll(/<a [^>]*href="https:[^>]*>.*?<\/a>/gs)].map(([link]) => link);
      expect(away.length, name).toBeGreaterThan(0);
      for (const link of away) {
        expect(link).toMatch(/^<a [^>]*target="_blank"/);
        expect(link).toMatch(/^<a [^>]*rel="[^"]*noopener/);
        expect(wordsOf(link)).toContain(' (opens a new tab)');
      }
    }
  });
});

describe('headstocks', () => {
  it('are as long as real ones, and each has a shape of its own', () => {
    const shapes = new Set<string>();
    for (const { id } of GUITARS) {
      const { nut, parts } = buildGuitar(id);
      // The head is the first part that begins under the nut and goes on behind it.
      const head = parts.find(({ outline }) => outline.some(([, y]) => y > nut + 1) && outline.some(([, y]) => y < nut))!;
      const end = Math.max(...head.outline.map(([, y]) => y)) - nut;
      const wide = Math.max(...head.outline.map(([x]) => x)) - Math.min(...head.outline.map(([x]) => x));
      const [shortest, longest] = id === 'studioBass' ? [2, 2.4] : [1.6, 2.05];
      expect(end, id).toBeGreaterThan(shortest);
      expect(end, id).toBeLessThan(longest);
      expect(wide, id).toBeGreaterThan(0.6);
      expect(wide, id).toBeLessThan(0.95);
      shapes.add(head.outline.map(([x, y]) => `${x.toFixed(2)} ${(y - nut).toFixed(2)}`).join());
    }
    expect(shapes.size).toBe(GUITARS.length);
  });
});

describe('styles', () => {
  it('stay only when everything they need is used', () => {
    const css = `@layer a, b;
      @layer a { :root, .xgone{--a:1} .xhere:not(#\\#):hover{color:red} .xgone{color:blue} .xhere.xgone{top:0}
        @media (pointer: coarse){.xgone{left:0}} @media (width > 1px){.xhere{left:0}}
        .xhere:is(.xgone,[data-x="}"]){right:0} .xhere::before{content:"{;"} }
      @keyframes spin{from{top:0}to{top:1px}} @keyframes turn{from{top:0}to{top:1px}} .xhere{animation:turn 1s}
      @property --x-used{syntax:"*";inherits:false} @property --x-lost{syntax:"*";inherits:false} .xhere{width:var(--x-used)}`;
    const kept = keepUsed(css, wordsIn(['<p class="xhere">']));
    expect(kept).toContain('@layer a, b;');
    for (const rule of [':root{--a:1}', '.xhere:not(#\\#):hover{color:red}', '.xhere{left:0}', '[data-x="}"]', 'content:"{;"', '@keyframes turn', '@property --x-used']) expect(kept).toContain(rule);
    for (const rule of ['color:blue', 'top:0}\n}', 'pointer: coarse', 'spin', '--x-lost']) expect(kept).not.toContain(rule);
  });

  it('of Astryx are found through the files that import it, in the app as well', () => {
    const names = astryxScripts(join(import.meta.dirname, '../src/main.tsx')).map((file) => file.replaceAll('\\', '/'));
    for (const component of ['ProgressBar', 'MetadataList']) expect(names.some((name) => name.includes(`/${component}/${component}.js`)), component).toBe(true);
    expect(names.some((name) => name.includes('/Calendar/'))).toBe(false);
  });

  it('written into a tag become classes, as the policy of the website asks', () => {
    const rules = new Map<string, string>();
    const html = stylesToClasses('<i style="--a:url(&quot;x&quot;)"></i><b class="c" style="top:0">style="no"</b><b style="top:0"></b>', rules);
    expect(html).not.toMatch(/<[^>]*\sstyle=/);
    expect(html).toContain('>style="no"<');
    expect(rules.size).toBe(2);
    expect([...rules.values()].join()).toContain('{--a:url("x")}');
    expect(html).toMatch(/<b class="is-\w+ c">/);
  });
});
