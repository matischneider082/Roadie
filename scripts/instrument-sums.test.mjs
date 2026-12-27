import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';

// Exercise the release command in isolation. These bytes only test the manifest.
// The Linux web job separately opens and decodes the published packs.
test('manifest rejects duplicate entries, changed bytes and the disputed DRSKit source', (t) => {
  const root = mkdtempSync(join(tmpdir(), 'roadie-sums-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const put = (name, text) => writeFileSync(join(root, name), text);
  for (const dir of ['scripts', 'assets/instruments', 'crates/rh-dsp/presets', 'crates/rh-pack/recipes']) {
    mkdirSync(join(root, dir), { recursive: true });
  }
  copyFileSync(new URL('./instrument-sums.mjs', import.meta.url), join(root, 'scripts/instrument-sums.mjs'));
  const run = (arg) => spawnSync(process.execPath, ['scripts/instrument-sums.mjs', arg], { cwd: root, encoding: 'utf8' });
  const recipe = { licence: 'CC0 1.0', credit: 'Fixture' };
  const path = 'crates/rh-pack/recipes/kit.json';
  const pack = 'assets/instruments/kit.rhpack';
  const file = 'assets/instruments/SHA256SUMS';
  put(path, JSON.stringify(recipe));
  put('crates/rh-dsp/presets/instruments.json', '[{"id":"kit"}]');
  put('assets/instruments/CREDITS.md', 'Fixture (`kit`)');
  put(pack, 'audio');
  assert.equal(run('instruments-test').status, 0);
  assert.equal(run('--check').status, 0);
  const manifest = readFileSync(join(root, file), 'utf8');
  put(file, manifest + manifest.split('\n')[1] + '\n');
  assert.equal(run('--check').status, 1);
  put(file, manifest);
  put(pack, 'other');
  assert.equal(run('--check').status, 1);
  put(pack, 'audio');
  put(path, JSON.stringify({ ...recipe, sources: [{
    github: 'sfzinstruments/DrumGizmo.DRSKit', commit: 'b01448990a31f722542f1812e56159a97a6a2a82',
  }] }));
  for (const arg of ['--check', 'instruments-next']) {
    const result = run(arg);
    assert.equal(result.status, 1);
    assert.match(result.stderr, /DRSKit v1\.0/);
  }
  assert.equal(readFileSync(join(root, file), 'utf8'), manifest);
});
