#!/usr/bin/env node
/**
 * Looks through everything git would publish for things that should not be public: the name this computer knows you
 * by, folder names with a person's name in them, e-mail addresses, keys, details inside pictures, recordings of
 * somebody playing, and files that are too large. It runs on every pull request, and by hand before a commit:
 *
 *   node .github/scripts/nothing-private.mjs              what the next commit would publish
 *   node .github/scripts/nothing-private.mjs --commits    also everything in earlier commits, and who made them
 *
 * What it finds is not printed, only where it is: on GitHub everybody can read what this says.
 */
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync, statSync } from 'node:fs';
import { homedir, hostname, userInfo } from 'node:os';
import { basename, delimiter, extname, isAbsolute, join } from 'node:path';

const LARGEST = 1_000_000;
/** Made of a few artificial notes, for tests. */
const ARTIFICIAL_PACK = /(^|\/)tests\/data\/tiny\.\w*pack$/;
/**
 * What a guitar sent while a person played. How somebody plays is theirs, so such files stay out unless they were
 * made up, which their name has to say: made-<what>.csv.
 */
const ARTIFICIAL_PLAYING = /(^|\/)made-[\w-]+\.csv$/;
/** Recordings whose player has agreed that they are public for good. One path each, with the date of the yes. */
const AGREED = new Set([]);

const PATTERNS = [
  // Names made up for tests and examples are fine.
  ['a home folder', /(?:[A-Z]:[\\/]+Users[\\/]+|\/(?:home|Users)\/)(?!Ana\b|you\b|name\b|runner|Public\b)[\p{L}\p{N}]/iu],
  ['a private key', /-----BEGIN [A-Z ]*PRIVATE KEY-----/],
  ['a key for a service', /\b(?:sk-(?!pretend|test)[\w-]{16,}|[sr]k_live_\w{16,}|AIza[\w-]{30,}|GOCSPX-[\w-]{20,}|ya29\.[\w-]{20,}|gh[pousr]_\w{30,}|github_pat_\w{30,}|glpat-[\w-]{20,}|xox[abprs]-[\w-]{10,}|(?:AKIA|ASIA)[A-Z0-9]{16}|npm_\w{30,}|hf_\w{30,}|eyJ[\w-]{16,}\.eyJ[\w-]{16,}\.[\w-]{16,})/],
  ['a secret', /(?:api[_-]?key|secret|token|passw(?:or)?d)["']?\s*[:=]\s*["'](?!not-a-real|pretend|test|0123456789)(?=[^"']*\d)(?=[^"']*[a-z])[\w+/=-]{24,}["']/i],
  ['a link to a live session', /trycloudflare\.com\/\S*#join=[\w-]{20,}/],
  ['the id of somebody\'s sound device', /\{0\.0\.[01]\.0{8}\}\.\{(?!0{8}|12345678)[\da-f]{8}-[\da-f-]{27}\}/i],
  ['the id of a Windows account', /\bS-1-5-21-\d{6,}-\d{6,}-\d{6,}-\d+/],
  // 192.168.1.20 is the example in texts and tests.
  ["an address in a home network", /(?<![\d.])(?!192\.168\.1\.20(?!\d))(?:192\.168|10\.\d{1,3}|172\.(?:1[6-9]|2\d|3[01]))\.\d{1,3}\.\d{1,3}(?![\d.])/],
  ["the address of a network card", /(?<![\w:-])[\da-f]{2}([:-])(?:[\da-f]{2}\1){4}[\da-f]{2}(?![\w:-])/i],
  ["a key in a header or a link", /\bBearer\s+(?!pretend|test)[\w.~+\/-]{20,}|[?&](?:token|key|secret|signature)=[\w-]{20,}/i],
  ["the name or password of a Wi-Fi", /\bSSID\b\s*[:=]?\s*["\x27]\w/i],
  ["a note about the owner, or a chat", /\bthe owner(?:\x27s (?:screen|computer|laptop|guitar|playing|name)| said| says| wants| asked)\b|^(?:Human|Assistant): /i],
];
const MAIL = /[\w.+-]+@[\w-]+(?:\.[\w-]+)*\.[a-z]{2,}/gi;
/** Addresses that belong to nobody. */
const NOBODY = /^(?:no-?reply@|git@)|@(?:[\w-]+\.)*example(?:\.\w+)?$|@users\.noreply\.github\.com$|\.(?:test|invalid|example)$/i;

/** With its folder, because Windows would also start a git.exe that lies in the project. */
const git = (process.env.PATH ?? '').split(delimiter).filter(isAbsolute)
  .map((folder) => join(folder, process.platform === 'win32' ? 'git.exe' : 'git')).find((file) => existsSync(file));
function ask(words, input) {
  const asked = spawnSync(git, words, { input, maxBuffer: 1 << 30 });
  return asked.status === 0 ? asked.stdout : null;
}
if (!git || !ask(['rev-parse', '--git-dir'])) {
  console.error('Run this inside the project, with git installed.');
  process.exit(2);
}

// ---------------------------------------------------------------- whose computer this is

/** Names that say nothing about anybody. */
const GENERAL = /^(?:admin|administrator|root|user|users|home|guest|runner|runneradmin|ubuntu|debian|vscode|codespace|node|dev|test|localhost|desktop|laptop|computer|github|roadie)$/i;

/** What this computer calls the person who runs this, as patterns. */
function ownNames() {
  const setting = (name) => ask(['config', name])?.toString('utf8').trim() ?? '';
  const mail = setting('user.email');
  const names = [
    ['your user name', userInfo().username],
    ['the name of your home folder', basename(homedir())],
    ['the name of this computer', hostname()],
    // The name in commits is public anyway when it is the one the project is under.
    ['your name in git', setting('user.name')],
    ...(NOBODY.test(mail) ? [] : [['your e-mail address', mail], ['the first part of your e-mail address', mail.split('@')[0]]]),
  ];
  // More to look for, such as your full name or the name of your Wi-Fi: OWN_NAMES="First Last;My network"
  for (const name of (process.env.OWN_NAMES ?? "").split(";")) names.push(["a name from OWN_NAMES", name.trim()]);
  if (!process.env.CI && !setting("user.name") && !process.env.OWN_NAMES) console.log("Git knows no name here, so your full name was not looked for. Set OWN_NAMES.");
  const project = ownerOfThis();
  const seen = new Set();
  return names.filter(([, name]) => {
    const key = name.toLowerCase();
    if (name.length < 4 || GENERAL.test(name) || key === project || seen.has(key)) return false;
    seen.add(key);
    return true;
    // A longer name that begins the same is another name.
  }).map(([what, name]) => [what, new RegExp(`(?<![\\p{L}\\p{N}])${name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}(?![\\p{L}\\p{N}])`, 'iu')]);
}

/** The GitHub name in the project's own links. */
function ownerOfThis() {
  const readme = existsSync('README.md') ? readFileSync('README.md', 'utf8') : '';
  return /github\.com\/([\w-]+)\/roadie/i.exec(readme)?.[1].toLowerCase();
}

// ---------------------------------------------------------------- looking

const own = ownNames();
const found = [];

function look(file, bytes) {
  const hit = (what, line) => found.push(`${file}${line ? `:${line}` : ''}: ${what}`);
  if (bytes.length > LARGEST) hit(`${(bytes.length / 1e6).toFixed(1)} MB. Large files belong into a release`);
  const kind = extname(file).toLowerCase();
  if (/(^|\/)(?:scratch|tmp|temp|draft)[_-]/i.test(file)) hit("the name says that it is left over from trying something out");
  if (/\.(?:rh?oadie|cmidi|rhsound|cmsound)\.json$/i.test(file)) hit(`a song or a sound of somebody`);
  if (/^\.(wav|aiff?|flac|mp3|ogg|m4a|\w*pack|midi?|syx|mp4|mov|webm|zip|7z|gz|exe|dll|pdb|pem|key|pfx|p12|log|sqlite|db)$/.test(kind) && !ARTIFICIAL_PACK.test(file)) hit('files of this kind stay out of the repository');
  for (const what of detailsIn(kind, bytes)) hit(what);

  if (bytes.includes(0)) {
    // Programs, fonts and pictures have both kinds of text.
    for (const text of [bytes.toString('latin1'), bytes.toString('utf16le'), bytes.subarray(1).toString('utf16le')]) {
      for (const [what, pattern] of [PATTERNS[0], ...own]) if (pattern.test(text)) hit(`has ${what} in it`);
    }
    return;
  }
  const lines = bytes.toString('utf8').split('\n');
  lines.forEach((line, i) => {
    for (const [what, pattern] of PATTERNS) if (pattern.test(line)) hit(`looks like ${what}`, i + 1);
    for (const [what, pattern] of own) if (pattern.test(line)) hit(`has ${what} in it`, i + 1);
    if (line.includes('@') && (line.match(MAIL) ?? []).some((mail) => !NOBODY.test(mail))) hit('looks like an e-mail address', i + 1);
  });
  if (!ARTIFICIAL_PLAYING.test(file) && !AGREED.has(file) && isPlaying(lines)) hit('a recording of somebody playing. Make one up instead and call it made-<what>.csv, or ask the player');
}

/** Many lines in a row that are a time and the three bytes of a MIDI message. */
function isPlaying(lines) {
  let row = 0;
  return lines.some((line) => {
    const [status, one, two] = (/^[\s([{]*(?:\d+\s*,\s*){1,2}(\d{3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})[\s)\]},;]*$/.exec(line)?.slice(1) ?? []).map(Number);
    row = status >= 128 && status < 240 && one < 128 && two < 128 ? row + 1 : 0;
    return row >= 20;
  });
}

/** What pictures and sounds say about who made them, where and when. */
function* detailsIn(kind, bytes) {
  const say = (part) => `has a ${part} part, which can say who made it, where and when`;
  if (kind === '.png') {
    for (let at = 8; at + 8 <= bytes.length; at += 12 + bytes.readUInt32BE(at)) {
      const part = bytes.toString('latin1', at + 4, at + 8);
      if (/^(tEXt|zTXt|iTXt|eXIf|tIME)$/.test(part)) yield say(part);
    }
  }
  if (kind === '.webp') {
    for (let at = 12; at + 8 <= bytes.length; at += 8 + bytes.readUInt32LE(at + 4) + (bytes.readUInt32LE(at + 4) & 1)) {
      const part = bytes.toString('latin1', at, at + 4);
      if (/^(EXIF|XMP )$/.test(part)) yield say(part.trim());
    }
  }
  if (/^\.jpe?g$/.test(kind) && (bytes.includes('Exif\0') || bytes.includes('ns.adobe.com/xap'))) yield 'has camera details in it';
  if (/^\.(aac|mp3)$/.test(kind) && bytes.toString('latin1', 0, 3) === 'ID3') yield say('ID3');
  if (kind === '.svg' && /sodipodi:docname|inkscape:export-filename|<dc:creator/.test(bytes.toString('utf8'))) yield 'has details about who drew it';
}

// ---------------------------------------------------------------- what the next commit would publish

const list = ask(['ls-files', '--cached', '--others', '--exclude-standard', '-z', '--full-name', ':/']).toString('utf8');
const top = ask(['rev-parse', '--show-toplevel']).toString('utf8').trim();
const files = list.split('\0').filter((file) => file && existsSync(join(top, file)) && statSync(join(top, file)).isFile());
for (const file of files) look(file, readFileSync(join(top, file)));
let what = `${files.length} files`;

// ---------------------------------------------------------------- what earlier commits publish as well

if (process.argv.includes('--commits')) {
  const commits = ask(['log', '--all', '-z', '--format=%h%n%ae%n%ce%n%an%n%cn%n%B'])?.toString('utf8').split('\0').filter(Boolean) ?? [];
  for (const commit of commits) {
    const [id, author, committer, ...text] = commit.split('\n');
    if ([author, committer].some((mail) => !NOBODY.test(mail))) found.push(`commit ${id}: shows an e-mail address that is not GitHub's no-reply address`);
    look(`commit ${id}`, Buffer.from(text.join('\n')));
  }
  const objects = (ask(['rev-list', '--objects', '--all'])?.toString('utf8') ?? '').split('\n').filter((line) => line.includes(' '));
  const paths = new Map(objects.map((line) => [line.slice(0, line.indexOf(' ')), line.slice(line.indexOf(' ') + 1)]));
  const answer = ask(['cat-file', '--batch'], `${[...paths.keys()].join('\n')}\n`) ?? Buffer.alloc(0);
  let blobs = 0;
  for (let at = 0; at < answer.length;) {
    const end = answer.indexOf(10, at);
    const [id, kind, size] = answer.toString('latin1', at, end).split(' ');
    if (kind === 'blob') {
      blobs++;
      look(`in a commit: ${paths.get(id)}`, answer.subarray(end + 1, end + 1 + Number(size)));
    }
    at = end + 2 + Number(size);
  }
  what += `, ${commits.length} commits and the ${blobs} files in them`;
}

const all = [...new Set(found)];
if (all.length) console.error(all.join('\n'));
console.log(`${what} looked at, ${all.length} to look into.`);
process.exitCode = all.length ? 1 : 0;
