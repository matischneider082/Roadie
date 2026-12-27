#!/usr/bin/env node
/**
 * Check an Open Knowledge Format v0.3 bundle or find concepts in it. Both commands work on a checkout alone.
 *
 *   node scripts/okf.mjs check [knowledge] [--strict] [--json] [--now <date-time>]
 *   node scripts/okf.mjs scan [knowledge] [--type T] [--tag T] [--grep TEXT] [--current] [--stale]
 *                          [--deprecated] [--unverified] [--json] [--now <date-time>]
 *
 * Field names, finding numbers and trust rules follow https://github.com/open-knowledge-format/open-knowledge-format.
 * W127 also checks that someone starting at an index can find each concept and each group below it.
 */
import { readdirSync, readFileSync, realpathSync, statSync } from 'node:fs';
import { isAbsolute, join, posix, relative, sep } from 'node:path';
import { parseArgs } from 'node:util';

const mapping = (value) => value !== null && typeof value === 'object' && !Array.isArray(value);
const blank = (value) => value == null || (typeof value === 'string' && !value.trim()) || (Array.isArray(value) && !value.length);
const list = (value) => blank(value) ? [] : Array.isArray(value) ? value : [value];
const string = (value) => typeof value === 'object' ? JSON.stringify(value) : String(value);
const optional = (value) => blank(value) ? null : string(value);

// ---------------------------------------------------------------- YAML frontmatter

/** Only the part of YAML 1.2 used here. In particular, dates stay strings and no tag can construct an object. */
function invalid(line, message, code = 'E002') {
  throw Object.assign(new SyntaxError(message), { line, code });
}

function put(map, key, value, line) {
  if (Object.hasOwn(map, key)) invalid(line, 'Frontmatter repeats the key ' + JSON.stringify(key) + '.', 'E007');
  map[key] = value;
}

function scalar(text, line) {
  if (/^(?:~|null|Null|NULL)$/.test(text)) return null;
  if (/^(?:true|True|TRUE|false|False|FALSE)$/.test(text)) return text.toLowerCase() === 'true';
  if (/^(?:0o[0-7]+|0x[\da-fA-F]+|[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?)$/.test(text)) {
    const number = Number(text);
    if (Number.isFinite(number)) return number;
    invalid(line, 'A number must be finite.');
  }
  return text;
}

const escapes = {
  0: '\0', a: '\x07', b: '\b', t: '\t', '\t': '\t', n: '\n', v: '\v', f: '\f', r: '\r', e: '\x1b',
  ' ': ' ', '"': '"', '/': '/', '\\': '\\', N: '\x85', _: '\xa0', L: '\u2028', P: '\u2029',
};

/** Read a scalar or a collection in brackets. A comma or a # inside quotes belongs to the string. */
function inline(text, line, nextLine) {
  let at = 0;

  function space(more) {
    while (true) {
      while (text[at] === ' ' || text[at] === '\t') at++;
      if (text[at] === '#' && (!at || /\s/.test(text[at - 1]))) at = text.length;
      if (!more || at < text.length) return;
      const row = nextLine?.();
      if (!row) invalid(line, 'Unclosed collection.');
      ({ text, line } = row);
      at = 0;
    }
  }

  function quoted() {
    const quote = text[at++];
    let result = '';
    while (at < text.length) {
      const char = text[at++];
      if (char === quote) {
        if (quote !== "'" || text[at] !== "'") return result;
        at++;
      }
      if (quote !== '"' || char !== '\\') {
        result += char;
        continue;
      }
      const escape = text[at++];
      if (Object.hasOwn(escapes, escape)) {
        result += escapes[escape];
        continue;
      }
      const width = { x: 2, u: 4, U: 8 }[escape];
      const hex = text.slice(at, at + width);
      if (!width || hex.length !== width || !/^[\da-f]+$/i.test(hex) || parseInt(hex, 16) > 0x10ffff) {
        invalid(line, 'Invalid escape in a double-quoted string.');
      }
      result += String.fromCodePoint(parseInt(hex, 16));
      at += width;
    }
    invalid(line, 'Unclosed quoted string.');
  }

  function plain(flow) {
    const start = at;
    while (at < text.length) {
      const char = text[at];
      if (flow && '[]{},'.includes(char)) break;
      if (char === '#' && (at === 0 || /\s/.test(text[at - 1]))) break;
      if (char === ':' && (at + 1 === text.length || /\s/.test(text[at + 1]) || (flow && '[]{},'.includes(text[at + 1])))) break;
      at++;
    }
    const word = text.slice(start, at).trimEnd();
    if (!word || /^(?:[!&*#|>%@`,[\]{}]|[-?:](?:\s|$))/.test(word)) invalid(line, 'Expected a plain or quoted scalar.');
    return word;
  }

  function value(flow) {
    const first = text[at];
    if (first === '"' || first === "'") return quoted();
    if (first !== '[' && first !== '{') return scalar(plain(flow), line);

    const sequence = first === '[';
    const result = sequence ? [] : Object.create(null);
    const end = sequence ? ']' : '}';
    at++;
    space(true);
    while (text[at] !== end) {
      if (sequence) {
        result.push(value(true));
      } else {
        const keyLine = line;
        const key = text[at] === '"' || text[at] === "'" ? quoted() : plain(true);
        space(true);
        if (text[at++] !== ':') invalid(line, 'Expected a colon after the key.');
        space(true);
        put(result, key, text[at] === ',' || text[at] === '}' ? null : value(true), keyLine);
      }
      space(true);
      if (text[at] === end) break;
      if (text[at++] !== ',') invalid(line, `Expected a comma or ${end}.`);
      space(true);
    }
    at++;
    return result;
  }

  const result = value(false);
  space(false);
  if (at !== text.length) invalid(line, 'Unexpected text after a value.');
  return result;
}

const dash = /^-(?:\s|$)/;
const pair = /^("(?:[^"\\]|\\.)*"|'(?:[^']|'')*'|[^'"[\]{}#](?:\S|\s(?!#))*?):(?:\s+|$)/;

/** A dash can introduce a whole mapping. Its first key sets the indentation for the following keys. */
function yaml(lines) {
  const rows = [];
  for (const [index, raw] of lines.entries()) {
    const line = index + 2;
    if (/^ *\t/.test(raw)) invalid(line, 'Use spaces for indentation.');
    if (/[\x00-\x08\x0b-\x1f\x7f]/.test(raw)) invalid(line, 'Unexpected control character.');
    const text = raw.trimStart();
    if (text && !text.startsWith('#')) rows.push({ text, line, indent: raw.length - text.length });
  }

  let i = 0;
  const next = () => rows[i++];
  function block() {
    const { indent, text } = rows[i];
    const sequence = dash.test(text);
    if (!sequence && !pair.test(text)) {
      const row = next();
      return inline(row.text, row.line, next);
    }
    const result = sequence ? [] : Object.create(null);
    while (rows[i]?.indent === indent && dash.test(rows[i].text) === sequence) {
      const row = next();
      const match = (sequence ? dash : pair).exec(row.text);
      if (!match) invalid(row.line, 'Expected a mapping entry.');
      const rest = row.text.slice(match[0].length).trimStart();
      let item = null;
      if (!rest || rest.startsWith('#')) {
        const child = rows[i];
        // A list directly below a key may put its dashes in the same column as the key.
        if (child && (child.indent > indent || (!sequence && child.indent === indent && dash.test(child.text)))) {
          item = block();
        }
      } else if (sequence && (dash.test(rest) || pair.test(rest))) {
        rows[--i] = { text: rest, line: row.line, indent: indent + row.text.length - rest.length };
        item = block();
      } else {
        item = inline(rest, row.line, next);
      }
      if (sequence) result.push(item);
      else {
        const key = match[1].trimEnd();
        if (!key || /^(?:[!&*|>%@`,]|[?:](?:\s|$))/.test(key)) invalid(row.line, 'Invalid mapping key.');
        put(result, /^['"]/.test(key) ? inline(key, row.line) : key, item, row.line);
      }
    }
    return result;
  }
  const result = rows.length ? block() : Object.create(null);
  if (i < rows.length) invalid(rows[i].line, 'Unexpected indentation or mapping entry.');
  if (!mapping(result)) invalid(2, 'Frontmatter is not a mapping.');
  return result;
}

function frontmatter(lines) {
  if (lines[0] !== '---') return { meta: {}, start: 0, reason: 'no frontmatter' };
  const end = lines.indexOf('---', 1);
  if (end < 0) return { meta: {}, start: lines.length, reason: 'frontmatter is not closed', code: 'E002', line: 1 };
  try {
    return { meta: yaml(lines.slice(1, end)), start: end + 1 };
  } catch (error) {
    if (!(error instanceof SyntaxError)) throw error;
    const reason = error.message === 'Frontmatter is not a mapping.' ? 'frontmatter is not a mapping' : 'frontmatter does not parse';
    return { meta: {}, start: end + 1, reason, code: error.code, line: error.line, message: error.message };
  }
}

// ---------------------------------------------------------------- bundles and paths

/** Collect the names once. Resolving a link later never needs to open the path supplied in a document. */
function inventory(root) {
  const paths = new Map([['.', 'directory']]);
  const parents = new Set();
  function visit(dir, real) {
    parents.add(real);
    for (const entry of readdirSync(join(root, dir), { withFileTypes: true })) {
      if (entry.name.startsWith('.')) continue;
      const path = posix.join(dir, entry.name);
      let target = join(real, entry.name);
      let kind = entry;
      if (entry.isSymbolicLink()) {
        try {
          target = realpathSync(target);
        } catch (error) {
          if (['ENOENT', 'ELOOP', 'ENOTDIR'].includes(error.code)) continue;
          throw error;
        }
        const rel = relative(root, target);
        if (isAbsolute(rel) || rel === '..' || rel.startsWith('..' + sep)) {
          paths.set(path, 'external');
          continue;
        }
        if (rel.split(sep).some((part) => part.startsWith('.'))) continue;
        kind = statSync(target);
      }
      if (kind.isDirectory()) {
        paths.set(path, 'directory');
        if (!parents.has(target)) visit(path, target);
      } else if (kind.isFile()) {
        paths.set(path, 'file');
      }
    }
    parents.delete(real);
  }
  visit('.', root);
  return paths;
}

function read(root, path) {
  return readFileSync(join(root, path), 'utf8').replace(/^\uFEFF/, '').split(/\r\n?|\n/);
}

function bundleAt(folder) {
  if (!statSync(folder, { throwIfNoEntry: false })?.isDirectory()) throw new Error(`${folder} is not a directory.`);
  const root = realpathSync(folder);
  const paths = inventory(root);
  const files = [...paths.keys()].filter((path) => path.endsWith('.md') && paths.get(path) === 'file').sort();
  const index = paths.get('index.md') === 'file' ? read(root, 'index.md') : null;
  const header = index && frontmatter(index);
  const meta = header?.meta ?? {};
  const version = optional(meta.okf_version);
  const declared = /^\d+(?:\.\d+)*$/.test(version) ? version.split('.').map(Number) : null;
  const fallback = !declared || (declared[0] === 0 && ((declared[1] ?? 0) < 2 || (declared[1] === 2 && declared.length === 2)));
  return { root, paths, files, index, header, meta, fallback };
}

function resolvePath(bundle, source, target, field = false) {
  if (typeof target !== 'string' || /^(?:[a-z][a-z0-9+.-]*:|\/\/)/i.test(target)) return { kind: 'external' };
  let clean = target.split(/[?#]/, 1)[0];
  try {
    clean = decodeURIComponent(clean);
  } catch {
    // A literal percent sign can be part of a filename.
  }
  if (!clean) return { kind: 'found', path: source };
  const rooted = clean.startsWith('/');
  const path = posix.join(rooted ? '.' : posix.dirname(source), clean).replace(/\/$/, '');
  if (path === '..' || path.startsWith('../')) return { kind: 'external' };
  for (let part = path; part !== '.'; part = posix.dirname(part)) {
    if (bundle.paths.get(part) === 'external') return { kind: 'external' };
  }
  if (bundle.paths.has(path)) return { kind: 'found', path };
  if (field && bundle.fallback && !rooted) {
    const other = posix.normalize(clean).replace(/\/$/, '');
    if (['file', 'directory'].includes(bundle.paths.get(other))) return { kind: 'fallback', path: other };
  }
  return { kind: 'missing' };
}

// ---------------------------------------------------------------- time and trust

const date = /^\d{4}-\d{2}-\d{2}$/;
const dateTime = /^\d{4}-\d{2}-\d{2}[Tt]\d{2}:\d{2}:\d{2}(\.\d+)?([Zz]|[+-]\d{2}:\d{2})$/;
const actor = /^([^\s/:]+\/\S+|[A-Za-z][A-Za-z0-9+.-]*:\S+)$/;
const statuses = ['draft', 'stable', 'deprecated'];

/** Date.parse rolls February 30 into March. Check the calendar day separately and compare at microsecond precision. */
function instant(value) {
  if (typeof value !== 'string' || (!date.test(value) && !dateTime.test(value))) return null;
  const day = value.slice(0, 10);
  const midnight = Date.parse(day);
  if (!Number.isFinite(midnight) || new Date(midnight).toISOString().slice(0, 10) !== day || day.startsWith('0000')) return null;
  if (value.length > 10 && Number(value.slice(11, 13)) > 23) return null;
  const ms = Date.parse(value.toUpperCase());
  if (!Number.isFinite(ms)) return null;
  const fraction = value.match(/\.(\d+)/)?.[1] ?? '';
  return BigInt(ms) * 1000n + BigInt(fraction.padEnd(6, '0').slice(3, 6));
}

function verification(meta) {
  const generated = (mapping(meta.generated) && meta.generated.at) || meta.timestamp;
  const changed = instant(generated);
  const events = list(meta.verified).filter((event) => mapping(event) && !blank(event.by) && instant(event.at) !== null);
  const current = events.filter((event) => changed === null || instant(event.at) >= changed);
  const human = current.some((event) => typeof event.by === 'string' && event.by.startsWith('human:'));
  return {
    generated_at: optional(generated),
    trust: human ? 'human-reviewed' : current.length ? 'machine-confirmed' : 'unverified',
    verified_before_change: events.length > 0 && !current.length,
  };
}

// ---------------------------------------------------------------- Markdown

/** The index, citations and computation checks all have to agree on what is code. */
function body(lines, start) {
  const links = [];
  const citations = new Map();
  let fence = null;
  let section = 0;
  let fences = 0;
  for (let i = start; i < lines.length; i++) {
    const raw = lines[i];
    if (fence) {
      if (fence.test(raw)) fence = null;
      continue;
    }
    if (/^(?: {4}| *\t)/.test(raw)) continue;
    const opening = /^ {0,3}(`{3,}|~{3,})/.exec(raw);
    if (opening) {
      const mark = opening[1];
      fence = new RegExp(`^ {0,3}${mark[0]}{${mark.length},}\\s*$`);
      if (section) fences++;
      continue;
    }
    const heading = /^ {0,3}(#{1,6})\s+(.*?)\s*#*\s*$/.exec(raw);
    if (heading) {
      const depth = heading[1].length;
      if (depth <= section) section = 0;
      if (!section && heading[2].toLowerCase() === 'computation') section = depth;
    }
    const prose = raw.replace(/(?<!`)(`+)(?!`).*?(?<!`)\1(?!`)/g, '');
    for (const [, label] of prose.matchAll(/\[\^([^\]\s]+)\]/g)) {
      if (!citations.has(label)) citations.set(label, i + 1);
    }
    const link = /(?<!!)\[[^\]]*\]\(\s*(?:<([^>]+)>|((?:[^\s()]|\([^()]*\))+))(?:\s+(?:"[^"]*"|'[^']*'))?\s*\)/g;
    for (const [, angle, bare] of prose.matchAll(link)) {
      const target = angle ?? bare;
      if (!target.startsWith('#')) links.push({ target, line: i + 1 });
    }
  }
  return { links, citations, fences };
}

// ---------------------------------------------------------------- validation

const fields = new Set([
  'type', 'title', 'description', 'resource', 'tags', 'sources', 'usage_window', 'generated', 'verified',
  'status', 'superseded_by', 'stale_after', 'runtime', 'parameters', 'computation', 'executor', 'attester', 'timestamp',
]);
const spdx = /^[A-Za-z0-9.+-]+( (AND|OR|WITH) [A-Za-z0-9.+-]+)*$/;
const concept = (meta) => typeof meta.type === 'string' && !blank(meta.type);

function checkLog(lines, report) {
  if (lines[0] === '---') report('E006', 'Remove the frontmatter from log.md.');
  let previous;
  for (const [index, line] of lines.entries()) {
    if (!line.startsWith('## ')) continue;
    const heading = line.slice(3).trim();
    if (!date.test(heading) || instant(heading) === null) {
      report('E005', 'Use a YYYY-MM-DD date for each log heading.', index + 1);
      continue;
    }
    if (previous && heading > previous) report('W118', `Put ${heading} before ${previous} so the newest date comes first.`, index + 1);
    previous = heading;
  }
}

function checkActor(field, value, report) {
  if (typeof value !== 'string' || !actor.test(value)) report('W103', `Use producer/version or scheme:id for ${field}.`);
}

function checkTime(field, value, report, event = false) {
  if (instant(value) === null) report('W101', `Use an RFC 3339 date or a date-time with an offset for ${field}.`);
  else if (event && date.test(value)) report('W122', `Include a time and offset in ${field} to compare it with other events.`);
}

function checkTrust(meta, report) {
  const { generated } = meta;
  if (!blank(generated)) {
    if (!mapping(generated) || blank(generated.by)) {
      report('W102', 'Give generated a mapping with a by field.');
    } else {
      checkActor('generated.by', generated.by, report);
    }
    if (mapping(generated) && !blank(generated.at)) checkTime('generated.at', generated.at, report, true);
  }
  for (const [i, event] of list(meta.verified).entries()) {
    const field = `verified[${i}]`;
    if (!mapping(event) || blank(event.by) || blank(event.at)) {
      report('W104', `${field} needs both by and at.`);
      continue;
    }
    checkActor(field + '.by', event.by, report);
    checkTime(field + '.at', event.at, report, true);
  }
  if (mapping(generated) && !blank(generated.at) && verification(meta).verified_before_change) {
    report('I204', 'All verification events predate generated.at. The concept is unverified.');
  }
}

function checkWindow(field, window, report) {
  if (blank(window)) return;
  if (!mapping(window) || blank(window.from) || blank(window.to)) {
    report('W101', `${field} needs both from and to timestamps.`);
    return;
  }
  checkTime(field + '.from', window.from, report);
  checkTime(field + '.to', window.to, report);
}

function checkSources(meta, citations, report, checkPath) {
  const ids = new Set();
  checkWindow('usage_window', meta.usage_window, report);
  for (const [i, source] of list(meta.sources).entries()) {
    const field = `sources[${i}]`;
    if (!mapping(source) || blank(source.resource)) {
      report('W106', `${field} needs a resource.`);
      continue;
    }
    if (!blank(source.id)) {
      const id = string(source.id);
      if (ids.has(id)) report('W107', `${field} repeats the source id ${id}.`);
      ids.add(id);
    }
    if (!blank(source.author)) checkActor(field + '.author', source.author, report);
    if (!blank(source.last_modified)) checkTime(field + '.last_modified', source.last_modified, report);
    checkWindow(field + '.usage_window', source.usage_window, report);
    if (!blank(source.usage_count) && blank(source.usage_window) && blank(meta.usage_window)) {
      report('W109', `Give ${field}.usage_count a usage_window here or at the top level.`);
    }
    if (typeof source.resource === 'string' && !/\s/.test(source.resource)) checkPath(field + '.resource', source.resource);
  }
  for (const [label, line] of citations) {
    if (!ids.has(label)) report('W108', `No source has the id cited by [^${label}].`, line);
  }
}

function checkComputation(meta, fences, report, checkPath) {
  if (blank(meta.runtime)) report('W111', 'An Attested Computation needs a runtime.');
  checkPath('computation', meta.computation);
  if (blank(meta.computation) === (fences === 0)) {
    report('W112', 'Provide either a computation path or a fenced code block under a Computation heading.');
  }
  if (fences > 1) report('W126', `The Computation section has ${fences} code blocks. Keep just one.`);
  for (const [i, param] of list(meta.parameters).entries()) {
    if (!mapping(param) || blank(param.name) || blank(param.type)) report('W113', `parameters[${i}] needs a name and type.`);
  }
  for (const key of ['executor', 'attester']) {
    const value = meta[key];
    if (blank(value)) continue;
    if (!mapping(value) || blank(value.resource)) {
      report('W114', `Give ${key} a mapping with a resource field.`);
      continue;
    }
    if (key === 'executor' && !Array.isArray(value.receipt)) report('W114', 'List the fields returned by a run in executor.receipt.');
    checkPath(key + '.resource', value.resource);
  }
  if (blank(meta.attester)) report('I205', 'Without an attester the result cannot be shown as attested.');
}

function checkConcept(bundle, path, meta, markdown, now, report) {
  function checkPath(field, value) {
    if (typeof value !== 'string' || blank(value)) return;
    const { kind } = resolvePath(bundle, path, value, true);
    if (kind === 'missing') report('W116', `${field} points to a missing path ${value}.`);
    if (kind === 'fallback') report('W119', `${field} resolves only from the bundle root under v0.2. Write /${value}.`);
  }

  if (!blank(meta.tags) && !Array.isArray(meta.tags)) {
    const commas = typeof meta.tags === 'string' && meta.tags.includes(',');
    report('W110', 'Write tags as a YAML list.' + (commas ? ' Commas in a string give a single tag.' : ''));
  }
  if (!blank(meta.status) && !statuses.includes(meta.status)) report('W105', 'Use draft, stable or deprecated for status.');
  if (!blank(meta.superseded_by) && meta.status !== 'deprecated') report('W123', 'Only deprecated concepts use superseded_by.');
  checkPath('superseded_by', meta.superseded_by);
  checkPath('resource', meta.resource);
  checkTrust(meta, report);
  checkSources(meta, markdown.citations, report, checkPath);
  if (!blank(meta.stale_after)) {
    const when = instant(meta.stale_after);
    if (when === null) report('W101', 'Invalid stale_after. Consumers will treat this concept as stale.');
    else if (now >= when) report('I201', `This concept has been stale since ${meta.stale_after}.`);
  }
  if (meta.type === 'Attested Computation') checkComputation(meta, markdown.fences, report, checkPath);
  const unknown = Object.keys(meta).filter((key) => !fields.has(key) && !key.startsWith('x-'));
  if (unknown.length) report('I203', `Use the x- prefix for extension keys such as ${unknown.sort().join(', ')}.`);
}

/** Add the directory to its parent's listing even when its only concepts lie several levels deeper. */
function checkCoverage(concepts, indexes, add) {
  const seen = new Set();
  for (const path of concepts) {
    for (let item = path; item !== '.' && !seen.has(item); item = posix.dirname(item)) {
      seen.add(item);
      const index = posix.join(posix.dirname(item), 'index.md');
      if (indexes.has(index) && !indexes.get(index).has(item)) {
        add(index, 'W127', `Add a link to ${posix.basename(item)}${item === path ? '' : '/'} in this index.`, null);
      }
    }
  }
}

function check(bundle, now) {
  const findings = [];
  const concepts = [];
  const indexes = new Map();
  function add(path, code, message, line = 1) {
    const level = { E: 'error', W: 'warning', I: 'info' }[code[0]];
    findings.push({ path, line, level, code, message });
  }
  if (!bundle.index) add('.', 'W125', 'Add a root index.md with okf_version: "0.3".', null);
  for (const path of bundle.files) {
    const report = (code, message, line) => add(path, code, message, line);
    const root = path === 'index.md';
    const lines = root ? bundle.index : read(bundle.root, path);
    const name = posix.basename(path);
    if (name === 'log.md') {
      checkLog(lines, report);
      continue;
    }
    const index = name === 'index.md';
    const header = root ? bundle.header : frontmatter(lines);
    const { meta, start, code, line, message, reason } = header;
    if (index && !root && start) report('E004', 'Remove the frontmatter from a subdirectory index.md.');
    else if (code) {
      report(code, message ?? 'Frontmatter needs a closing --- line.', line);
      continue;
    }
    if (root) {
      if (blank(meta.okf_version)) report('W125', 'Add okf_version: "0.3" to the root index.md frontmatter.');
      else if (typeof meta.okf_version !== 'string') report('W117', 'Quote okf_version as a string, for example "0.3".');
      if (typeof meta.license === 'string' && !spdx.test(meta.license)) {
        const license = resolvePath(bundle, path, meta.license, true);
        if (blank(meta.license) || bundle.paths.get(license.path) !== 'file') {
          report('W116', 'Use an SPDX expression or a path to a licence file in the bundle for license.');
        }
      }
    }
    if (!index) {
      for (const key of ['type', 'title', 'description', 'status']) {
        if (meta[key] != null && typeof meta[key] !== 'string') report('W117', `Quote ${key} as a string.`);
      }
      if (!concept(meta)) {
        report('W120', reason ? 'This file has no frontmatter.' : 'A concept needs a non-empty type string.');
        continue;
      }
      concepts.push(path);
    }
    const markdown = body(lines, start);
    const linked = new Set();
    for (const link of markdown.links) {
      const target = resolvePath(bundle, path, link.target);
      if (target.kind === 'missing') report('W115', `Link target ${link.target} is missing from the bundle.`, link.line);
      else if (target.path) linked.add(target.path);
    }
    if (index) indexes.set(path, linked);
    else checkConcept(bundle, path, meta, markdown, now, report);
  }
  checkCoverage(concepts, indexes, add);
  const count = (level) => findings.filter((item) => item.level === level).length;
  return {
    bundle: bundle.root, okf_version: bundle.meta.okf_version ?? null, files_checked: bundle.files.length,
    errors: count('error'), warnings: count('warning'), info: count('info'), findings,
  };
}

// ---------------------------------------------------------------- scanning

function describe(bundle, path, meta, now) {
  const trust = verification(meta);
  const notes = [];
  const deadline = instant(meta.stale_after);
  const malformed = !blank(meta.stale_after) && deadline === null;
  if (malformed) notes.push(`stale_after ${JSON.stringify(meta.stale_after)} is malformed, so the concept counts as stale`);
  if (trust.verified_before_change) notes.push('verified only before the last change');
  const status = optional(meta.status) ?? 'stable';
  if (!statuses.includes(status)) notes.push(`unknown status ${JSON.stringify(status)} is not current`);
  const replacement = status === 'deprecated' && !blank(meta.superseded_by)
    ? resolvePath(bundle, path, meta.superseded_by, true).path : null;
  const stem = posix.basename(path, '.md').replace(/[-_]/g, ' ').trim();
  return {
    id: path.slice(0, -3), path, type: meta.type, title: optional(meta.title) ?? stem, description: meta.description ?? null,
    tags: list(meta.tags).filter((tag) => !blank(tag)).map(string), resource: meta.resource ?? null,
    status, current: status === 'stable' || status === 'draft', superseded_by: optional(meta.superseded_by),
    replacement_id: replacement?.endsWith('.md') && bundle.paths.get(replacement) === 'file' ? replacement.slice(0, -3) : null,
    ...trust, stale_after: optional(meta.stale_after), stale: malformed || (deadline !== null && now >= deadline),
    runtime: meta.runtime ?? null, notes,
  };
}

function matches(item, options, lines) {
  if (options.type && item.type.toLowerCase() !== options.type.toLowerCase()) return false;
  if (options.tag && !item.tags.some((tag) => tag.toLowerCase() === options.tag.toLowerCase())) return false;
  if (options.current && !item.current) return false;
  if (options.stale && !item.stale) return false;
  if (options.deprecated && item.status !== 'deprecated') return false;
  if (options.unverified && item.trust !== 'unverified') return false;
  if (!options.grep) return true;
  const text = [item.id, item.title, lines.join('\n')].join(' ');
  return text.toLowerCase().includes(options.grep.toLowerCase());
}

function scan(bundle, now, options) {
  const concepts = [];
  const skipped = [];
  const types = new Map();
  // Counts describe the whole bundle, even when the filters select no concepts.
  const summary = {
    concepts: 0, selected: 0, not_concepts: 0, types: {},
    trust: { 'human-reviewed': 0, 'machine-confirmed': 0, unverified: 0 },
    stale: 0, deprecated: 0, draft: 0, not_current: 0,
  };
  for (const path of bundle.files) {
    if (['index.md', 'log.md'].includes(posix.basename(path))) continue;
    const lines = read(bundle.root, path);
    const { meta, reason } = frontmatter(lines);
    if (reason || !concept(meta)) {
      skipped.push({ path, reason: reason ?? 'no type' });
      continue;
    }
    const item = describe(bundle, path, meta, now);
    types.set(item.type, (types.get(item.type) ?? 0) + 1);
    summary.concepts++;
    summary.trust[item.trust]++;
    if (item.stale) summary.stale++;
    if (item.status === 'deprecated') summary.deprecated++;
    if (item.status === 'draft') summary.draft++;
    if (!item.current) summary.not_current++;
    if (matches(item, options, lines)) concepts.push(item);
  }
  summary.selected = concepts.length;
  summary.not_concepts = skipped.length;
  summary.types = Object.fromEntries([...types].sort((a, b) => b[1] - a[1]));
  const { title = null, description = null, license = null, okf_version } = bundle.meta;
  return {
    bundle: { path: bundle.root, title, description, license },
    okf_version: optional(okf_version), now: options.now, summary, concepts, not_concepts: skipped,
  };
}

// ---------------------------------------------------------------- command line

function printCheck({ findings, files_checked, errors, warnings, info }) {
  for (const { path, line, level, code, message } of findings) {
    console.log(`${path}${line ? ':' + line : ''}: ${level} ${code} ${message}`);
  }
  const verdict = errors ? 'not conformant' : 'conformant';
  console.log(`${files_checked} files checked: ${errors} errors, ${warnings} warnings, ${info} info. The bundle is ${verdict}.`);
}

function printScan({ bundle, summary, concepts, not_concepts }) {
  console.log(`${optional(bundle.title) ?? bundle.path}: ${summary.selected} of ${summary.concepts} concepts, ${summary.stale} stale, ${summary.deprecated} deprecated.`);
  for (const item of concepts) {
    const details = [item.trust, item.status];
    if (item.stale) details.push('stale');
    else if (item.stale_after) details.push(`fresh until ${item.stale_after}`);
    if (item.status === 'deprecated' && item.superseded_by) details.push(`superseded by ${item.replacement_id ?? item.superseded_by}`);
    console.log(`${item.id} [${item.type}] ${details.join(', ')}`);
    console.log(`  ${item.title}${item.description ? ': ' + string(item.description) : ''}`);
    for (const note of item.notes) console.log(`  ${note}`);
  }
  for (const { path, reason } of not_concepts) console.log(`Skipped ${path} (${reason})`);
}

function main([command, ...args]) {
  const usage = 'Usage: node scripts/okf.mjs check|scan [bundle] [options]';
  if (command !== 'check' && command !== 'scan') throw new Error(usage);
  const flag = { type: 'boolean' };
  const argument = { type: 'string' };
  const options = command === 'check' ? { strict: flag } : {
    type: argument, tag: argument, grep: argument, current: flag, stale: flag, deprecated: flag, unverified: flag,
  };
  const { values, positionals } = parseArgs({
    args, allowPositionals: true, options: { ...options, json: flag, now: argument },
  });
  if (positionals.length > 1) throw new Error(usage);
  values.now ??= new Date().toISOString();
  const now = instant(values.now);
  if (now === null || !dateTime.test(values.now)) throw new Error('--now needs an RFC 3339 date-time with an offset.');
  const bundle = bundleAt(positionals[0] ?? 'knowledge');
  const result = command === 'check' ? check(bundle, now) : scan(bundle, now, values);
  if (values.json) console.log(JSON.stringify(result, null, 2));
  else if (command === 'check') printCheck(result);
  else printScan(result);
  if (command === 'check' && (result.errors || (values.strict && result.warnings))) process.exitCode = 1;
}

try {
  main(process.argv.slice(2));
} catch (error) {
  console.error(`okf.mjs: ${error.message}`);
  process.exitCode = 2;
}
