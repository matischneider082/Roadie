#!/usr/bin/env node
/**
 * Writes assets/instruments/SHA256SUMS: which recorded instruments belong to this version of the code, what exactly
 * is in them, and which release on GitHub has them. The workflows fetch the packs by this list and refuse any other.
 *
 *   node scripts/instrument-sums.mjs instruments-1      write it for a release of this name
 *   node scripts/instrument-sums.mjs --check            is everything as the list says?
 *
 * Both first make sure that the packs, the catalogue in the app and the credits name the same instruments, and that
 * every recipe has a licence that allows passing the recordings on. docs/develop/make-a-release.md has the rest.
 */
import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const folder = join(root, 'assets', 'instruments');
const file = join(folder, 'SHA256SUMS');
const PACK = '.rhpack';
const wrong = [];

const packs = readdirSync(folder).filter((name) => name.endsWith(PACK)).sort();
const ids = packs.map((name) => name.slice(0, -PACK.length));
if (packs.length === 0) wrong.push(`There are no packs in ${folder}.`);
for (const id of ids) if (!/^[a-z0-9][a-z0-9-]{0,63}$/.test(id)) wrong.push(`${id}: only small letters, digits and hyphens, please.`);

const catalogue = JSON.parse(readFileSync(join(root, 'crates/rh-dsp/presets/instruments.json'), 'utf8')).map((one) => one.id);
for (const id of ids) if (!catalogue.includes(id)) wrong.push(`${id} is not in instruments.json. Run "rh-pack list".`);
for (const id of catalogue) if (!ids.includes(id)) wrong.push(`${id} is in instruments.json, but there is no pack of it.`);

const credits = existsSync(join(folder, 'CREDITS.md')) ? readFileSync(join(folder, 'CREDITS.md'), 'utf8') : '';
for (const id of ids) {
  if (!credits.includes(`(\`${id}\`)`)) wrong.push(`${id} is not in CREDITS.md. Run "rh-pack list".`);
  const recipe = join(root, 'crates/rh-pack/recipes', `${id}.json`);
  if (!existsSync(recipe)) {
    wrong.push(`${id} has no recipe, so nobody can tell where it came from.`);
    continue;
  }
  const { licence = '', credit = '', sources = [] } = JSON.parse(readFileSync(recipe, 'utf8'));
  // The SFZ port names DRSKit v1.0. Its original archive carries an NC notice.
  // See docs/develop/licences.md before clearing or replacing this source.
  if (sources.some((source) => source.github?.toLowerCase() === 'sfzinstruments/drumgizmo.drskit'
    && source.commit === 'b01448990a31f722542f1812e56159a97a6a2a82')) {
    wrong.push(`${id}: DRSKit v1.0 has conflicting recording licences. Resolve the source before distribution.`);
  }
  if (!/\bCC0\b|public domain|\bCC BY \d/i.test(licence) || /\b(NC|ND|SA)\b|non-?commercial/i.test(licence)) wrong.push(`${id}: "${licence}" does not allow this.`);
  if (credit && !credits.includes(credit)) wrong.push(`${id}: CREDITS.md has another credit than the recipe. Run "rh-pack list".`);
  // This licence wants to be linked to, not only named.
  for (const [, number] of licence.matchAll(/CC BY (\d\.\d)/g)) {
    if (!credits.includes(`creativecommons.org/licenses/by/${number}/`)) wrong.push(`CREDITS.md names CC BY ${number} without a link to it.`);
  }
}

const release = process.argv.slice(2).find((word) => !word.startsWith('--'));
const sums = packs.map((name) => `${createHash('sha256').update(readFileSync(join(folder, name))).digest('hex')}  ${name}`);

if (process.argv.includes('--check')) {
  if (!existsSync(file)) wrong.push('SHA256SUMS does not exist yet.');
  const lines = existsSync(file) ? readFileSync(file, 'utf8').split(/\r?\n/) : [];
  if (!/^# release: [A-Za-z0-9][\w.-]{0,63}$/.test(lines[0])) wrong.push('Missing or invalid release tag.');
  const listed = lines.filter((line) => line && !line.startsWith('#'));
  if (listed.length !== sums.length) wrong.push('Expected one checksum per pack.');
  for (const line of sums) if (!listed.includes(line)) wrong.push(`${line.slice(66)} is not the one in SHA256SUMS.`);
  for (const line of listed) if (!packs.includes(line.slice(66))) wrong.push(`${line.slice(66)} is in SHA256SUMS, but not here.`);
} else if (!/^[A-Za-z0-9][\w.-]{0,63}$/.test(release ?? '')) {
  wrong.push('Say which release the packs will be in, for example instruments-1. A release that people already use keeps its packs, so changed ones need a new number.');
}

if (wrong.length) {
  console.error([...new Set(wrong)].join('\n'));
  process.exitCode = 1;
} else if (process.argv.includes('--check')) {
  console.log(`${packs.length} packs are as SHA256SUMS says.`);
} else {
  writeFileSync(file, `# release: ${release}\n${sums.join('\n')}\n`);
  console.log(`SHA256SUMS lists ${packs.length} packs for the release ${release}.`);
}
