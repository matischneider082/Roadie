#!/usr/bin/env node
/**
 * Makes the file people download, for the system this runs on:
 *
 *   Windows   Roadie-<version>-windows-x64.zip
 *   macOS     Roadie-<version>-macos-<universal|arm64|x64>.zip with Roadie.app inside, for both kinds of Mac
 *   Linux     Roadie-<version>-linux-<x64|arm64>.tar.gz
 *
 *   node scripts/package.mjs [--out <folder>]      where to put it; "dist" unless told otherwise
 *                            [--target <triple>]   build for this kind of computer only
 *                            [--bin <folder>]      take the two programs from there instead of building them
 *                            [--web <folder>]      take the built web app from there instead of building it
 *                            [--instruments <folder>]   take the recordings from there; "assets/instruments" otherwise
 *
 * It needs nothing but Node and Rust; on macOS also Apple's command line tools, for signing and for joining the
 * programs for both kinds of Mac. Nothing is uploaded.
 *
 * Before it finishes it looks through every file for the name of this computer's home folder, and into the Windows
 * programs for what they need to start on other computers. It stops when something is not right.
 *
 * The same source gives the same archive, byte for byte, when the tools are the same too: files are sorted and carry
 * the time of the last commit, or that of SOURCE_DATE_EPOCH. CARGO_TARGET_DIR and CARGO_BUILD_JOBS are respected.
 */
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import {
  chmodSync, closeSync, copyFileSync, createReadStream, createWriteStream, existsSync, mkdirSync, openSync, readFileSync,
  readdirSync, rmSync, statSync, writeFileSync, writeSync,
} from 'node:fs';
import { homedir, userInfo } from 'node:os';
import { delimiter, dirname, isAbsolute, join, relative, resolve, sep } from 'node:path';
import { Readable } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import { fileURLToPath } from 'node:url';
import { crc32, createGzip, deflateRawSync } from 'node:zlib';
import { findCargo, writeLicences } from './licences.mjs';

/** Canonical app and binary names used across packaged archives and metadata. */
const NAME = 'Roadie';
const PROGRAM = 'roadie';
const LINK = 'roadie-mcp';
const PACK = '.rhpack';
/** macOS remembers permissions and keys under this, so it must never change. */
const IDENTIFIER = 'roadie.desktop';
const HOME_PAGE = 'https://github.com/matischneider082/Roadie';

/** Workspace paths and CLI flag lookup for packaging options. */
const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const option = (name) => { const at = args.indexOf(name); return at < 0 ? undefined : args[at + 1]; };

/** Print a fatal packaging error and exit with non-zero status. */
function stop(message) {
  console.error(`\n${message}\n`);
  process.exit(1);
}

/** For what licences.mjs reports by throwing. */
function orStop(work) {
  try {
    return work();
  } catch (error) {
    return stop(error.message);
  }
}

// ---------------------------------------------------------------- what to make

/** Target triple mapping and resolved output archive metadata for this build. */
const KINDS = {
  'x86_64-pc-windows-msvc': ['windows', 'x64'],
  'aarch64-pc-windows-msvc': ['windows', 'arm64'],
  'x86_64-apple-darwin': ['macos', 'x64'],
  'aarch64-apple-darwin': ['macos', 'arm64'],
  'x86_64-unknown-linux-gnu': ['linux', 'x64'],
  'aarch64-unknown-linux-gnu': ['linux', 'arm64'],
};
const own = `${process.arch === 'arm64' ? 'aarch64' : 'x86_64'}-${{ win32: 'pc-windows-msvc', darwin: 'apple-darwin' }[process.platform] ?? 'unknown-linux-gnu'}`;
const BOTH_MACS = ['aarch64-apple-darwin', 'x86_64-apple-darwin'];
const targets = option('--target') ? [option('--target')] : process.platform === 'darwin' ? BOTH_MACS : [own];
const [system, chip] = KINDS[targets[0]] ?? stop(`There is no recipe for ${targets[0]}.`);
const exe = system === 'windows' ? '.exe' : '';
/** The folder in the archive where the licences are, and the file with those of the packages. */
const LICENCES = 'licences';
const version = /^version = "([^"]+)"/m.exec(readFileSync(join(root, 'Cargo.toml'), 'utf8'))?.[1] ?? stop('Cargo.toml has no version.');
const title = `${NAME}-${version}-${system}-${targets.length > 1 ? 'universal' : chip}`;

const targetDir = resolve(process.env.CARGO_TARGET_DIR ?? join(root, 'target'));
const out = resolve(option('--out') ?? join(root, 'dist'));

/** A program by its full path. Windows would also start one of that name that lies in the project's folder. */
function find(name) {
  const file = process.platform === 'win32' ? `${name}.exe` : name;
  return (process.env.PATH ?? '').split(delimiter).filter(isAbsolute).map((folder) => join(folder, file)).find((f) => existsSync(f));
}

/** Unix timestamp of HEAD commit for reproducible archive mtimes. */
function lastCommit() {
  const git = find('git');
  const asked = git && spawnSync(git, ['log', '-1', '--format=%ct'], { cwd: root, encoding: 'utf8' });
  return asked?.status === 0 ? Number(asked.stdout) : 0;
}
/** The same time on every file, so that the same contents make the same archive. */
const time = new Date((Number(process.env.SOURCE_DATE_EPOCH) || lastCommit() || Math.floor(Date.now() / 1000)) * 1000);

// ---------------------------------------------------------------- building

/** Both kinds of Mac need their own part of Rust. Only fetched when it is missing. */
function prepare(target) {
  // It lies beside cargo. Without rustup, Rust came from the system's packages and knows one kind of computer.
  const rustup = join(dirname(orStop(findCargo)), process.platform === 'win32' ? 'rustup.exe' : 'rustup');
  if (!existsSync(rustup)) return;
  const asked = spawnSync(rustup, ['target', 'list', '--installed'], { cwd: root, encoding: 'utf8' });
  if (asked.status !== 0 || asked.stdout.split(/\s+/).includes(target)) return;
  console.log(`Getting what Rust needs to build for ${target}.`);
  spawnSync(rustup, ['target', 'add', target], { cwd: root, stdio: 'inherit' });
}

/** A release build that runs on other people's computers and says nothing about this one. */
function build(target) {
  const cargo = orStop(findCargo);
  const cargoHome = process.env.CARGO_HOME ?? join(homedir(), '.cargo');
  const folder = join(targetDir, 'package-build');
  const flags = [
    // Programs name the source files they were made from. Keep this computer's folder names out of them.
    // The last one that fits wins, so the most particular folder comes last.
    `--remap-path-prefix=${homedir()}=home`,
    `--remap-path-prefix=${cargoHome}=cargo`,
    `--remap-path-prefix=${root}=.`,
    `--remap-path-prefix=${folder}=build`,
  ];
  if (target.includes('windows')) {
    flags.push(
      // Do without the Visual C++ Runtime, which not every computer has.
      '-Ctarget-feature=+crt-static',
      // Look for Windows' own libraries in System32 only, not first in the folder the program was unpacked to.
      '-Clink-arg=/DEPENDENTLOADFLAG:0x800',
      // No time of building inside, so that the same source gives the same program.
      '-Clink-arg=/Brepro',
    );
  }
  console.log(`Building ${PROGRAM} for ${target}. This can take a while.`);
  const built = spawnSync(cargo, ['build', '--release', '--locked', '--target', target, '-p', PROGRAM, '--bins'], {
    cwd: root,
    stdio: 'inherit',
    env: {
      ...process.env,
      PATH: `${dirname(cargo)}${delimiter}${process.env.PATH ?? ''}`,
      CARGO_TARGET_DIR: folder,
      // The encoded form survives spaces in folder names, which RUSTFLAGS does not.
      CARGO_ENCODED_RUSTFLAGS: flags.join('\x1f'),
      CARGO_PROFILE_RELEASE_STRIP: 'symbols',
      // What Info.plist promises as well.
      MACOSX_DEPLOYMENT_TARGET: '13.0',
    },
  });
  if (built.status !== 0) stop('The desktop app did not build. The reason is written above.');
  return join(folder, target, 'release');
}

/** The folder with both programs. */
function programs() {
  if (option('--bin')) return resolve(option('--bin'));
  targets.forEach(prepare);
  const folders = targets.map(build);
  if (folders.length === 1) return folders[0];
  const both = join(targetDir, 'package-build', 'universal');
  mkdirSync(both, { recursive: true });
  for (const name of [PROGRAM, LINK]) {
    const joined = spawnSync('/usr/bin/lipo', ['-create', '-output', join(both, name), ...folders.map((f) => join(f, name))], { stdio: 'inherit' });
    if (joined.status !== 0) stop('The two kinds of programs could not be joined. Is "xcode-select --install" done?');
  }
  return both;
}

/** The built web app, for people who join a session from their browser. */
function webApp() {
  if (option('--web')) return resolve(option('--web'));
  const web = join(root, 'apps', 'web');
  // npm comes with Node: beside the program on Windows, in the neighbouring lib folder elsewhere.
  const here = dirname(process.execPath);
  const places = [here, join(here, '..', 'lib'), '/usr/lib', '/usr/local/lib', '/usr/share/nodejs', '/opt/homebrew/lib'];
  const npm = places.map((p) => join(p, 'node_modules', 'npm', 'bin', 'npm-cli.js')).find((file) => existsSync(file))
    ?? stop('npm was not found. It comes with Node.js; on some systems it is a package of its own.');
  const run = (...what) => {
    const env = { ...process.env, PATH: `${here}${delimiter}${process.env.PATH ?? ''}` };
    if (spawnSync(process.execPath, [npm, ...what], { cwd: web, stdio: 'inherit', env }).status !== 0) stop('The web app did not build. The reason is written above.');
  };
  console.log('Building the web app.');
  if (!existsSync(join(web, 'node_modules'))) run('ci', '--ignore-scripts', '--no-audit', '--no-fund');
  run('run', 'build');
  return join(web, 'dist');
}

// ---------------------------------------------------------------- texts and pictures

/** Platform-specific launch and unsigned-binary instructions for Read me first.txt. */
const FIRST_STEPS = {
  windows: `Double-click ${PROGRAM}.exe. Keep it in this folder, together with the others.

Windows may say that it does not know this app, because it has no paid signature. Choose "More info", then
"Run anyway", if you trust where you got it from.`,
  macos: `Drag ${NAME} into your Applications folder and open it.

macOS says that it cannot check this app, because it has no paid signature from Apple. If you trust where you
got it from: open System Settings, then Privacy & Security, scroll down, and choose "Open Anyway". It asks once.`,
  linux: `Start ./${PROGRAM} in this folder, or run ./add-to-menu.sh once to have ${NAME} in your menu of apps.

It needs what a desktop brings along: ALSA (libasound.so.2), OpenSSL 3 (libssl.so.3) and OpenGL.
On an X11 desktop also libxkbcommon-x11.so.0.`,
};

/** Plain-text quick-start and non-affiliation notice written to Read me first.txt. */
const readMe = () => `${NAME} ${version}
A music workstation for MIDI keyboards and MIDI guitars.

${FIRST_STEPS[system]}

"${LINK}${exe}" is what AI apps start to reach ${NAME}. You never have to open it yourself.

How everything works: ${HOME_PAGE}
Licences and credits: ${system === 'macos' ? `right-click ${NAME}, choose "Show Package Contents", then Contents, Resources and` : 'in the folder'} "${LICENCES}".

This ${NAME} has nothing to do with the Roadie tuners by Band Industries, which only share the name.
${NAME} is not made, supported or approved by Band Industries, Anthropic, Zivix and its Jamstik guitars,
Rockstar Games or Take-Two Interactive. Other names are used only to say what it works with.
`;

/** macOS bundle Info.plist XML with local-network and microphone usage descriptions. */
const infoPlist = () => {
  const values = {
    CFBundleDevelopmentRegion: 'en',
    CFBundleDisplayName: NAME,
    CFBundleExecutable: PROGRAM,
    CFBundleIconFile: NAME,
    CFBundleIdentifier: IDENTIFIER,
    CFBundleInfoDictionaryVersion: '6.0',
    CFBundleName: NAME,
    CFBundlePackageType: 'APPL',
    CFBundleShortVersionString: version,
    CFBundleVersion: version,
    LSApplicationCategoryType: 'public.app-category.music',
    LSMinimumSystemVersion: '13.0',
    NSHighResolutionCapable: true,
    NSLocalNetworkUsageDescription: `${NAME} uses your network when you invite people on the same Wi-Fi into a session.`,
    NSMicrophoneUsageDescription: `${NAME} listens while its tuner is open, to hear which string you pluck, and to a guitar on an audio input after you have switched that on. The sound is never stored or sent.`,
    NSPrincipalClass: 'NSApplication',
    NSSupportsAutomaticGraphicsSwitching: true,
  };
  const entry = ([key, value]) => `  <key>${key}</key>\n  ${value === true ? '<true/>' : `<string>${value.replace(/&/g, '&amp;').replace(/</g, '&lt;')}</string>`}`;
  return `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
${Object.entries(values).map(entry).join('\n')}
</dict>
</plist>
`;
};

/** Read a square PNG brand icon at the requested pixel size. */
const picture = (size) => readFileSync(join(root, 'assets', 'brand', `icon-${size}.png`));

/** An icon file for macOS: the pictures as they are, each with a four-letter name for its size. */
function icns() {
  const kinds = [['ic11', 32], ['ic12', 64], ['ic07', 128], ['ic13', 256], ['ic08', 256], ['ic14', 512], ['ic09', 512]];
  const parts = kinds.map(([kind, size]) => {
    const data = picture(size);
    if (data.readUInt32BE(16) !== size || data.readUInt32BE(20) !== size) stop(`icon-${size}.png is not ${size} pixels wide.`);
    const head = Buffer.alloc(8);
    head.write(kind, 0, 'latin1');
    head.writeUInt32BE(data.length + 8, 4);
    return Buffer.concat([head, data]);
  });
  const head = Buffer.alloc(8);
  head.write('icns', 0, 'latin1');
  head.writeUInt32BE(8 + parts.reduce((sum, p) => sum + p.length, 0), 4);
  return Buffer.concat([head, ...parts]);
}

/** Linux freedesktop.org .desktop entry content for application menus. */
const desktopEntry = (program, icon) => `[Desktop Entry]
Type=Application
Name=${NAME}
Comment=A music workstation for MIDI keyboards and MIDI guitars
Exec=${program} %f
Icon=${icon}
Terminal=false
Categories=AudioVideo;Audio;Midi;Sequencer;
StartupWMClass=${PROGRAM}
`;

/** User-local installer script that registers the Linux .desktop entry and icons. */
const ADD_TO_MENU = `#!/bin/sh
# Puts ${NAME} into the menu of apps, for this user only. Run it again after moving the folder.
#   ./add-to-menu.sh            add it
#   ./add-to-menu.sh remove     take it out again
set -eu
here=$(cd "$(dirname "$0")" && pwd)
data=\${XDG_DATA_HOME:-"$HOME/.local/share"}
entry="$data/applications/${PROGRAM}.desktop"
icons="$data/icons/hicolor"
if [ "\${1:-}" = remove ]; then
  rm -f "$entry"
  for size in 32 48 64 128 256 512; do rm -f "$icons/\${size}x$size/apps/${PROGRAM}.png"; done
  echo "${NAME} is no longer in the menu."
  exit 0
fi
case $here in
  *[\\"\\\`\\$\\\\%]*) echo "This folder's name has a character that menus do not understand. Rename it, then try again." >&2; exit 1 ;;
esac
mkdir -p "$data/applications"
for size in 32 48 64 128 256 512; do
  mkdir -p "$icons/\${size}x$size/apps"
  cp "$here/icons/${PROGRAM}-$size.png" "$icons/\${size}x$size/apps/${PROGRAM}.png"
done
{
  sed '/^Exec=/,$d' "$here/${PROGRAM}.desktop"
  printf 'Exec="%s/${PROGRAM}" %%f\\n' "$here"
  sed '1,/^Exec=/d' "$here/${PROGRAM}.desktop"
} > "$entry"
echo "${NAME} is in the menu now."
`;

// ---------------------------------------------------------------- putting it together

/** Every file below a folder, with forward slashes, in the same order everywhere. */
function filesIn(folder, below = '') {
  const entries = readdirSync(join(folder, below), { withFileTypes: true }).sort((a, b) => (a.name < b.name ? -1 : 1));
  return entries.flatMap((e) => (e.isDirectory() ? filesIn(folder, `${below}${e.name}/`) : [`${below}${e.name}`]));
}

/** Recursively copy matching files from one directory into another in deterministic order. */
function copyFolder(from, to, wanted = () => true) {
  const files = filesIn(from).filter(wanted);
  for (const file of files) {
    mkdirSync(dirname(join(to, file)), { recursive: true });
    copyFileSync(join(from, file), join(to, file));
  }
  return files;
}

/** Lays out everything in a folder. Returns the names of the files that have to be runnable. */
function layOut(stage) {
  const bundle = system === 'macos';
  const inside = bundle ? join(stage, `${NAME}.app`, 'Contents') : stage;
  const forPrograms = bundle ? join(inside, 'MacOS') : inside;
  const forFiles = bundle ? join(inside, 'Resources') : inside;
  const licences = join(forFiles, LICENCES);
  for (const folder of [forPrograms, licences]) mkdirSync(folder, { recursive: true });

  const from = programs();
  for (const name of [PROGRAM, LINK]) {
    if (!existsSync(join(from, name + exe))) stop(`${join(from, name + exe)} is missing.`);
    if (system === 'windows') checkWindowsProgram(join(from, name + exe));
    copyFileSync(join(from, name + exe), join(forPrograms, name + exe));
    chmodSync(join(forPrograms, name + exe), 0o755);
  }

  const web = webApp();
  for (const file of ['index.html', 'licences.txt']) if (!existsSync(join(web, file))) stop(`${join(web, file)} is missing.`);
  copyFolder(web, join(forFiles, 'web'));

  const recordings = resolve(option('--instruments') ?? join(root, 'assets', 'instruments'));
  const shelf = join(forFiles, 'assets', 'instruments');
  mkdirSync(shelf, { recursive: true });
  const wanted = (file) => !file.includes('/') && (file.endsWith(PACK) || file === 'CREDITS.md');
  const found = existsSync(recordings) ? copyFolder(recordings, shelf, wanted) : [];
  const packs = found.filter((f) => f.endsWith(PACK));
  if (packs.length === 0) {
    console.warn('\nWARNING: there are no recorded instruments. The app plays its modelled ones instead.\n');
  } else if (!found.includes('CREDITS.md')) {
    // Their licences ask for the names of those who made them.
    stop(`There are recordings but no CREDITS.md in ${recordings}. They may only be passed on together.`);
  }
  console.log(`  ${packs.length} recorded instruments`);

  copyFileSync(join(root, 'LICENSE'), join(licences, 'LICENSE.txt'));
  copyFileSync(join(root, 'THIRD_PARTY.md'), join(licences, 'THIRD_PARTY.md'));
  if (found.includes('CREDITS.md')) copyFileSync(join(recordings, 'CREDITS.md'), join(licences, 'instruments-CREDITS.md'));
  orStop(() => writeLicences('desktop', join(licences, 'packages-and-typefaces.txt'), targets));
  // Its own copy stays with the web app too, because guests get that one.
  copyFileSync(join(web, 'licences.txt'), join(licences, 'browser-version.txt'));

  const eol = (text) => (system === 'windows' ? text.replace(/\n/g, '\r\n') : text);
  writeFileSync(join(stage, 'Read me first.txt'), eol(readMe()));
  if (bundle) {
    writeFileSync(join(inside, 'Info.plist'), infoPlist());
    writeFileSync(join(inside, 'PkgInfo'), 'APPL????');
    writeFileSync(join(forFiles, `${NAME}.icns`), icns());
    sign(join(stage, `${NAME}.app`), [join(forPrograms, LINK), join(forPrograms, PROGRAM)]);
    return [`${NAME}.app/Contents/MacOS/${PROGRAM}`, `${NAME}.app/Contents/MacOS/${LINK}`];
  }
  if (system === 'linux') {
    mkdirSync(join(stage, 'icons'));
    for (const size of [32, 48, 64, 128, 256, 512]) writeFileSync(join(stage, 'icons', `${PROGRAM}-${size}.png`), picture(size));
    writeFileSync(join(stage, `${PROGRAM}.desktop`), desktopEntry(PROGRAM, PROGRAM));
    writeFileSync(join(stage, 'add-to-menu.sh'), ADD_TO_MENU, { mode: 0o755 });
    return [PROGRAM, LINK, 'add-to-menu.sh'];
  }
  return [PROGRAM + exe, LINK + exe];
}

/** A signature without a name. Apple silicon runs nothing without one, and changing a file breaks it. */
function sign(app, programsInside) {
  if (process.platform !== 'darwin') {
    console.warn('\nWARNING: only macOS can sign the app. Without that it does not open on Apple silicon.\n');
    return;
  }
  for (const what of [...programsInside, app]) {
    const done = spawnSync('/usr/bin/codesign', ['--force', '--sign', '-', '--timestamp=none', what], { stdio: 'inherit' });
    if (done.status !== 0) stop(`${what} could not be signed.`);
  }
  if (spawnSync('/usr/bin/codesign', ['--verify', '--deep', '--strict', app], { stdio: 'inherit' }).status !== 0) stop('The signature is not right.');
}

// ---------------------------------------------------------------- what a Windows program needs

/** Reads the head of a Windows program: which libraries it asks for, and where Windows may look for them. */
function checkWindowsProgram(file) {
  const b = readFileSync(file);
  const pe = b.readUInt32LE(0x3c);
  const tables = pe + 24 + 112;
  const sections = pe + 24 + b.readUInt16LE(pe + 20);
  /** Where something is in the file, from where it is in memory. */
  const at = (address) => {
    for (let s = sections; s < sections + b.readUInt16LE(pe + 6) * 40; s += 40) {
      const start = b.readUInt32LE(s + 12);
      if (address >= start && address < start + b.readUInt32LE(s + 16)) return address - start + b.readUInt32LE(s + 20);
    }
    return stop(`${file} is not a Windows program this script understands.`);
  };
  const libraries = [];
  for (let i = at(b.readUInt32LE(tables + 8)); b.readUInt32LE(i + 12); i += 20) {
    const name = at(b.readUInt32LE(i + 12));
    libraries.push(b.toString('latin1', name, b.indexOf(0, name)).toLowerCase());
  }
  const missing = libraries.filter((name) => /^(vcruntime|msvcp|concrt|ucrtbase|api-ms-win-crt)/.test(name));
  if (missing.length) stop(`${file} needs ${missing.join(', ')}, which not every computer has.`);
  const settings = b.readUInt32LE(tables + 80);
  if (!settings || b.readUInt16LE(at(settings) + 0x4e) !== 0x800) stop(`${file} would look for Windows' libraries in its own folder first.`);
}

// ---------------------------------------------------------------- nothing private

/** Looks for the names of folders on this computer. Finding one means that something was built the wrong way. */
function checkPrivacy(stage, files) {
  const home = homedir();
  const names = [home, home.replaceAll('\\', '/'), home.replaceAll('\\', '\\\\'), root, root.replaceAll('\\', '/'), root.replaceAll('\\', '\\\\')];
  // The same folders however they are written. On GitHub's computers these names say nothing about anybody.
  const user = userInfo().username;
  if (!/^(runner|runneradmin|root|user|admin)$/i.test(user)) names.push(`\\${user}\\`, `/${user}/`, `\\\\${user}\\\\`);
  // Programs have both kinds of text.
  const needles = [...new Set(names)].filter((n) => n.length > 4).flatMap((n) => [Buffer.from(n, 'utf8'), Buffer.from(n, 'utf16le')]);
  const found = files.filter((file) => {
    if (file.endsWith(PACK)) return false;
    const data = readFileSync(join(stage, file));
    return needles.some((needle) => data.includes(needle));
  });
  if (found.length) stop(`These files name a folder on this computer, so nothing was made:\n  ${found.join('\n  ')}`);
}

// ---------------------------------------------------------------- archives

/** Packed already, so packing them again would only take time. */
const DENSE = /\.(rhpack|png|woff2|gz|zip)$/;

/** A plain zip file, with the marks that make programs runnable on macOS. */
function writeZip(stage, files, runnable, file) {
  const output = openSync(file, 'w');
  let at = 0;
  const write = (data) => { writeSync(output, data); at += data.length; };
  const clock = (time.getUTCHours() << 11) | (time.getUTCMinutes() << 5) | (time.getUTCSeconds() >> 1);
  const day = ((time.getUTCFullYear() - 1980) << 9) | ((time.getUTCMonth() + 1) << 5) | time.getUTCDate();
  const index = [];
  for (const name of files) {
    const data = readFileSync(join(stage, name));
    const packed = DENSE.test(name) ? data : deflateRawSync(data, { level: 9 });
    const smaller = packed.length < data.length;
    const body = smaller ? packed : data;
    const path = Buffer.from(`${NAME}/${name}`, 'utf8');
    const common = Buffer.alloc(26);
    common.writeUInt16LE(20, 0); // needs version 2.0
    common.writeUInt16LE(0x800, 2); // names are UTF-8
    common.writeUInt16LE(smaller ? 8 : 0, 4);
    common.writeUInt16LE(clock, 6);
    common.writeUInt16LE(day, 8);
    common.writeUInt32LE(crc32(data), 10);
    common.writeUInt32LE(body.length, 14);
    common.writeUInt32LE(data.length, 18);
    common.writeUInt16LE(path.length, 22);
    const mode = runnable.includes(name) ? 0o100755 : 0o100644;
    const tail = Buffer.alloc(14);
    tail.writeUInt32LE((mode << 16) >>> 0, 6);
    tail.writeUInt32LE(at, 10);
    index.push(Buffer.concat([Buffer.from('PK\x01\x02', 'latin1'), Buffer.from([20, 3]), common, tail, path]));
    write(Buffer.concat([Buffer.from('PK\x03\x04', 'latin1'), common, path]));
    write(body);
  }
  const start = at;
  index.forEach(write);
  const end = Buffer.alloc(22);
  end.write('PK\x05\x06', 0, 'latin1');
  end.writeUInt16LE(index.length, 8);
  end.writeUInt16LE(index.length, 10);
  end.writeUInt32LE(at - start, 12);
  end.writeUInt32LE(start, 16);
  write(end);
  closeSync(output);
  if (at >= 2 ** 32) stop('The zip file is larger than 4 GB, which this simple kind cannot be.');
}

/** A tar archive, packed with gzip. */
async function writeTar(stage, files, runnable, file) {
  async function* parts() {
    for (const name of files) {
      const path = `${NAME}/${name}`;
      const { size } = statSync(join(stage, name));
      const head = Buffer.alloc(512);
      let [prefix, rest] = ['', path];
      if (Buffer.byteLength(rest) > 100) {
        const cut = path.lastIndexOf('/', path.length - 1);
        [prefix, rest] = [path.slice(0, cut), path.slice(cut + 1)];
      }
      if (Buffer.byteLength(rest) > 100 || Buffer.byteLength(prefix) > 155) stop(`${path} is too long a name.`);
      const number = (value, length) => `${value.toString(8).padStart(length - 1, '0')}\0`;
      head.write(rest, 0);
      head.write(number(runnable.includes(name) ? 0o755 : 0o644, 8), 100);
      head.write(number(0, 8), 108);
      head.write(number(0, 8), 116);
      head.write(number(size, 12), 124);
      head.write(number(Math.floor(time / 1000), 12), 136);
      head.write('        0', 148);
      head.write('ustar\x0000', 257, 'latin1');
      head.write('root', 265);
      head.write('root', 297);
      head.write(prefix, 345);
      const sum = head.reduce((a, b) => a + b, 0);
      head.write(`${sum.toString(8).padStart(6, '0')}\0 `, 148);
      yield head;
      yield* createReadStream(join(stage, name));
      if (size % 512) yield Buffer.alloc(512 - (size % 512));
    }
    yield Buffer.alloc(1024);
  }
  await pipeline(Readable.from(parts()), createGzip({ level: 9 }), createWriteStream(file));
}

/** Compute the hex-encoded SHA-256 digest of an archive file. */
async function sumOf(file) {
  const hash = createHash('sha256');
  await pipeline(createReadStream(file), hash);
  return hash.digest('hex');
}

/** Format a byte count in decimal megabytes with one fractional digit. */
const megabytes = (bytes) => `${(bytes / 1e6).toFixed(1)} MB`;

// ---------------------------------------------------------------- all of it

/** Stage files, verify privacy hygiene, pack the platform archive, and print its SHA-256. */
const stage = join(out, title);
rmSync(stage, { recursive: true, force: true });
mkdirSync(stage, { recursive: true });
console.log(`\n${title}`);
const runnable = layOut(stage);
const files = filesIn(stage);
checkPrivacy(stage, files);

console.log('\nInside:');
const parts = new Map();
for (const file of files) {
  const size = statSync(join(stage, file)).size;
  const part = /(^|\/)(web|assets|licences|icons)\//.exec(file);
  const name = part ? file.slice(0, part.index + part[0].length) : file;
  parts.set(name, (parts.get(name) ?? 0) + size);
}
for (const [name, size] of parts) console.log(`  ${megabytes(size).padStart(10)}  ${name}`);

const archive = join(out, title + (system === 'linux' ? '.tar.gz' : '.zip'));
rmSync(archive, { force: true });
if (system === 'linux') await writeTar(stage, files, runnable, archive);
else writeZip(stage, files, runnable, archive);
const sum = await sumOf(archive);
rmSync(stage, { recursive: true, force: true });

const shown = relative(process.cwd(), archive);
console.log(`\n${shown.startsWith(`..${sep}..`) ? archive : shown}\n${megabytes(statSync(archive).size)}\nSHA-256 ${sum}\n`);
