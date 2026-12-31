#!/usr/bin/env node
/**
 * Builds the shared core for the browser: crates/rh-wasm -> apps/web/public/roadie.wasm
 * Beside it goes licences.txt, with the licences of everything of others in the browser app.
 *
 *   node scripts/build-wasm.mjs                 build, or stop with an explanation
 *   node scripts/build-wasm.mjs --allow-stale   if the build fails but an older file exists, warn
 *                                               and carry on with that (used by "npm run dev")
 *
 * CARGO_TARGET_DIR and CARGO_BUILD_JOBS are respected.
 */
import { spawn } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readFileSync, renameSync, statSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { delimiter, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { findCargo, writeLicences } from './licences.mjs';

// Use the same paths for Rust source remapping and the final binary check.
const TARGET = 'wasm32-unknown-unknown';
const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const cargoHome = resolve(process.env.CARGO_HOME || join(homedir(), '.cargo'));
const rustupHome = resolve(process.env.RUSTUP_HOME || join(homedir(), '.rustup'));
const output = join(root, 'apps', 'web', 'public', 'roadie.wasm');
const allowStale = process.argv.includes('--allow-stale');

// Development can reuse a previous build, but publication must stop on errors.
function fail(message) {
  if (allowStale && existsSync(output)) {
    const age = statSync(output).mtime.toLocaleString();
    console.warn(`\nWARNING: ${message}\nWARNING: carrying on with the older core built ${age}.\n`);
    process.exit(0);
  }
  console.error(`\n${message}\n`);
  process.exit(1);
}

/** Windows tools stop working near 260 characters, which a target folder in a deep project passes. */
function targetDir() {
  if (process.env.CARGO_TARGET_DIR) return resolve(process.env.CARGO_TARGET_DIR);
  const usual = join(root, 'target');
  if (process.platform !== 'win32' || usual.length < 100) return usual;
  const short = join(tmpdir(), 'roadie-target');
  console.log(`The project folder's path is long, so building in ${short}`);
  return short;
}

/** Shows cargo's progress as it goes and resolves to its exit code and messages. */
function build(cargo, target) {
  // Rust uses the last matching prefix, so the most specific folders go last.
  const flags = [
    '-Ctarget-feature=+simd128',
    `--remap-path-prefix=${homedir()}=home`,
    `--remap-path-prefix=${rustupHome}=rustup`,
    `--remap-path-prefix=${cargoHome}=cargo`,
    `--remap-path-prefix=${root}=.`,
  ];
  const child = spawn(cargo, ['build', '--release', '--target', TARGET, '-p', 'rh-wasm', '--lib'], {
    cwd: root,
    stdio: ['ignore', 'inherit', 'pipe'],
    env: {
      ...process.env,
      PATH: `${dirname(cargo)}${delimiter}${process.env.PATH ?? ''}`,
      CARGO_TARGET_DIR: target,
      // The encoded form survives spaces in folder names, which RUSTFLAGS does not.
      CARGO_ENCODED_RUSTFLAGS: flags.join('\x1f'),
      CARGO_PROFILE_RELEASE_LTO: 'fat',
      CARGO_PROFILE_RELEASE_STRIP: 'symbols',
    },
  });
  let messages = '';
  child.stderr.setEncoding('utf8').on('data', (text) => {
    messages += text;
    process.stderr.write(text);
  });
  return new Promise((done) => {
    child.on('error', (error) => done({ error, code: null, messages }));
    child.on('close', (code) => done({ code, messages }));
  });
}

// Turn common toolchain errors into a useful next step.
function explain(messages) {
  if (/can't find crate for `(core|std)`|target may not be installed/.test(messages)) {
    return `Rust cannot build for the browser yet. Run: rustup target add ${TARGET}`;
  }
  if (/Blocking waiting for file lock/.test(messages)) {
    return 'Another cargo build is using the same target folder. Wait for it, then try again.';
  }
  return 'The Rust core did not compile. The errors are above.';
}

/** The page and the worklet offer the core nothing to import, and Rust panics when asked the time. */
function check(file) {
  // Read the finished module before publishing it, including embedded panic text.
  const bytes = readFileSync(file);
  for (const folder of [homedir(), rustupHome, cargoHome, root]) {
    if (folder.length > 3 && (bytes.includes(folder) || bytes.includes(folder.replaceAll('\\', '/')))) {
      fail('The browser core contains a local build path. Check the Rust path remapping.');
    }
  }
  const imports = WebAssembly.Module.imports(new WebAssembly.Module(bytes));
  if (imports.length > 0) {
    const names = imports.map((i) => `${i.module}.${i.name}`).join(', ');
    fail(`The core must not import anything, but wants: ${names}`);
  }
  if (bytes.includes('time not implemented on this platform')) {
    fail('Something in the core uses Instant or SystemTime. Those panic in a browser; pass time in instead.');
  }
}

let cargo;
try {
  cargo = findCargo();
} catch (error) {
  fail(error.message);
}

const target = targetDir();
const result = await build(cargo, target);
if (result.error) fail(`cargo could not be started: ${result.error.message}`);
if (result.code !== 0) fail(explain(result.messages));

const built = join(target, TARGET, 'release', 'rh_wasm.wasm');
check(built);
mkdirSync(dirname(output), { recursive: true });
// Swap the file in at once, so that a running dev server never serves half of it.
copyFileSync(built, `${output}.new`);
renameSync(`${output}.new`, output);
console.log(`roadie.wasm: ${(statSync(output).size / 1024).toFixed(0)} KB`);

try {
  writeLicences('web', join(dirname(output), 'licences.txt'));
} catch (error) {
  // While developing, nobody is given a copy.
  if (!allowStale) fail(error.message);
  console.warn(`\nWARNING: licences.txt was not written. ${error.message}\n`);
}
