#!/usr/bin/env node
/**
 * Makes the website from docs/guide, docs/develop and this folder. The result is in site/dist.
 *
 *   node site/build.mjs                        everything, as it is published
 *     --play <folder>                          the built browser app, usually apps/web/dist, served under play/
 *     --instruments <folder>                   recorded instruments to put beside it, usually assets/instruments
 *     --design <folder>                        the pages of the design system, apps/web/dist-site if not said
 *     --out <folder>                           another place for the result, emptied first. apps/web/test/look/website.look.ts uses it
 *     --cloud                                   standalone docs for the cloud Caddy routes, in target/roadie-cloud
 *     --lenient                                warn, instead of stopping, when the app or a linked file is missing
 *
 * It stops with a list when a link, a picture or a heading that is linked to does not exist, when a picture
 * has no description, or when a page would need anything its Content-Security-Policy forbids.
 */
import MarkdownIt from 'markdown-it';
import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { basename, dirname, join, posix, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

// Keep account-specific destinations out of the standalone documentation release.
const cloud = process.argv.includes('--cloud');
const REPOSITORY = 'https://github.com/matischneider082/Roadie';
const HOME = 'https://getroadie.cloud/';
// Public play links always use the same studio origin so visitors can reopen local songs.
const owner = new URL(REPOSITORY).pathname.split('/')[1];
const STUDIO = 'https://getroadie.studio/';
const BOOKS = [
  { folder: 'docs/guide', to: 'guide', name: 'Guide', edit: true },
  { folder: 'docs/develop', to: 'develop', name: 'Developers', edit: true },
];
/** What pages may load: this website's own files and nothing else. */
const POLICY = [
  "default-src 'none'",
  "img-src 'self'",
  "style-src 'self'",
  "font-src 'self'",
  "script-src 'self'",
  "connect-src 'self'",
  "base-uri 'none'",
  "form-action 'none'",
].join('; ');

const site = dirname(fileURLToPath(import.meta.url));
const root = resolve(site, '..');

// Resolve build inputs from the caller’s working directory.
const option = (name) => {
  const at = process.argv.indexOf(name);
  return at < 0 ? undefined : resolve(process.argv[at + 1] ?? '');
};
const out = option('--out');
const dist = out ?? (cloud ? join(root, 'target/roadie-cloud') : join(site, 'dist'));
// Without this file GitHub would run the result through a site generator of its own. It also tells a result from a folder of somebody's.
const MADE_HERE = '.nojekyll';
if (out && existsSync(out) && readdirSync(out).length > 0 && !existsSync(join(out, MADE_HERE))) {
  console.error(`  WRONG: ${out} has other files in it, and would be emptied`);
  process.exit(1);
}

// Keep the host's redirect table outside the public tree, even on a failed rebuild.
const redirects = `${dist}.routes`;
const sources = new Set();
if (cloud) rmSync(redirects, { force: true });

const lenient = process.argv.includes('--lenient');
const wrong = [];
const doubtful = [];
/** Something that may be missing while you write, but not when the site is published. */
const unlessLenient = (message) => (lenient ? doubtful : wrong).push(message);

const escape = (text) => text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
const unixPath = (path) => path.split(sep).join('/');
const read = (path) => readFileSync(join(root, path), 'utf8');

// ---------------------------------------------------------------- files that pages use

/** Served path -> version, for every file that was copied. */
const copied = new Map();
function copy(from, to) {
  if (!copied.has(to)) {
    const bytes = readFileSync(resolve(root, from));
    mkdirSync(dirname(join(dist, to)), { recursive: true });
    writeFileSync(join(dist, to), bytes);
    copied.set(to, createHash('sha256').update(bytes).digest('hex').slice(0, 8));
  }
  return to;
}

/** Width and height, so that a page does not jump when its pictures arrive. */
function pictureSize(path) {
  const b = readFileSync(join(root, path));
  if (b.toString('latin1', 1, 4) === 'PNG') return [b.readUInt32BE(16), b.readUInt32BE(20)];
  if (b.toString('latin1', 8, 12) === 'WEBP') {
    const kind = b.toString('latin1', 12, 16);
    if (kind === 'VP8 ') return [b.readUInt16LE(26) & 0x3fff, b.readUInt16LE(28) & 0x3fff];
    if (kind === 'VP8L') {
      const bits = b.readUInt32LE(21);
      return [(bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1];
    }
    if (kind === 'VP8X') return [b.readUIntLE(24, 3) + 1, b.readUIntLE(27, 3) + 1];
  }
  const box = /viewBox="[\d.]+ [\d.]+ ([\d.]+) ([\d.]+)"/.exec(b.toString('utf8'));
  if (box) return [Number(box[1]), Number(box[2])];
  throw new Error(`${path}: not a picture this script knows`);
}

/** From one page to a file or another page, both as served paths. */
function link(from, to) {
  const path = posix.relative(posix.dirname(from), to.replace(/index\.html$/, '')) || '.';
  return to.endsWith('/index.html') || to === 'index.html' ? `${path}/`.replace(/^\.\/$/, './') : path;
}

// ---------------------------------------------------------------- Markdown

const markdown = new MarkdownIt({ html: false });

const plain = (tokens) =>
  tokens
    .map((t) => (t.type === 'text' || t.type === 'code_inline' ? t.content : t.type === 'softbreak' ? ' ' : t.children ? plain(t.children) : ''))
    .join('');

/** The same names GitHub gives to headings, so that links work in both places. */
function nameHeading(text, taken) {
  const base = text.toLowerCase().trim().replace(/[^\p{L}\p{N}\s_-]/gu, '').replace(/\s/g, '-');
  let name = base;
  for (let n = 1; taken.has(name); n++) name = `${base}-${n}`;
  taken.add(name);
  return name;
}

const rules = markdown.renderer.rules;
rules.heading_open = (tokens, i, _options, env) => {
  const { tag } = tokens[i];
  if (tag === 'h1') return '<h1>';
  const text = plain(tokens[i + 1].children);
  const id = nameHeading(text, env.ids);
  env.sections.push({ heading: text, id, tag, text: '' });
  // For whoever wants the address of this place, with the mouse. The Tab key would stop here for nothing.
  return `<${tag} id="${id}"><a href="#${id}" tabindex="-1">`;
};
rules.heading_close = (tokens, i) => (tokens[i].tag === 'h1' ? '</h1>\n' : `</a></${tokens[i].tag}>\n`);

/** Up to this many characters, code stays in one piece. What is longer may be broken after a slash or a comma. */
const SHORT = 20;
/** The longest piece of a cell that no line can break, in letters. Code takes about three more, for its type and its edges. */
const piece = ({ children }) =>
  Math.max(0, ...children.flatMap(({ type, content }) => {
    if (type !== 'code_inline') return content.split(/\s|(?<=-)/).map((part) => part.length);
    return (content.length > SHORT ? content.split(/\s|(?<=[/,])/) : [content]).map((part) => part.length + 3);
  }));
/**
 * In a narrow window style.css puts the cells of a table below each other, and each says what its column is called.
 * Browsers then no longer take it for a table, unless the roles say so. One that a small phone has room for stays as it
 * is ("small"), and one with much in it may be wider than the text around it ("large").
 */
const ROLES = { thead_open: 'rowgroup', tbody_open: 'rowgroup', tr_open: 'row', th_open: 'columnheader', td_open: 'cell' };
markdown.core.ruler.after('inline', 'tables', ({ tokens }) => {
  let table;
  let columns;
  let at;
  tokens.forEach((token, i) => {
    if (ROLES[token.type]) token.attrSet('role', ROLES[token.type]);
    if (token.type === 'table_open') [table, columns] = [token, []];
    else if (token.type === 'tr_open') at = 0;
    else if (token.type === 'th_open' || token.type === 'td_open') {
      const cell = tokens[i + 1];
      const column = (columns[at++] ??= { name: plain(cell.children), longest: 0, piece: 0 });
      column.longest = Math.max(column.longest, plain(cell.children).length);
      column.piece = Math.max(column.piece, piece(cell));
      if (token.type === 'td_open') token.attrSet('data-column', column.name);
    } else if (token.type === 'table_close') {
      const sum = (what) => columns.reduce((all, column) => all + column[what], 0);
      if (sum('longest') <= 45 || (columns.length === 2 && columns[0].longest <= 24 && sum('piece') <= 26)) table.info = ' small';
      else if (columns.length > 2 && sum('longest') > 160) table.info = ' large';
    }
  });
});
rules.table_open = (tokens, i) => `<div class="table${tokens[i].info}"><table role="table">\n`;
rules.table_close = () => '</table></div>\n';

/** A colour is shown before its number. */
rules.code_inline = (tokens, i) => {
  const { content } = tokens[i];
  const long = content.length > SHORT;
  const text = escape(content).replace(/(?<=[/,])(?=[^\s/])/g, long ? '<wbr>' : '');
  const shown = text.replace(/#[\da-f]{6}\b/gi, '<svg class="colour" viewBox="0 0 1 1" aria-hidden="true"><rect width="1" height="1" fill="$&"/></svg>$&');
  return `<code${long ? ' class="long"' : ''}>${shown}</code>`;
};
/** What is drawn with characters lives from its lines, and there is nothing in it to copy. */
const { fence } = rules;
rules.fence = (tokens, i, ...rest) => `<div class="snippet${/[\u2500-\u257f]/.test(tokens[i].content) ? ' drawn' : ''}">${fence(tokens, i, ...rest)}</div>\n`;

/** `- [ ]`, which GitHub also shows as a box to tick. */
markdown.core.ruler.after('inline', 'tasks', ({ tokens, Token }) => {
  const html = (content) => Object.assign(new Token('html_inline', '', 0), { content });
  tokens.forEach(({ children }, i) => {
    if (tokens[i - 2]?.type !== 'list_item_open' || !children?.[0]?.content.startsWith('[ ] ')) return;
    children[0].content = children[0].content.slice(4);
    children.unshift(html('<label><input type="checkbox"><span>'));
    children.push(html('</span></label>'));
    tokens[i - 2].attrSet('class', 'task');
  });
});

/** `> [!NOTE]` and its relatives, which GitHub also draws as boxes. */
const BOXES = { NOTE: 'Good to know', TIP: 'Tip', IMPORTANT: 'Important', WARNING: 'Careful', CAUTION: 'Careful' };
markdown.core.ruler.after('inline', 'boxes', ({ tokens }) => {
  tokens.forEach((token, i) => {
    if (token.type !== 'blockquote_open') return;
    const first = tokens[i + 2];
    const kind = /^\[!([A-Z]+)\]\s*$/.exec(first?.children?.[0]?.content ?? '')?.[1];
    if (!BOXES[kind]) return;
    first.children.splice(0, first.children[1]?.type === 'softbreak' ? 2 : 1);
    let depth = 0;
    const close = tokens.slice(i).find((t) => (depth += t.nesting) === 0);
    token.type = 'box_open';
    token.info = kind;
    close.type = 'box_close';
  });
});
rules.box_open = (tokens, i) => {
  const kind = tokens[i].info;
  return `<aside class="box ${kind.toLowerCase()}"><p class="box-title">${BOXES[kind]}</p>\n`;
};
rules.box_close = () => '</aside>\n';

/** Where a link in a Markdown file leads on the website. */
function resolveLink(target, env) {
  if (/^[a-z]+:/i.test(target)) return target;
  const [path, hash] = target.split('#');
  const tail = hash === undefined ? '' : `#${hash}`;
  if (path === '') return tail;
  const file = posix.normalize(posix.join(posix.dirname(env.source), decodeURI(path)));
  const page = pages.find((p) => p.source === file.replace(/\/$/, '/README.md') || p.source === posix.join(file, 'README.md'));
  if (page) return link(env.to, page.to) + tail;
  // Use the same lookup to validate the link and choose its GitHub destination.
  const outside = file.startsWith('..');
  const entry = outside ? undefined : statSync(join(root, file), { throwIfNoEntry: false });
  if (outside) wrong.push(`${env.source}: ${target} leads out of the repository`);
  else if (!entry) unlessLenient(`${env.source}: ${target} does not exist`);
  const kind = file.endsWith('/') || entry?.isDirectory() ? 'tree' : 'blob';
  return `${REPOSITORY}/${kind}/main/${file}${tail}`;
}
rules.link_open = (tokens, i, options, env, self) => {
  tokens[i].attrSet('href', resolveLink(tokens[i].attrGet('href'), env));
  return self.renderToken(tokens, i, options);
};

/** Drawings become part of the page, so that they use its typeface. Some have a second one, upright, for narrow windows. */
function drawing(path) {
  const upright = path.replace(/\.svg$/, '-upright.svg');
  const svg = (file, kind) => read(file).replace(/<\?xml.*?\?>\s*/, '').replace('<svg', `<svg class="${kind}"`);
  return existsSync(join(root, upright)) ? svg(path, 'wide') + svg(upright, 'upright') : svg(path, 'only');
}
rules.image = (tokens, i, _options, env) => {
  const token = tokens[i];
  const alt = plain(token.children);
  const file = posix.normalize(posix.join(posix.dirname(env.source), decodeURI(token.attrGet('src'))));
  if (!alt) wrong.push(`${env.source}: ${file} has no description`);
  if (!existsSync(join(root, file))) {
    unlessLenient(`${env.source}: the picture ${file} does not exist`);
    return `<span class="missing">${escape(alt)}</span>`;
  }
  if (file.endsWith('.svg')) return `<span class="drawing">${drawing(file)}</span>`;
  const [width, height] = pictureSize(file);
  const to = link(env.to, copy(file, `pictures/${basename(file)}`));
  return `<a class="picture" href="${to}"><img src="${to}" alt="${escape(alt)}" width="${width}" height="${height}" loading="lazy" decoding="async"></a>`;
};

// ---------------------------------------------------------------- the two books

const pages = [];
for (const book of BOOKS) {
  const index = markdown.parse(read(`${book.folder}/README.md`), {});
  // The lists of links in README.md are the table of contents.
  book.groups = [];
  index.forEach((token, i) => {
    if (token.type === 'heading_open' && token.tag === 'h2') book.groups.push({ name: plain(index[i + 1].children), pages: [] });
    if (token.type !== 'inline' || index[i - 2]?.type !== 'list_item_open') return;
    const first = token.children.find((t) => t.type === 'link_open')?.attrGet('href');
    if (first && /^[\w-]+\.md$/.test(first)) book.groups.at(-1).pages.push(first);
  });
  const listed = book.groups.flatMap((g) => g.pages);
  const there = readdirSync(join(root, book.folder)).filter((f) => f.endsWith('.md') && f !== 'README.md');
  for (const file of there) if (!listed.includes(file)) wrong.push(`${book.folder}/README.md does not list ${file}`);
  book.pages = ['README.md', ...listed.filter((file) => there.includes(file) || wrong.push(`${book.folder}/README.md lists ${file}, which does not exist`) < 0)].map((file) => {
    const source = `${book.folder}/${file}`;
    const name = file === 'README.md' ? '' : file.replace(/\.md$/, '/');
    return { book, source, file, to: `${book.to}/${name}index.html` };
  });
  pages.push(...book.pages);
}

const shorten = (text, most) => (text.length <= most ? text : `${text.slice(0, text.lastIndexOf(' ', most))} ...`);

for (const page of pages) {
  const env = { source: page.source, to: page.to, ids: new Set(), sections: [{ heading: '', id: '', text: '' }] };
  const tokens = markdown.parse(read(page.source), env);
  const h1 = tokens.findIndex((t) => t.type === 'heading_open' && t.tag === 'h1');
  if (h1 !== 0) wrong.push(`${page.source} does not start with a title`);
  page.title = plain(tokens[1].children);
  page.description = shorten(plain(tokens.find((t, i) => t.type === 'inline' && tokens[i - 1].type === 'paragraph_open' && plain(t.children)).children), 160);
  // A box that begins with "**Coming.**" says that something is not in Roadie yet. The contents and the front
  // page (at `<!-- coming name-of-the-page -->`) then say so too. Take the box out when it is there.
  page.coming = /^> \*\*Coming\.\*\*/m.test(read(page.source));
  if (page.coming) doubtful.push(`${page.source} is marked as coming`);
  page.tokens = tokens;
  page.env = env;
}

// ---------------------------------------------------------------- pages

rmSync(dist, { recursive: true, force: true });
mkdirSync(dist, { recursive: true });
writeFileSync(join(dist, MADE_HERE), '');
for (const file of readdirSync(join(site, 'assets'), { recursive: true, withFileTypes: true })) {
  if (!file.isFile()) continue;
  const path = unixPath(relative(root, join(file.parentPath, file.name)));
  copy(path, path.replace(/^site\//, ''));
}
// This website has the typeface in it as well, so its licence goes along.
copy('assets/fonts/OFL.txt', 'assets/fonts/OFL.txt');
copy('assets/brand/icon.svg', 'icon.svg');
copy('assets/brand/icon-180.png', 'icon-180.png');
// The colours and type that the app and this website share.
copy('apps/web/src/design/theme/roadie.css', 'assets/roadie.css');
const versioned = (from, to) => `${link(from, to)}?v=${copied.get(to)}`;

/**
 * What `npm run build` in apps/web makes of the design system (vite.site.config.ts there): pages and parts of pages
 * without header and footer. Their links are from the top of the website.
 */
const design = option('--design') ?? join(root, 'apps/web/dist-site');
const hasDesign = existsSync(join(design, 'design.html'));
if (hasDesign) for (const file of ['design.css', 'design.js', 'gear.css', 'front-gear.css']) copy(unixPath(relative(root, join(design, file))), `assets/${file}`);
else unlessLenient('The gear and design pages are not included. Run npm run site in apps/web first.');
const drawn = (name, to) =>
  readFileSync(join(design, `${name}.html`), 'utf8')
    .replace(/\ssrc="(pictures\/[^"]+)"/g, (_, path) => {
      if (existsSync(join(site, path))) return ` src="${link(to, copy(`site/${path}`, path))}"`;
      wrong.push(`${name}: the picture site/${path} does not exist. Run node site/tools/gear.mjs.`);
      return ' src=""';
    })
    .replace(/\shref="(?!https?:|#)([^"#]*)(#[^"]*)?"/g, (_, path, hash = '') => ` href="${link(to, `${path}index.html`)}${hash}"`);

/** It has a place in the contents for developers, and is one of their pages. */
const PARTS = { to: 'design/index.html', title: 'The parts Roadie is made of', after: 'design-system.md' };

function shell({ to, title, description, body, kind, scripts, styles = [] }) {
  const here = (path) => (path === to ? ' aria-current="page"' : '');
  const inBook = (book) => (to.startsWith(`${book.to}/`) || (to === PARTS.to && book.to === 'develop') ? ' aria-current="true"' : '');
  const address = HOME + (to === '404.html' ? '' : to.replace(/index\.html$/, ''));
  const picture = existsSync(join(site, 'pictures/social.png')) ? HOME + copy('site/pictures/social.png', 'pictures/social.png') : '';
  return `<!doctype html>
<html lang="en" data-astryx-theme="roadie">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="${POLICY}">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escape(title)}</title>
<meta name="description" content="${escape(description)}">
<meta name="referrer" content="no-referrer">
<meta name="color-scheme" content="light dark">
<meta name="theme-color" content="#212726">
<link rel="canonical" href="${address}">
<meta property="og:title" content="${escape(title)}">
<meta property="og:description" content="${escape(description)}">
<meta property="og:type" content="website">
<meta property="og:url" content="${address}">${picture && `\n<meta property="og:image" content="${picture}">\n<meta name="twitter:card" content="summary_large_image">`}
<link rel="icon" href="${link(to, 'icon.svg')}" type="image/svg+xml">
<link rel="apple-touch-icon" href="${link(to, 'icon-180.png')}">
<link rel="preload" href="${link(to, 'assets/fonts/barlow-400.woff2')}" as="font" type="font/woff2" crossorigin>
<link rel="preload" href="${link(to, 'assets/fonts/barlow-500.woff2')}" as="font" type="font/woff2" crossorigin>
${['style.css', 'roadie.css', ...styles].map((s) => `<link rel="stylesheet" href="${versioned(to, `assets/${s}`)}">`).join('\n')}
${scripts.map((s) => `<script type="module" src="${versioned(to, `assets/${s}`)}"></script>`).join('\n')}
</head>
<body class="${kind}">
<a class="skip" href="#main">Skip to the text</a>
<header class="bar">
<a class="home" href="${link(to, 'index.html')}"${here('index.html')}><img src="${link(to, 'icon.svg')}" alt="" width="36" height="36"> <span>Roadie</span></a>
<nav aria-label="Website">${hasDesign ? `\n<a href="${link(to, 'gear/index.html')}"${here('gear/index.html')}>Gear</a>` : ''}
${BOOKS.map((b) => `<a href="${link(to, `${b.to}/index.html`)}"${inBook(b)}>${b.name}</a>`).join('\n')}
<a class="code" href="${REPOSITORY}">GitHub</a>
<a class="play" href="${link(to, 'play/index.html')}">Play</a>
</nav>
</header>
${body}
<footer class="foot">
<nav aria-label="About Roadie">
<a href="${REPOSITORY}">Roadie on GitHub</a>
<a href="${REPOSITORY}/blob/main/LICENSE">MIT License</a>
<a href="${REPOSITORY}/blob/main/THIRD_PARTY.md">What others made</a>
<a href="${link(to, 'assets/fonts/OFL.txt')}">Font licence</a>
</nav>
<p>Roadie is open source under the MIT License. The music you make with it is yours to sell. The typeface is Barlow, under the SIL Open Font License.</p>
<p>This Roadie has nothing to do with the Roadie tuners by Band Industries, which only share the name. Not connected with Band Industries, Zivix and its Jamstik guitars, Rockstar Games, Take-Two Interactive, Anthropic or any artist. The names of stations, songs and games only say what a sound goes with. Roadie contains no music, recordings or artwork of theirs.</p>
<p>This website sets no cookies, counts nobody and loads nothing from anywhere else.</p>
</footer>
</body>
</html>
`;
}

const written = new Map();
// Resolve the player link in the common shell, hand-written pages and rendered gear catalogue.
function write(to, html) {
  html = html.replaceAll(`href="${link(to, 'play/index.html')}"`, `href="${STUDIO}"`);
  if (cloud) html = html.replaceAll(REPOSITORY, HOME + 'source');
  mkdirSync(dirname(join(dist, to)), { recursive: true });
  writeFileSync(join(dist, to), html);
  written.set(to, html);
}

/** The field that search.js looks after. Without the script it stays away. */
const searchBox = (to, where, book) => `<search class="search" id="search" data-root="${link(to, 'index.html')}"${book ? ` data-book="${book.to}/"` : ''} hidden>
<form>
<label for="wanted">Search ${where}</label>
<input id="wanted" type="search" enterkeyhint="search" autocomplete="off" spellcheck="false">
</form>
<p id="count" role="status"></p>
<div id="found"></div>
</search>`;

const search = [];
for (const page of pages) {
  const { book, env, tokens } = page;
  let html = markdown.renderer.render(tokens, markdown.options, env);
  // What the search looks through: the text under each heading.
  let section = 0;
  tokens.forEach((t, i) => {
    if (t.type === 'heading_open' && t.tag !== 'h1') section++;
    else if (t.type === 'inline' && tokens[i - 1].type !== 'heading_open') env.sections[section].text += ` ${plain(t.children)}`;
  });
  const url = page.to.replace(/index\.html$/, '');
  if (page.file !== 'README.md') search.push(...env.sections.map((s) => [page.title, s.heading, url + (s.id && `#${s.id}`), s.text.trim()]).filter((s) => s[1] || s[3]));

  const at = book.pages.indexOf(page);
  const step = (other, rel, word) => (other ? `<a rel="${rel}" href="${link(page.to, other.to)}"><small>${word}</small> ${escape(other.title)}</a>` : '<span></span>');
  // Whoever looks something up in a long page finds its parts below its name.
  const [, ...parts] = env.sections;
  const inside = parts.length > 5 ? `\n<ul>\n${parts.map(({ heading, id, tag }) => `<li${tag === 'h3' ? ' class="under"' : ''}><a href="#${id}">${escape(heading)}</a></li>`).join('\n')}\n</ul>\n` : '';
  const item = (p) => `<li><a href="${link(page.to, p.to)}"${p === page ? ' aria-current="page"' : ''}>${escape(p.title)}${p.coming ? ' <small>coming</small>' : ''}</a>${p === page ? inside : ''}</li>`;
  const groups = book.groups
    .filter((g) => g.pages.length)
    .map((g) => `<h2>${escape(g.name)}</h2>\n<ul>\n${g.pages.flatMap((f) => [book.pages.find((p) => p.file === f), hasDesign && f === PARTS.after && PARTS]).filter(Boolean).map(item).join('\n')}\n</ul>`)
    .join('\n');
  // A narrow window has the contents behind a button that stays in sight. The first page of a book is such a list itself.
  const folded = at > 0;
  const body = `<div class="book">
<div class="side">
${searchBox(page.to, book.name === 'Guide' ? 'the guide' : 'the docs', book)}
${folded ? '<button type="button" class="to-contents" popovertarget="contents">Contents</button>\n' : ''}<nav class="contents" id="contents"${folded ? ' popover' : ''} aria-label="${book.name}">
${folded ? '<button type="button" popovertarget="contents" popovertargetaction="hide">Close</button>\n' : ''}<p><a href="${link(page.to, book.pages[0].to)}"${at === 0 ? ' aria-current="page"' : ''}>${escape(book.pages[0].title)}</a></p>
${groups}
</nav>
</div>
<main id="main" class="text">
${html}<p class="edit"><a href="${REPOSITORY}/edit/main/${page.source}">Improve this page on GitHub</a></p>
<nav class="steps" aria-label="Next pages">${step(book.pages[at - 1], 'prev', 'Previous')}${step(book.pages[at + 1], 'next', 'Next')}</nav>
</main>
</div>`;
  const title = at === 0 ? `${page.title}` : `${page.title}: Roadie ${book.name === 'Guide' ? 'guide' : 'for developers'}`;
  write(page.to, shell({ to: page.to, title, description: page.description, body, kind: 'docs', scripts: ['search.js', 'book.js', 'picture.js'] }));
}
writeFileSync(join(dist, 'search.json'), JSON.stringify(search));

/** Pages written by hand: `<!-- title -->`, `<!-- description -->`, then what goes between header and footer. */
function handmade(file, to, scripts) {
  const text = read(`site/pages/${file}`);
  const [, title, description] = /^<!--\s*(.+?)\s*-->\s*<!--\s*(.+?)\s*-->/.exec(text);
  const body = text
    .replace(/^(<!--.*?-->\s*){2}/, '')
    .replace(/<!-- coming ([\w-]+) -->/g, (_, name) => (pages.find((p) => p.file === `${name}.md`)?.coming ? '<small class="soon">coming</small>' : ''))
    .replace(/<!-- drawing (\S+) -->/g, (_, path) => drawing(path))
    .replace('<!-- search -->', searchBox(to, 'the guide and the pages for developers'))
    .replace(/<!-- design ([\w-]+) -->/g, (_, name) => (hasDesign ? drawn(name, to) : ''))
    .replace(/<(img src|source media="[^"]+" srcset)="pictures\/([\w.-]+)"/g, (whole, tag, name) => {
      const path = `site/pictures/${name}`;
      if (!existsSync(join(root, path))) {
        unlessLenient(`site/pages/${file}: the picture ${path} does not exist`);
        return whole;
      }
      const [width, height] = pictureSize(path);
      return `<${tag}="${link(to, copy(path, `pictures/${name}`))}" width="${width}" height="${height}"${tag === 'img src' ? ' decoding="async"' : ''}`;
    });
  const styles = hasDesign ? [...text.matchAll(/<!-- design ([\w-]+) -->/g)].map(([, name]) => `${name}.css`) : [];
  write(to, shell({ to, title, description, body, kind: file.replace('.html', ''), scripts, styles }));
}
handmade('front.html', 'index.html', ['neck.js', 'front.js', 'picture.js']);
handmade('404.html', '404.html', ['search.js']);
if (hasDesign) {
  // One of them can be shown in every finish, so all go along.
  for (const folder of ['guitars', 'gear']) for (const file of readdirSync(join(site, 'pictures', folder))) copy(`site/pictures/${folder}/${file}`, `pictures/${folder}/${file}`);
  const page = (name, title, description, scripts) => {
    const to = `${name}/index.html`;
    write(to, shell({ to, title, description, body: drawn(name, to), kind: name, scripts, styles: [`${name}.css`] }));
  };
  page('gear', 'Instruments and amps: Roadie', 'Every instrument, amplifier and cabinet in Roadie: what each is good at, how it compares, and where it comes from.', []);
  page('design', PARTS.title, 'Colours, type, controls and gear drawings that the Roadie app and website share.', ['design.js']);
}
// GitHub shows 404.html at whatever address was asked for, so its links must not be relative.
const lost = written.get('404.html').replace(/(href|src|data-root)="(?!https?:|#)([^"]*)"/g, (_, a, path) => `${a}="${new URL(path, HOME).pathname}"`);
writeFileSync(join(dist, '404.html'), lost);

writeFileSync(
  join(dist, 'sitemap.xml'),
  `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${[...written.keys()]
    .filter((to) => to !== '404.html')
    .map((to) => `<url><loc>${HOME}${to.replace(/index\.html$/, '')}</loc></url>`)
    .join('\n')}\n</urlset>\n`,
);

// ---------------------------------------------------------------- the app itself

const app = option('--play');
if (cloud) {
  if (app || option('--instruments')) wrong.push('Build the player separately from the cloud documentation.');
} else if (app && existsSync(join(app, 'index.html'))) {
  // The licences of what others made have to be published with it. scripts/build-wasm.mjs writes them.
  if (!existsSync(join(app, 'licences.txt'))) unlessLenient(`The browser app in ${app} has no licences.txt. Run npm run build in apps/web again.`);
  cpSync(app, join(dist, 'play'), { recursive: true });
  const packs = option('--instruments');
  if (packs && existsSync(packs)) {
    const files = readdirSync(packs).filter((f) => /\.rhpack$|\.json$|\.md$/.test(f));
    mkdirSync(join(dist, 'play/instruments'), { recursive: true });
    for (const file of files) cpSync(join(packs, file), join(dist, 'play/instruments', file));
  }
} else if (app) wrong.push(`There is no built browser app in ${app}. Run npm run build in apps/web first.`);
else unlessLenient('The browser app is not included. Add --play apps/web/dist.');

// ---------------------------------------------------------------- checks

const anchors = (html) => new Set([...html.matchAll(/\sid="([^"]+)"/g)].map((m) => m[1]));
for (const [to, html] of written) {
  for (const [, raw] of html.matchAll(/\s(?:href|src|srcset)="([^"]*)"/g)) {
    const target = raw.replace(/&amp;/g, '&');
    // A legacy distribution host must never become a public player or a fallback.
    if (/^https?:\/\/[^/]*\.github\.io(?:[/:]|$)/i.test(target)) wrong.push(`${to}: use a branded Roadie address`);
    // Only emit exact, literal project links. Never pass client-supplied paths or queries on.
    if (cloud && target.startsWith(HOME + 'source')) {
      const suffix = target.slice((HOME + 'source').length).split('#')[0];
      if (/^(?:\/[a-zA-Z0-9_.-]+)*$/.test(suffix) && !suffix.split('/').includes('..')) sources.add(suffix);
      else wrong.push(`${to}: unsupported project link`);
    }
    if (/^[a-z]+:/i.test(target)) {
      if (!target.startsWith('https:')) wrong.push(`${to}: ${target} is not a safe address`);
      continue;
    }
    const url = new URL(target, `https://x/${to}`);
    let file = decodeURI(url.pathname).slice(1);
    if (file === '' || file.endsWith('/')) file += 'index.html';
    if (file.startsWith('play/')) wrong.push(`${to}: use the studio origin for playback`);
    // That these are missing has been said once.
    if (!hasDesign && /^(?:gear|design)\//.test(file)) continue;
    if (!existsSync(join(dist, file))) wrong.push(`${to}: ${target} leads nowhere`);
    else if (url.hash && written.has(file) && !anchors(written.get(file)).has(decodeURIComponent(url.hash.slice(1)))) {
      wrong.push(`${to}: ${target}: there is no such heading`);
    }
  }
  const own = html.replace(/<meta[^>]*>/g, '');
  if (/<(?:script|img|source|link rel="(?:stylesheet|preload|icon)")[^>]*(?:src|srcset|href)="https?:/.test(own)) wrong.push(`${to}: loads something from another website`);
  if (/<style|\sstyle="|\son[a-z]+="|<script(?![^>]*src=)/.test(own)) wrong.push(`${to}: has styles or script inside the page, which its policy forbids`);
  if (/<img(?![^>]*\salt=)/.test(own)) wrong.push(`${to}: a picture has no alt text`);
  const ids = [...html.matchAll(/\sid="([^"]+)"/g)].map((m) => m[1]);
  if (new Set(ids).size !== ids.length) wrong.push(`${to}: the same id twice: ${ids.filter((id, i) => ids.indexOf(id) !== i).join(', ')}`);
}
// The front door on GitHub is checked too, although it is not a page here.
const readme = read('README.md');
for (const [, , path] of readme.matchAll(/(\]\(|(?:src|href)=")([^)"#\s]+)/g)) {
  if (!/^https?:/.test(path) && !existsSync(join(root, decodeURI(path)))) unlessLenient(`README.md: ${path} does not exist`);
}
// What the guide says about the stations has to be what is in the app.
const presets = readdirSync(join(root, 'crates/rh-dsp/presets')).flatMap((file) => {
  const list = JSON.parse(read(`crates/rh-dsp/presets/${file}`));
  return Array.isArray(list) ? list.filter((entry) => entry.layers) : [];
});
const nameOf = new Map(presets.map((sound) => [sound.id, sound.name]));
const playAlong = read('docs/guide/play-along.md');
const silent = new Set();
for (const station of JSON.parse(read('crates/rh-session/data/stations.json'))) {
  const row = playAlong.split('\n').find((line) => line.startsWith(`| ${station.name} |`));
  if (!row) unlessLenient(`docs/guide/play-along.md has no row for ${station.name}`);
  for (const { preset } of row ? station.sounds : []) {
    const name = nameOf.get(preset);
    if (!name) silent.add(preset);
    else if (!row.includes(name)) unlessLenient(`docs/guide/play-along.md, ${station.name}: ${name} is missing`);
  }
}
if (silent.size) unlessLenient(`stations.json names sounds that are not in crates/rh-dsp/presets: ${[...silent].join(', ')}`);
// Nothing about the computer or the person this was written on.
const PRIVATE = /[A-Z]:[\\/]Users[\\/]|\/(?:home|Users)\/[a-z]|[\w.+-]+@[\w-]+\.[a-z]{2,}/;
for (const [name, text] of [['README.md', readme], ...pages.map((p) => [p.source, read(p.source)]), ...written]) {
  const found = PRIVATE.exec(text.replace(/(?:https:\/\/)[^\s")]*/g, ''));
  if (found) wrong.push(`${name}: possible private path or address`);
}

let total = 0;
// Inspect the actual release, including search data, copied files and media, without logging the matched text.
for (const file of readdirSync(dist, { recursive: true, withFileTypes: true })) {
  if (!file.isFile()) continue;
  // Count the exact bytes we scan, and avoid reading large player packs just to measure them.
  const path = join(file.parentPath, file.name);
  const bytes = cloud ? readFileSync(path) : null;
  total += bytes?.byteLength ?? statSync(path).size;
  if (!bytes) continue;
  if (bytes.toString('latin1').toLowerCase().includes(owner.toLowerCase())
      || (/\.(?:html|json|xml|m?js|svg|css|txt|md|map|webmanifest)$/i.test(file.name) && PRIVATE.test(bytes.toString('utf8')))) {
    wrong.push(`${unixPath(relative(dist, path))}: possible personal information in public files`);
  }
}
if (total > 1e9) wrong.push(`The website is ${Math.round(total / 1e6)} MB. GitHub Pages takes at most 1 GB.`);

// Publish redirects separately so an operator can review the exact hand-off before switching roots.
if (cloud && !wrong.length) {
  const routes = [
    '@player path /play /play/',
    `redir @player "${STUDIO}#" 302`,
    ...[...sources].sort().map((suffix) => `redir /source${suffix} ${REPOSITORY}${suffix} 302`),
  ];
  writeFileSync(redirects, routes.join('\n') + '\n');
}

for (const message of doubtful) console.warn(`  not yet: ${message}`);
for (const message of wrong) console.error(`  WRONG: ${message}`);
console.log(`${written.size} pages, ${Math.round(total / 1e3)} kB, ${wrong.length} mistakes, in ${unixPath(relative(process.cwd(), dist)) || '.'}`);
process.exitCode = wrong.length ? 1 : 0;
