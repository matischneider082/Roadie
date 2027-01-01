/**
 * What the website shows of the design system (src/design), for site/build.mjs: pages that are plain HTML, each with a
 * style sheet of only what is in it, and one small script for the page design/. The result is in dist-site.
 */
import react from '@vitejs/plugin-react';
import { createHash } from 'node:crypto';
import { createServer, defineConfig, type Plugin } from 'vite';
import { keepUsed, wordsIn } from './build/used-styles.ts';

const ENTRY = 'src/design/pages/live.tsx';
/** The page that has the script, and so whatever the script may draw. */
const LIVE = 'design';

/**
 * `style="..."` in a page is what the website's policy forbids, so each becomes a class. A class cannot win against
 * everything as such an attribute does, but it lies in no layer, and is named twice.
 */
export function stylesToClasses(html: string, rules: Map<string, string>): string {
  return html.replace(/<[a-z][^<>]*\sstyle="[^"]*"[^<>]*>/gi, (tag) => {
    const style = /\sstyle="([^"]*)"/.exec(tag)![1]!.replace(/&quot;/g, '"').replace(/&#x27;/g, "'").replace(/&gt;/g, '>').replace(/&lt;/g, '<').replace(/&amp;/g, '&');
    const name = `is-${createHash('sha256').update(style).digest('hex').slice(0, 8)}`;
    rules.set(name, `.${name}.${name}{${style}}`);
    const bare = tag.replace(/\sstyle="[^"]*"/, '');
    return /\sclass="/.test(bare) ? bare.replace(/\sclass="/, (all) => `${all}${name} `) : bare.replace(/^<[a-z\d]+/i, (all) => `${all} class="${name}"`);
  });
}

/**
 * The demo on the page design/ is made of controls of the app. Their styles are for a whole page there, with names such as
 * `button` and `board` that mean other things on the website, so here they reach the demo only.
 */
const DEMO = '.amp-demo';
const stylesOfTheApp: Plugin = {
  name: 'roadie-scoped-styles',
  enforce: 'pre',
  transform(css, id) {
    if (!/[\\/]src[\\/]ui[\\/].*\.css$/.test(id)) return;
    return { code: id.endsWith('tokens.css') ? css.replaceAll(':root', DEMO) : `@scope (${DEMO}) {\n${css}\n}`, map: null };
  },
};

const pages: Plugin = {
  name: 'roadie-site-pages',
  enforce: 'post',
  async generateBundle(_options, bundle) {
    const server = await createServer({
      configFile: false,
      // The usual place is that of `npm run dev`, whose pages would then find React as it is made for this build, and stay empty.
      cacheDir: 'node_modules/.vite-site',
      plugins: [react()],
      logLevel: 'error',
      appType: 'custom',
      server: { middlewareMode: true, hmr: false, ws: false },
    });
    // The one that Vite has put together is for all pages. Each gets its own, with only what is in it.
    const [all] = Object.values(bundle).filter((file) => file.type === 'asset' && file.fileName.endsWith('.css'));
    if (all?.type !== 'asset') return this.error('There is no style sheet');
    const scripts = Object.values(bundle).flatMap((file) => (file.type === 'chunk' ? [file.code] : []));
    try {
      const { render } = (await server.ssrLoadModule('/src/design/pages/render.tsx')) as { render: () => [string, string][] };
      for (const [name, page] of render()) {
        const rules = new Map<string, string>();
        const html = stylesToClasses(page, rules);
        const used = wordsIn(name === LIVE ? [html, ...scripts] : [html]);
        this.emitFile({ type: 'asset', fileName: `${name}.html`, source: html });
        this.emitFile({ type: 'asset', fileName: `${name}.css`, source: `${keepUsed(String(all.source), used)}\n${[...rules.values()].join('\n')}\n` });
      }
    } finally {
      await server.close();
    }
    delete bundle[all.fileName];
  },
};

export default defineConfig({
  publicDir: false,
  plugins: [react(), stylesOfTheApp, pages],
  define: { __CORE_VERSION__: '""' },
  build: {
    outDir: 'dist-site',
    target: 'es2024',
    modulePreload: false,
    cssCodeSplit: false,
    rollupOptions: { input: ENTRY, output: { entryFileNames: 'design.js', assetFileNames: 'all[extname]' } },
  },
});
