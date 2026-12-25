/**
 * Runs the TypeScript compiler. The same as `tsc --noEmit`, except that it also works when the
 * project sits so deep that the compiler's own path is near Windows' 260 character limit: the
 * compiler (a native program since version 7) cannot start there, so a copy in the temp folder does.
 */
import { spawnSync } from 'node:child_process';
import { cpSync, existsSync, readFileSync, renameSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const web = resolve(import.meta.dirname, '..');
const modules = join(web, 'node_modules');
const platform = `typescript-${process.platform}-${process.arch}`;
const installed = join(modules, '@typescript', platform, 'lib');
const args = ['--noEmit', ...process.argv.slice(2)];

const run = (program, programArgs) => spawnSync(program, programArgs, { cwd: web, stdio: 'inherit' }).status ?? 1;

if (process.platform !== 'win32' || join(installed, 'tsc.exe').length < 248) {
  process.exit(run(process.execPath, [join(modules, 'typescript', 'bin', 'tsc'), ...args]));
}

const { version } = JSON.parse(readFileSync(join(modules, 'typescript', 'package.json'), 'utf8'));
const copy = join(tmpdir(), `roadie-${platform}-${version}`);
if (!existsSync(copy)) {
  const unfinished = `${copy}.${process.pid}`;
  cpSync(installed, unfinished, { recursive: true });
  renameSync(unfinished, copy);
}
process.exit(run(join(copy, 'tsc.exe'), args));
