/**
 * Does a program load libraries from the folder it is in? (Windows)
 *
 *     node scripts/planted.mjs <program.exe> [arguments for it]
 *
 * Programs are often started from the Downloads folder, where any web page can put a file. If one there has the name
 * of a system library and the program takes it for that, it runs with everything the program may do. So this puts a
 * harmless library beside a copy of the program under the name of every library in System32. It only writes down that
 * it was loaded. Then the program is started, and nothing may have been written.
 *
 * Without arguments it is started with one it does not know, which loads what is needed before `main`. To try the
 * window as well, have it take a picture: `--shot picture.png --view play`.
 */
import { execFileSync, spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, linkSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join, resolve } from 'node:path';

const HARMLESS = `
#![crate_type = "cdylib"]
use std::{ffi::c_void, fs::OpenOptions, io::Write, path::Path};
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleFileNameW(module: *mut c_void, name: *mut u16, size: u32) -> u32;
}
#[unsafe(no_mangle)]
extern "system" fn DllMain(module: *mut c_void, why: u32, _: *mut c_void) -> i32 {
    if why == 1 {
        let mut name = [0u16; 1024];
        let length = unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), 1024) } as usize;
        let own = String::from_utf16_lossy(&name[..length]);
        let list = Path::new(&own).with_file_name("LOADED.txt");
        if let Ok(mut list) = OpenOptions::new().append(true).create(true).open(list) {
            let _ = writeln!(list, "{own}");
        }
    }
    1
}
`;

const [program, ...words] = process.argv.slice(2);
if (process.platform !== 'win32' || !program || !existsSync(program)) {
  console.error('Windows only: node scripts/planted.mjs <program.exe> [arguments for it]');
  process.exit(2);
}
const args = words.length ? words : ['--no-such-option'];

const top = mkdtempSync(join(tmpdir(), 'planted-'));
try {
  writeFileSync(join(top, 'harmless.rs'), HARMLESS);
  execFileSync('rustc', ['-O', '--edition', '2024', '-o', join(top, 'harmless.dll'), join(top, 'harmless.rs')], { stdio: ['ignore', 'inherit', 'inherit'] });
  const system = join(process.env.SystemRoot ?? 'C:\\Windows', 'System32');
  const libraries = readdirSync(system).filter((name) => /\.(dll|drv)$/i.test(name));

  /** Start a copy of the program among these. */
  let folders = 0;
  const start = (names) => {
    const folder = join(top, String(folders++));
    execFileSync('cmd', ['/d', '/c', 'mkdir', folder]);
    const copy = join(folder, basename(program));
    copyFileSync(resolve(program), copy);
    // Links, because thousands of copies take long. A file can have 1023 of them.
    names.forEach((name, i) => {
      const one = join(folder, `harmless-${Math.floor(i / 1000)}`);
      if (i % 1000 === 0) copyFileSync(join(top, 'harmless.dll'), one);
      linkSync(one, join(folder, name));
    });
    const { status } = spawnSync(copy, args, { cwd: folder, stdio: ['ignore', 'pipe', 'pipe'], timeout: 60_000 });
    const list = join(folder, 'LOADED.txt');
    const loaded = existsSync(list) ? readFileSync(list, 'utf8').split(/\r?\n/).filter(Boolean).map((path) => basename(path)) : [];
    return { status, loaded: [...new Set(loaded)] };
  };

  const alone = start([]);
  if (alone.status === null) throw new Error('The program did not end by itself.');
  // A library that the program needs before it starts keeps it from starting, because the harmless one is empty.
  // Halving the names finds those.
  const guilty = new Set();
  const search = (names) => {
    const { status, loaded } = start(names);
    loaded.forEach((name) => guilty.add(name));
    if (status === alone.status || names.length === 0) return;
    if (names.length === 1) return void guilty.add(names[0]);
    const middle = names.length >> 1;
    search(names.slice(0, middle));
    search(names.slice(middle));
  };
  search(libraries);
  if (guilty.size) {
    console.error(`${basename(program)} takes these from its own folder: ${[...guilty].sort().join(', ')}`);
    process.exitCode = 1;
  } else {
    console.log(`${basename(program)} took none of ${libraries.length} planted libraries (ended with ${alone.status}).`);
  }
} finally {
  rmSync(top, { recursive: true, force: true, maxRetries: 5 });
}
