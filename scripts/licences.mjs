#!/usr/bin/env node
/**
 * Collects the licences of everything of others that ends up in the apps, with their full texts: Rust packages,
 * the parts of Rust itself, JavaScript packages and typefaces. Most of them ask that their text goes along.
 *
 *   node scripts/licences.mjs --check                              look only, and stop when a text is missing
 *   node scripts/licences.mjs --desktop <file> [--target <triple>]  write the file that goes with the desktop app
 *   node scripts/licences.mjs --web <file>                         write the file that goes with the browser app
 *
 * package.mjs and build-wasm.mjs run it, so nobody has to remember. The texts come from the packages as they lie
 * on this computer after a build; nothing is fetched that the build does not need as well. Which licences may be
 * used at all is a different question, and deny.toml answers it.
 */
import { spawnSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { basename, delimiter, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

// Resolve the source folders from this script so checks work from any directory.
const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const web = join(root, 'apps', 'web');
// Cover every packaging recipe in the default check, including both architectures on each OS.
const DESKTOP_TARGETS = [
  'x86_64-pc-windows-msvc', 'aarch64-pc-windows-msvc',
  'aarch64-apple-darwin', 'x86_64-apple-darwin',
  'x86_64-unknown-linux-gnu', 'aarch64-unknown-linux-gnu',
];
const WEB_TARGET = 'wasm32-unknown-unknown';
/** They only build the page, but leave a few lines of their own in it. */
const TOOLS_IN_THE_PAGE = ['rolldown', 'vite'];

// ---------------------------------------------------------------- texts

/** How to recognise the text of a licence, by the name packages give it. */
const TEXT_OF = {
  '0BSD': /Permission to use, copy, modify, and\/or distribute this software/i,
  'Apache-2.0': /Apache License[\s\S]*TERMS AND CONDITIONS FOR USE/i,
  'BSD-2-Clause': /Redistribution and use in source and binary forms/i,
  'BSD-3-Clause': /Redistribution and use in source and binary forms[\s\S]*endorse or promote/i,
  'BSL-1.0': /Boost Software License/i,
  ISC: /Permission to use, copy, modify, and(\/or)? distribute this software/i,
  MIT: /Permission is hereby granted, free of charge, to any person obtaining/i,
  'MPL-2.0': /Mozilla Public License/i,
  'OFL-1.1': /SIL OPEN FONT LICENSE/i,
  'Ubuntu-font-1.0': /UBUNTU FONT LICENCE/i,
  'Unicode-3.0': /UNICODE LICENSE V3/i,
  Unlicense: /free and unencumbered software released into the public domain/i,
  Zlib: /provided ['‘"]as-is['’"], without any express or implied/i,
};

const MIT = (who) => `MIT License

Copyright (c) ${who}

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the Software without restriction, including without limitation the
rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit
persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the
Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.`;

const FILE = /^(licen[cs]e|copying|notice|unlicense|copyright|authors|patents)([-_.].*)?$/i;

/** The licence files in the top folder of a package. */
function textsIn(folder) {
  if (!existsSync(folder)) return [];
  return readdirSync(folder, { withFileTypes: true })
    .filter((e) => e.isFile() && FILE.test(e.name))
    .map((e) => clean(readFileSync(join(folder, e.name), 'utf8')))
    .filter(Boolean);
}

const clean = (text) => text.replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n').replace(/[ \t]+$/gm, '').replace(/^\n+|\s+$/g, '');

/**
 * What a licence expression asks for: a list of parts that all have to be met, each a list of licences of which
 * one is enough. "(MIT OR Apache-2.0) AND Unicode-3.0" is [[MIT, Apache-2.0], [Unicode-3.0]].
 */
export function partsOf(expression) {
  // Old packages write "MIT/Apache-2.0" and mean OR.
  const words = expression.replace(/\s*\/\s*/g, ' OR ').match(/[()]|[^\s()]+/g) ?? [];
  let at = 0;
  const one = () => {
    if (words[at] === '(') {
      at++;
      const inside = or();
      at++;
      return inside;
    }
    const name = words[at++];
    if (words[at] === 'WITH') at += 2;
    return [[name]];
  };
  const and = () => {
    let parts = one();
    while (words[at] === 'AND') {
      at++;
      parts = [...parts, ...one()];
    }
    return parts;
  };
  const or = () => {
    let ways = and();
    while (words[at] === 'OR') {
      at++;
      const other = and();
      ways = ways.flatMap((a) => other.map((b) => [...a, ...b]));
    }
    return ways;
  };
  const parts = or();
  return parts.map((part) => [...new Set(part)]);
}

/** Line breaks fall anywhere in these texts, so they are not looked at. */
const inOneLine = (text) => text.replace(/\s+/g, ' ');
const has = (texts, licence) => TEXT_OF[licence] !== undefined && texts.some((text) => TEXT_OF[licence].test(inOneLine(text)));

/** The licences a package asks for and has no text of. */
const missing = (p) => partsOf(p.licence).filter((part) => !part.some((licence) => has(p.texts, licence))).map((part) => part.join(' or '));

/**
 * Some packages name their licence but forget to bring its text. Theirs is one of two that everybody knows, so it is
 * filled in, with the authors the package names.
 */
function fillIn(packages) {
  const apache = packages.flatMap((p) => p.texts).filter((text) => has([text], 'Apache-2.0')).sort((a, b) => a.length - b.length)[0];
  const home = (p) => p.source?.replace(/^(git\+)?https?:\/\/|\.git$/g, '').split('/').slice(0, 3).join('/').toLowerCase();
  for (const p of packages) {
    for (const part of partsOf(p.licence)) {
      if (part.some((licence) => has(p.texts, licence))) continue;
      const family = packages.filter((other) => home(other) && home(other) === home(p));
      const who = [p, ...family].map((other) => other.authors).find(Boolean) ?? `the authors of ${p.name}`;
      if (part.includes('MIT')) p.texts.push(MIT(who));
      else if (part.includes('Apache-2.0') && apache) p.texts.push(apache);
      else continue;
      p.filledIn = true;
    }
  }
  return packages;
}

// ---------------------------------------------------------------- Rust

export function findCargo() {
  const name = process.platform === 'win32' ? 'cargo.exe' : 'cargo';
  const folders = (process.env.PATH ?? '').split(delimiter);
  folders.push(join(process.env.CARGO_HOME ?? join(homedir(), '.cargo'), 'bin'));
  const cargo = folders.map((folder) => join(folder, name)).find((file) => existsSync(file));
  if (!cargo) throw new Error('cargo was not found. Install Rust from https://rustup.rs, then open a new terminal.');
  return cargo;
}

function ask(program, ...words) {
  const asked = spawnSync(program, words, { cwd: root, encoding: 'utf8', maxBuffer: 1 << 28 });
  if (asked.status !== 0) throw new Error(`"${basename(program)} ${words[0]}" did not work.\n${asked.stderr ?? asked.error}`);
  return asked.stdout;
}

/** Every package from others in a program of ours, for these kinds of computers. */
function rustPackages(program, targets) {
  const cargo = findCargo();
  const list = JSON.parse(ask(cargo, 'metadata', '--format-version', '1', '--locked', ...targets.flatMap((t) => ['--filter-platform', t]))).packages;
  // Without what is only needed for building and testing. The tree knows that better than the list does.
  const used = new Set(targets.flatMap((target) => {
    const tree = ask(cargo, 'tree', '--locked', '-p', program, '--target', target, '-e', 'normal', '--prefix', 'none', '--format', '{p}');
    return tree.split('\n').map((line) => line.split(' ').slice(0, 2).join(' ').trim());
  }));
  const packages = list.filter((p) => p.source && used.has(`${p.name} v${p.version}`)).map((p) => ({
    name: p.name,
    version: p.version,
    licence: p.license ?? 'unknown',
    source: p.repository ?? `https://crates.io/crates/${p.name}/${p.version}`,
    // Without their e-mail addresses.
    authors: p.authors.map((a) => a.replace(/\s*<.*>/, '')).join(', '),
    texts: textsIn(dirname(p.manifest_path)),
    folder: dirname(p.manifest_path),
  }));
  return packages.sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));
}

const ENTITIES = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'" };
const plain = (html) => html.replace(/<[^>]*>/g, '').replace(/&(?:#(\d+)|#x([\da-f]+)|(\w+));/gi, (all, number, hex, name) => (
  number ? String.fromCodePoint(Number(number)) : hex ? String.fromCodePoint(parseInt(hex, 16)) : ENTITIES[name] ?? all));

/**
 * What Rust itself puts into every program. The compiler brings a page about that along. It is taken apart here,
 * because it repeats the same long texts many times and also names what is only used for testing Rust, or for
 * systems our apps do not run on.
 */
function rustItself(targets) {
  const cargo = findCargo();
  const rustc = join(dirname(cargo), basename(cargo).replace('cargo', 'rustc'));
  const sysroot = ask(existsSync(rustc) ? rustc : 'rustc', '--print', 'sysroot').trim();
  const docs = join(sysroot, 'share', 'doc', 'rust');
  const page = join(docs, 'COPYRIGHT-library.html');
  if (!existsSync(page)) throw new Error('This installation of Rust does not say what is in it: share/doc/rust/COPYRIGHT-library.html is missing.');
  // The libraries that lie ready to be linked are exactly what can end up in a program.
  const libraries = targets.map((t) => join(sysroot, 'lib', 'rustlib', t, 'lib')).filter((folder) => existsSync(folder)).flatMap((folder) => readdirSync(folder));
  const linked = new Set(libraries.flatMap((file) => /^lib(\w+)-[\da-f]+\.rlib$/.exec(file)?.[1] ?? []));
  if (!linked.has('std')) throw new Error(`Rust has nothing for ${targets.join(', ')} yet. Run "rustup target add" for it.`);
  const [about, ...parts] = readFileSync(page, 'utf8').split(/<h3>\s*📦\s*/);
  const version = ask(cargo, '--version').split(' ')[1];
  const read = (name) => clean(readFileSync(join(docs, 'licenses', `${name}.txt`), 'utf8'));
  const own = {
    name: 'The Rust Standard Library',
    version,
    licence: '(MIT OR Apache-2.0) AND Unicode-3.0 AND BSD-2-Clause',
    source: 'https://github.com/rust-lang/rust',
    authors: 'The Rust Project Developers, see https://thanks.rust-lang.org',
    texts: [
      // Who made which part, as Rust says it.
      clean(plain(about.slice(about.indexOf('In-tree files</h2>'))).replace(/\n\s*\n\s*/g, '\n').replace(/^[ \t]+/gm, '')),
      ...['MIT', 'Apache-2.0', 'LLVM-exception', 'Unicode-3.0', 'BSD-2-Clause'].map(read),
    ],
  };
  const others = parts.map((part) => {
    const [, name, number] = /^(.+?)-(\d[^<]*)</.exec(part);
    const value = (what) => clean(plain(new RegExp(`<b>${what}:</b>([\\s\\S]*?)</p>`).exec(part)?.[1] ?? '')).trim();
    return {
      name,
      version: number.trim(),
      licence: value('License'),
      source: `https://crates.io/crates/${name}/${number.trim()}`,
      authors: value('Authors').replace(/\s*<[^>]*>/g, ''),
      texts: [...part.matchAll(/<pre>([\s\S]*?)<\/pre>/g)].map((m) => clean(plain(m[1]))).filter(Boolean),
    };
  });
  return [own, ...others.filter((p) => linked.has(p.name.replaceAll('-', '_')))];
}

// ---------------------------------------------------------------- JavaScript

/** Every package from others in the browser app. */
function scriptPackages() {
  const lock = JSON.parse(readFileSync(join(web, 'package-lock.json'), 'utf8')).packages;
  const paths = Object.entries(lock).filter(([path, p]) => path && !p.dev && !p.optional).map(([path]) => path);
  return [...paths, ...TOOLS_IN_THE_PAGE.map((name) => `node_modules/${name}`)].map((path) => {
    const folder = join(web, path);
    const about = join(folder, 'package.json');
    if (!existsSync(about)) throw new Error(`${path} is not there. Run "npm ci" in apps/web first.`);
    const own = JSON.parse(readFileSync(about, 'utf8'));
    const repository = typeof own.repository === 'string' ? own.repository : own.repository?.url;
    const source = repository?.replace(/^git\+|\.git$/g, '').replace(/^(git|ssh):\/\/(git@)?/, 'https://').replace(/^(github:)?(?=[\w-]+\/[\w.-]+$)/, 'https://github.com/');
    const author = typeof own.author === 'string' ? own.author.replace(/\s*[<(].*/, '') : own.author?.name;
    // These two also list what they are made of themselves, which stays on the computer that builds the page.
    const texts = textsIn(folder).map((text) => clean(text.split(/^# Licenses of bundled dependencies/m)[0]));
    return { name: path.replace(/^.*node_modules\//, ''), version: own.version, licence: lock[path]?.license ?? own.license ?? 'unknown', source, authors: author, texts };
  }).sort((a, b) => a.name.localeCompare(b.name));
}

// ---------------------------------------------------------------- typefaces

/** Which text belongs to which typeface, in the folder both lie in. */
const TYPEFACES = [
  [/^Barlow/, 'OFL.txt', 'OFL-1.1'],
  [/^Hack-/, 'Hack-Regular.txt', 'MIT'],
  [/^NotoEmoji-/, 'OFL.txt', 'OFL-1.1'],
  [/^Ubuntu-/, 'UFL.txt', 'Ubuntu-font-1.0'],
  [/^(emoji-icon-font|egui-icons)\./, 'emoji-icon-font-mit-license.txt', 'MIT'],
];

/** The names a font file has inside: 0 is whose it is, 4 its full name, 5 its version. */
function namesIn(file) {
  const b = readFileSync(file);
  const names = {};
  for (let i = 0; i < b.readUInt16BE(4); i++) {
    if (b.toString('latin1', 12 + i * 16, 16 + i * 16) !== 'name') continue;
    const table = b.readUInt32BE(20 + i * 16);
    const texts = table + b.readUInt16BE(table + 4);
    for (let n = 0; n < b.readUInt16BE(table + 2); n++) {
      const [platform, , , id, length, offset] = Array.from({ length: 6 }, (_, k) => b.readUInt16BE(table + 6 + n * 12 + k * 2));
      const bytes = b.subarray(texts + offset, texts + offset + length);
      names[id] ??= platform === 1 ? bytes.toString('latin1') : Buffer.from(bytes).swap16().toString('utf16le');
    }
  }
  return names;
}

function typefaces(folder, source) {
  return readdirSync(folder).filter((file) => /\.(ttf|otf|woff2?)$/i.test(file)).map((file) => {
    const [, text, licence] = TYPEFACES.find(([name]) => name.test(file)) ?? [];
    const names = namesIn(join(folder, file));
    return {
      // Two of egui's are both called "emoji" inside.
      name: names[4] && names[4] !== 'emoji' ? names[4] : file,
      version: names[5]?.replace(/^Version\s*/i, '').split(';')[0] ?? '',
      licence: licence ?? 'unknown',
      source,
      authors: names[0]?.replace(/\s+/g, ' ').trim(),
      typeface: true,
      texts: text ? [clean(readFileSync(join(folder, text), 'utf8'))] : [],
    };
  });
}

// ---------------------------------------------------------------- the two files

/** Everything for one app: a title and its parts. */
function contents(app, targets) {
  const barlow = typefaces(join(root, 'assets', 'fonts'), 'https://github.com/jpt/barlow');
  const rust = fillIn(rustPackages(app === 'web' ? 'rh-wasm' : programName(), targets));
  const egui = rust.find((p) => p.name === 'epaint_default_fonts');
  const fonts = egui ? typefaces(join(egui.folder, 'fonts'), egui.source) : [];
  // The package of egui's typefaces needs their texts as well as its own.
  if (egui) egui.texts.push(...new Set(fonts.flatMap((f) => f.texts)));
  return [
    ...(app === 'web' ? [['JavaScript packages', fillIn(scriptPackages())]] : []),
    [app === 'web' ? 'Rust packages in the sound engine' : 'Rust packages', rust],
    ['Rust itself: what its standard library is made from', fillIn(rustItself(targets))],
    ['Typefaces', [...barlow, ...fonts]],
  ];
}

/** The desktop app is called what its Cargo.toml says. */
const programName = () => /^name = "([^"]+)"/m.exec(readFileSync(join(root, 'apps', 'native', 'Cargo.toml'), 'utf8'))[1];

/** Sentences about everything that has no text, or a name nobody has looked at. */
const problemsIn = (parts) => parts.flatMap(([title, packages]) => packages.flatMap((p) => missing(p).map((licence) => `${title}: ${p.name} ${p.version} asks for ${licence}, and there is no text of it`)));

/** One text with every name, and every licence text once. */
function asText(heading, parts) {
  const numbers = new Map();
  const texts = [];
  const numberOf = (text) => {
    // The same licence with other line breaks is still the same.
    const key = inOneLine(text).toLowerCase();
    if (!numbers.has(key)) numbers.set(key, texts.push(text));
    return numbers.get(key);
  };
  numberOf(clean(readFileSync(join(root, 'LICENSE'), 'utf8')));
  const list = parts.map(([title, packages]) => {
    const lines = packages.map((p) => {
      const found = [...new Set(p.texts.map(numberOf))].sort((a, b) => a - b).join(', ');
      const whose = p.typeface && p.authors ? `\n    ${p.authors}` : '';
      return `${p.name}${p.version && ` ${p.version}`}: ${p.licence}${p.source ? `  ${p.source}` : ''}  [${found}]${p.filledIn ? '*' : ''}${whose}`;
    });
    return `${title}\n${'-'.repeat(title.length)}\n\n${lines.join('\n')}\n`;
  });
  return `${heading}

These parts were made by others. The numbers behind each name lead to the texts below. Roadie itself is under the
MIT License, which is text [1]. The source code of a Rust package is also at https://crates.io/crates/<name>/<version>,
and that of a JavaScript package at https://www.npmjs.com/package/<name>.

* This package names its licence but does not bring the text along. It is the usual text, with the authors the
  package names.

${list.join('\n\n')}${texts.map((text, i) => `\n\n${'='.repeat(100)}\n[${i + 1}]\n\n${text}\n`).join('')}`;
}

/** Writes the file for one app and says what is in it. */
export function writeLicences(app, file, targets = app === 'web' ? [WEB_TARGET] : DESKTOP_TARGETS) {
  const parts = contents(app, targets);
  const problems = problemsIn(parts);
  if (problems.length) throw new Error(`Licence texts are missing:\n  ${problems.join('\n  ')}`);
  const text = asText(app === 'web' ? 'What others made in the browser version of Roadie' : 'What others made in Roadie', parts);
  writeFileSync(file, text);
  console.log(`${basename(file)}: ${parts.map(([, p]) => p.length).reduce((a, b) => a + b)} names, ${(text.length / 1024).toFixed(0)} KB`);
}

function check() {
  let problems = [];
  for (const [app, targets] of [['desktop', DESKTOP_TARGETS], ['web', [WEB_TARGET]]]) {
    const parts = contents(app, targets);
    problems = problems.concat(problemsIn(parts).map((p) => `${app}, ${p}`));
    console.log(`${app}: ${parts.map(([title, packages]) => `${packages.length} ${title.split(':')[0]}`).join(', ')}`);
    const filled = parts.flatMap(([, packages]) => packages.filter((p) => p.filledIn).map((p) => p.name));
    if (filled.length) console.log(`  without a text of their own, so the usual one is used: ${[...new Set(filled)].join(', ')}`);
  }
  if (problems.length) console.error(`\n${problems.join('\n')}\n\nAdd the text or leave the package out.`);
  console.log(`${problems.length} licence texts missing.`);
  process.exitCode = problems.length ? 1 : 0;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  const after = (name) => args.flatMap((word, i) => (word === name && args[i + 1] ? [args[i + 1]] : []));
  const [desktopFile] = after('--desktop');
  const [webFile] = after('--web');
  try {
    if (desktopFile) writeLicences('desktop', resolve(desktopFile), after('--target').length ? after('--target') : undefined);
    if (webFile) writeLicences('web', resolve(webFile));
    if (args.includes('--check') || !(desktopFile || webFile)) check();
  } catch (error) {
    console.error(`\n${error.message}\n`);
    process.exitCode = 1;
  }
}
