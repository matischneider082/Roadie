/** What the website shows of the design system, and how its styles are cut down to it. */
import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { astryxScripts, keepUsed, wordsIn } from '../build/used-styles';
import { render } from '../src/design/pages/render';
import { AMPS, CABS } from '../src/ui/board/kinds';
import { AMPS_HISTORY, CABS_HISTORY, INSTRUMENTS } from '../src/ui/showroom/catalog';
import { buildGuitar } from '../src/ui/showroom/geometry';
import { GUITARS } from '../src/ui/showroom/guitars';
import { stylesToClasses } from '../vite.site.config';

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
      expect(text).toContain(CABS.find(({ value }) => value === id)!.about);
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
