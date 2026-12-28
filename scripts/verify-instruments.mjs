// Run after fetching the packs. --stage-pages also prepares the embedded catalogue in a
// disposable Pages checkout. Desktop releases always require the entire current library.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const folder = join(root, 'assets/instruments');
const catalogue = join(root, 'crates/rh-dsp/presets/instruments.json');
const sha = (bytes) => createHash('sha256').update(bytes).digest('hex');
const cargo = (...args) => execFileSync('cargo', args, { cwd: root, stdio: 'inherit' });

// Only this immutable instruments-1 manifest may serve a partial library. Remove this
// transition when the full set ships. A tag name alone cannot select the exception.
const original = '09985ba11b4e8a23a98b1f077297a7d2b30ae69c24a43341a82261e2c9052e1b';
const originalCredits = '343de70117198584dfb4324704ce086af40feaed64173873be5d26b5203f5895';
const manifest = readFileSync(join(folder, 'SHA256SUMS'), 'utf8').replaceAll('\r\n', '\n');
const stageOriginal = process.argv[2] === '--stage-pages' && sha(manifest) === original;

if (stageOriginal) {
  const sums = readdirSync(folder).filter((name) => name.endsWith('.rhpack')).sort()
    .map((name) => sha(readFileSync(join(folder, name))) + '  ' + name);
  assert.equal(manifest, ['# release: instruments-1', ...sums, ''].join('\n'), 'Unexpected Pages packs');
} else {
  execFileSync(process.execPath, ['scripts/instrument-sums.mjs', '--check'], { cwd: root, stdio: 'inherit' });
  cargo('test', '--locked', '-p', 'rh-pack', '--test', 'shipped');
}

cargo('test', '--locked', '-p', 'rh-dsp', '--lib',
  'samples::tests::the_projects_own_packs_are_within_the_limits', '--', '--ignored', '--exact', '--nocapture');

if (stageOriginal) {
  const temp = mkdtempSync(join(tmpdir(), 'roadie-'));
  try {
    const list = join(temp, 'instruments.json');
    const credits = join(temp, 'CREDITS.md');
    cargo('run', '--quiet', '--locked', '-p', 'rh-pack', '--', 'list', folder, '--catalog', list, '--credits', credits);
    const text = readFileSync(credits);
    assert.equal(sha(text), originalCredits, 'Credits differ from instruments-1');
    // Keep all preset references, including stand-ins. Three reused IDs have older
    // recordings, so take the entire entry (including key range and credit) from disk.
    const available = new Map(JSON.parse(readFileSync(list, 'utf8')).map((info) => [info.id, info]));
    const current = JSON.parse(readFileSync(catalogue, 'utf8'));
    const staged = current.map((info) => available.get(info.id) ?? {
      ...info, sizeMb: 0, credit: 'This build uses a modelled sound. The recording is unavailable.',
    });
    assert.equal(staged.filter((info) => available.has(info.id)).length, available.size);
    writeFileSync(catalogue, JSON.stringify(staged, null, 2) + '\n');
    writeFileSync(join(folder, 'CREDITS.md'), text);
    console.log(`Pages has ${available.size} recordings and ${current.length - available.size} modelled substitutes.`);
  } finally {
    rmSync(temp, { recursive: true, force: true });
  }
}
