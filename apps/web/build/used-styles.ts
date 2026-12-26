import { existsSync, readFileSync, statSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join, resolve } from 'node:path';
import type { Plugin } from 'vite';

/** Whatever could be the name of a class in these texts, be they scripts or pages. */
export function wordsIn(texts: Iterable<string>): Set<string> {
  const words = new Set<string>();
  for (const text of texts) for (const [word] of text.matchAll(/[\w-]+/g)) words.add(word);
  return words;
}

/** A piece of a style sheet: a rule or a group of them with its block, or a statement that ends in a semicolon. */
interface Piece {
  head: string;
  body?: string;
}

/** Takes a style sheet apart, one level deep. */
function pieces(css: string): Piece[] {
  const found: Piece[] = [];
  let start = 0;
  let open = -1;
  let depth = 0;
  for (let i = 0; i < css.length; i++) {
    const c = css[i];
    if (c === '\\') i++;
    else if (c === '"' || c === "'") {
      for (i++; i < css.length && css[i] !== c; i++) if (css[i] === '\\') i++;
    } else if (c === '/' && css[i + 1] === '*') i = css.indexOf('*/', i + 2) + 1 || css.length;
    else if (c === '{' && depth++ === 0) open = i;
    else if (c === '}' && --depth === 0) {
      found.push({ head: css.slice(start, open).trim(), body: css.slice(open + 1, i) });
      start = i + 1;
    } else if (c === ';' && depth === 0) {
      found.push({ head: css.slice(start, i).trim() });
      start = i + 1;
    }
  }
  return found;
}

const withoutComments = (text: string) => text.replace(/\/\*[\s\S]*?\*\//g, '').trim();
/** Selectors of a list, which may have commas of their own in brackets. */
function selectors(head: string): string[] {
  const found = [''];
  let depth = 0;
  for (const c of head) {
    if (c === '(' || c === '[') depth++;
    if (c === ')' || c === ']') depth--;
    if (c === ',' && depth === 0) found.push('');
    else found[found.length - 1] += c;
  }
  return found.map((one) => one.trim());
}
/** The classes that have to be there. What stands in brackets may be one of several, or must not be there. */
function classesIn(selector: string): string[] {
  let bare = selector;
  for (let before = ''; before !== bare; ) {
    before = bare;
    bare = bare.replace(/\([^()]*\)|\[[^[\]]*\]/g, '');
  }
  return [...bare.matchAll(/\.(-?[_a-zA-Z][\w-]*)/g)].map(([, name]) => name!);
}

/**
 * A style sheet without the rules that need a class nobody uses, and then without the animations and registered
 * properties nobody mentions. Astryx comes with the styles of all its components, about ten times what a few need.
 */
export function keepUsed(css: string, used: ReadonlySet<string>): string {
  const walk = (text: string): string =>
    pieces(text)
      .map(({ head, body }) => {
        const name = withoutComments(head);
        if (body === undefined) return name && `${name};`;
        if (/^@(?:layer|media|supports|container|scope|starting-style)\b/.test(name)) {
          const inside = walk(body);
          return inside && `${name}{${inside}}`;
        }
        if (name.startsWith('@')) return `${name}{${body}}`;
        const kept = selectors(name).filter((selector) => classesIn(selector).every((one) => used.has(one)));
        return kept.length > 0 ? `${kept.join(',')}{${body}}` : '';
      })
      .filter(Boolean)
      .join('\n');
  const kept = walk(css);
  // What names them is anything but the line that declares them.
  const mentioned = wordsIn([kept.replace(/@(?:keyframes|property)\s+[\w-]+/g, '')]);
  return kept.replace(/@(?:keyframes|property)\s+([\w-]+)\s*\{(?:[^{}]|\{[^{}]*\})*\}\n?/g, (whole, name: string) => (mentioned.has(name) ? whole : ''));
}

const IMPORT = /(?:\bfrom|\bimport)\s*\(?\s*['"]([^'"\n]+)['"]/g;
const ENDINGS = ['', '.ts', '.tsx', '.js', '/index.ts', '/index.tsx', '/index.js'];
const isFile = (path: string) => existsSync(path) && statSync(path).isFile();

/** The scripts of Astryx that `entry` leads to, by following what files say they import. */
export function astryxScripts(entry: string): string[] {
  const seen = new Set<string>();
  const waiting = [resolve(entry)];
  while (waiting.length > 0) {
    const file = waiting.pop()!;
    if (seen.has(file)) continue;
    seen.add(file);
    // Astryx explains itself in comments, with examples that import more than there is.
    for (const [, name] of withoutComments(readFileSync(file, 'utf8')).matchAll(IMPORT)) {
      if (/\.(?:css|json)$/.test(name!)) continue;
      if (name!.startsWith('@astryxdesign/')) waiting.push(createRequire(file).resolve(name!));
      else if (name!.startsWith('.')) {
        const found = ENDINGS.map((ending) => join(dirname(file), name! + ending)).find(isFile);
        if (found) waiting.push(found);
      }
    }
  }
  return [...seen].filter((file) => /[\\/]@astryxdesign[\\/]/.test(file));
}

/**
 * Leaves of Astryx's style sheet what the components that `entry` leads to can use. It happens before the file gets its
 * name, which comes from its content: a style that is new in it must not hide behind an old name in somebody's cache.
 */
export const astryxStyles = (entry: string): Plugin => ({
  name: 'roadie-astryx-styles',
  apply: 'build',
  enforce: 'pre',
  transform(css, id) {
    if (!/@astryxdesign[\\/]core[\\/]dist[\\/]astryx\.css/.test(id)) return;
    return { code: keepUsed(css, wordsIn(astryxScripts(entry).map((file) => readFileSync(file, 'utf8')))), map: null };
  },
});
